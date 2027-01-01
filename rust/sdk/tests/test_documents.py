"""Integration tests against a local SDK built with the documents extra."""

import os
import secrets
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

from local_intelligence_sdk.documents import (
    DocumentWorkspace,
    Draft,
    MaskingPolicy,
    ReviewedDocument,
)


class DocumentTest(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.index = self.root / "collection.li"
        self.key = secrets.token_bytes(32)
        self.workspace = DocumentWorkspace(self.index, self.key, model_root=self.root)

    def test_import_never_indexes_a_draft(self):
        with patch(
            "local_intelligence_sdk.documents._call",
            return_value={"pages": ["private", "", "third"], "redactions": 1},
        ) as call:
            draft = self.workspace.extract(Path("a.pdf"), MaskingPolicy("contract", ("X",), ("ID",)))
            call.assert_called_once_with(
                "document.extract",
                filePath="a.pdf",
                modelRoot=str(self.root),
                redactPII=True,
                reconstructTables=True,
                piiProtection="contract",
                redactTerms=("X",),
                redactFields=("ID",),
                pdfOcr="auto",
            )
        self.assertNotIn("private", repr(draft))
        with self.assertRaises(TypeError):
            self.workspace.index("a", draft)
        with self.assertRaises(ValueError):
            draft.approve(["", "third"])
        self.assertFalse(self.index.exists())
        self.workspace.index("a", draft.approve(["[REDACTED]", "", "The renewal fee is £450."]))
        self.assertIsNone(self.workspace.ask("private", mode="assisted")["answer"])
        self.assertEqual(self.workspace.ask("private", mode="assisted")["suggestions"], [])
        self.assertEqual(self.workspace.ask("What is the renewal fee?")["sources"][0]["metadata"]["page"], 3)

    def test_missing_masks_fail_closed(self):
        path = self.root / "input.txt"
        path.write_text("ID: abc")
        with self.assertRaises(ValueError):
            self.workspace.extract(path)
        self.assertFalse(self.index.exists())

    def test_encrypted_replacement_scope_and_conflict(self):
        with self.assertRaises(ValueError):
            DocumentWorkspace(self.index, b"wrong", model_root=self.root)
        question = "What is the renewal fee?"
        for name, amount in [("a", 450), ("b", 600)]:
            self.workspace.index(name, ReviewedDocument((f"The renewal fee is £{amount}.",)))
        self.assertNotIn(b"renewal fee", self.index.read_bytes())
        with self.assertRaises(ValueError):
            DocumentWorkspace(self.index, secrets.token_bytes(32), model_root=self.root).ask(question)
        self.assertIsNone(self.workspace.ask(question)["answer"])
        result = self.workspace.ask(question, mode="assisted")
        self.assertFalse(result["sources"])
        self.assertEqual({s["id"] for s in result["suggestions"]}, {"a", "b"})
        self.assertFalse(self.workspace.ask(question, document_ids=[])["sources"])
        self.assertIn("£450", self.workspace.ask(question, document_ids=["a"])["answer"])
        self.workspace.index("a", ReviewedDocument(("The deposit is £300.",)))
        self.assertIn("£600", self.workspace.ask(question)["answer"])
        self.workspace.remove("b")
        self.assertIsNone(self.workspace.ask(question)["answer"])

    def test_separate_questions_and_explicit_alias(self):
        self.workspace.index("a", ReviewedDocument(("The renewal fee is £450.",)))
        rules = [
            {
                "subjects": ["renewal"],
                "patterns": ["What is the {subject} tariff?"],
                "canonical": "What is the {subject} fee?",
            }
        ]
        yes, no = self.workspace.ask_parts("What is the renewal tariff? When is lunch?", aliases=rules)
        self.assertIn("£450", yes["answer"])
        self.assertEqual(yes["grounding"]["matchedQuestion"], "What is the renewal fee?")
        self.assertIsNone(no["answer"])
        self.assertFalse(no["sources"])
        with self.assertRaises(ValueError):
            self.workspace.ask_parts("What? " * 9)

    def test_generation_is_opt_in_and_never_reported_as_strict(self):
        with self.assertRaises(ValueError):
            self.workspace.ask("fee?", mode="generative")
        workspace = DocumentWorkspace(self.index, self.key, model_root=self.root, chat=self.root)
        with patch("local_intelligence_sdk.documents._call", return_value={"sources": [], "answer": "draft"}):
            result = workspace.ask("fee?", mode="generative")
            self.assertIsNone(result["answer"])
            self.assertEqual(result["generated"], "draft")

    def test_cited_fields_and_layout(self):
        doc = ReviewedDocument(
            ("", ("🌱\nTotal: £25\nTax: [REDACTED]\nA  B\nC  D\nRésiliation: 30 jours\nComercio: Café"))
        )
        fields = {x["label"]: x for x in doc.extract("invoice")}
        self.assertEqual(fields["Tax"]["status"], "redacted")
        self.assertEqual(fields["Total"]["citations"][0]["startIndex"], 3)
        self.assertEqual(fields["Total"]["citations"][0]["page"], 2)
        self.assertEqual(next(x for x in doc.extract("contract") if x["value"])["value"], "30 jours")
        self.assertIn("Café", [x["value"] for x in doc.extract("receipt")])
        self.assertEqual(list(doc.tables()), [{"page": 2, "firstLine": 4, "rows": [["A", "B"], ["C", "D"]]}])
        self.assertEqual([n for n, _ in doc.compare(ReviewedDocument(("", "new")))], [2])

    def test_export_contains_only_approved_text(self):
        from pypdf import PdfReader

        pdf = self.root / "out.pdf"
        draft = Draft(("Name: SECRET", "line"), 0)
        approved = draft.approve(("Name: [REDACTED]", "Total: £45\n" * 60))
        approved.export_pdf(pdf)
        pages = PdfReader(pdf).pages
        self.assertEqual(len(pages), 3)
        text = "".join(page.extract_text() for page in pages)
        self.assertIn("Name: [REDACTED]", text)
        self.assertNotIn("SECRET", text)
        self.assertEqual(text.count("Total: £45"), 60)
        with self.assertRaises(FileExistsError):
            approved.export_pdf(pdf)
        with self.assertRaises(ValueError):
            ReviewedDocument(("🍏",)).export_pdf(self.root / "unsupported.pdf")
        self.assertFalse((self.root / "unsupported.pdf").exists())

    @unittest.skipUnless(os.getenv("LI_OCR_TEST"), "requires PP-OCRv4 and PII under LI_MODEL_ROOT")
    def test_scanned_table_uses_only_masked_text(self):
        from reportlab.pdfgen.canvas import Canvas

        pdf = self.root / "sample.pdf"
        canvas = Canvas(str(pdf), pagesize=(600, 280))
        canvas.setFont("Helvetica", 22)
        grid = [
            ["Product", "Boxes", "Price"],
            ["Apples", "12", "8.00"],
            ["Bananas", "25", "12.50"],
            ["Lemons", "18", "10.00"],
        ]
        for i, row in enumerate(grid):
            for j, cell in enumerate(row):
                canvas.drawString(40 + 180 * j, 225 - 53 * i, cell)
        canvas.showPage()
        canvas.save()
        desk = DocumentWorkspace(self.index, self.key, model_root=os.environ["LI_MODEL_ROOT"])
        draft = desk.extract(pdf, MaskingPolicy(terms=("Bananas",)), pdf_ocr="always")
        grid[2][0] = "[REDACTED]"
        self.assertNotIn("Bananas", draft.pages[0])
        self.assertEqual(next(draft.approve(draft.pages).tables())["rows"], grid)
        self.assertFalse(self.index.exists())

    @unittest.skipUnless(os.getenv("LI_EVIDENCE_ROOT"), "requires four local evidence models")
    def test_assisted_highlight_never_promotes_a_quote(self):
        from local_intelligence_sdk.evidence import EvidenceReviewer

        reviewer = EvidenceReviewer(os.environ["LI_EVIDENCE_ROOT"])
        self.addCleanup(reviewer.close)
        desk = DocumentWorkspace(self.index, self.key, model_root=self.root, reviewer=reviewer)
        sentence = "Ward clerks have five working days to dispute a laundry charge."
        question = "What is the deadline for a ward clerk to challenge an amount on the laundry bill?"
        desk.index("first", ReviewedDocument(("", sentence)))
        result = desk.ask(question, mode="assisted", document_ids=["first"])
        self.assertEqual(result["status"], "no_match")
        self.assertFalse(result["sources"])
        self.assertIsNone(result["answer"])
        self.assertEqual(result["highlight"], {"id": "first", "metadata": {"page": 2}, "text": sentence})
        self.assertIsNone(desk.ask(question, mode="assisted", document_ids=[])["highlight"])
        self.assertIsNone(reviewer.highlight(question, [{"text": "Ward clerks have [REDACTED] days."}]))

    @unittest.skipUnless(os.getenv("LI_MODEL_ROOT"), "requires local PII model")
    def test_local_masking(self):
        path = self.root / "source.txt"
        path.write_text("Email: demo@example.org\nRef: A123\fThe renewal fee is £450.", encoding="utf-8")
        workspace = DocumentWorkspace(self.index, self.key, model_root=os.environ["LI_MODEL_ROOT"])
        draft = workspace.extract(path, MaskingPolicy(fields=("Ref",)))
        self.assertNotIn("demo@", draft.pages[0])
        self.assertNotIn("A123", draft.pages[0])
        self.assertEqual(len(draft.pages), 2)
        self.assertFalse(self.index.exists())


if __name__ == "__main__":
    unittest.main()
