"""Private document review over the local SDK. Only approved text can be saved."""

from __future__ import annotations

import difflib
import json
import os
import re
from collections.abc import Sequence
from dataclasses import dataclass, field
from pathlib import Path

from . import execute

_LABELS = {
    "invoice": (
        "Invoice number",
        "Invoice date",
        "Due date",
        "Subtotal",
        "Tax",
        "Total",
        "Número de factura",
        "Vencimiento",
        "Impuesto",
        "Numéro de facture",
        "Échéance",
        "TVA",
    ),
    "receipt": (
        "Merchant",
        "Receipt number",
        "Date",
        "Subtotal",
        "Tax",
        "Total",
        "Payment method",
        "Comercio",
        "Fecha",
        "Impuesto",
        "Forma de pago",
        "Commerçant",
        "TVA",
        "Paiement",
    ),
    "contract": (
        "Effective date",
        "Renewal",
        "Termination",
        "Confidentiality",
        "Governing law",
        "Vigencia",
        "Renovación",
        "Terminación",
        "Confidencialidad",
        "Ley aplicable",
        "Date d’effet",
        "Renouvellement",
        "Résiliation",
        "Confidentialité",
        "Droit applicable",
    ),
}


def _call(op, **options):
    return json.loads(execute(json.dumps(dict(op=op, **options))))


@dataclass(frozen=True)
class MaskingPolicy:
    """Named native protection preset plus extra literal terms and field labels."""

    preset: str = "enhanced"
    terms: tuple[str, ...] = field(default=(), repr=False)
    fields: tuple[str, ...] = field(default=(), repr=False)


@dataclass(frozen=True)
class Draft:
    """Masked pages in memory. Treat all text as sensitive until reviewed."""

    pages: tuple[str, ...] = field(repr=False)
    redactions: int

    def approve(self, pages: Sequence[str]) -> ReviewedDocument:
        """Confirm the final edited pages in original order, including empty pages."""
        if isinstance(pages, str) or len(pages) != len(self.pages):
            raise ValueError("Keep every page, including empty pages")
        return ReviewedDocument(tuple(pages))


@dataclass(frozen=True)
class ReviewedDocument:
    """An immutable snapshot of text explicitly approved by the host."""

    pages: tuple[str, ...] = field(repr=False)

    def __post_init__(self):
        if (
            not isinstance(self.pages, tuple)
            or not 1 <= len(self.pages) <= 256
            or any(not isinstance(p, str) or "\0" in p for p in self.pages)
            or not any(p.strip() for p in self.pages)
            or sum(len(p.encode()) for p in self.pages) > 2 * 1024 * 1024
        ):
            raise ValueError("Expected 1–256 approved pages with text up to 2 MiB")

    def fields(self, labels: Sequence[str]) -> list[dict]:
        """Extract labeled values and their page-relative UTF-16 citations."""
        return _call("document.fields", reviewedPages=self.pages, fields=labels)["fields"]

    def extract(self, kind: str) -> list[dict]:
        """Read common single-line invoice, receipt or contract labels in English, Spanish and French."""
        if kind not in _LABELS:
            raise ValueError("Expected invoice, receipt or contract")
        return self.fields(_LABELS[kind])

    def tables(self):
        """Suggest rectangular blocks of delimited lines, retaining their source positions."""
        for number, page in enumerate(self.pages, 1):
            rows = []
            style = None
            lines = page.splitlines()
            for line_number, line in enumerate([*lines, ""], 1):
                delimiter = "|" if "|" in line else "\t" if "\t" in line else "  "
                cells = (
                    line.strip().strip("|").split("|")
                    if delimiter == "|"
                    else line.split("\t")
                    if delimiter == "\t"
                    else re.split(" {2,}", line.strip())
                )
                key = (delimiter, len(cells))
                if key != style or len(cells) < 2:
                    if len(rows) >= 2:
                        yield {"page": number, "firstLine": line_number - len(rows), "rows": rows}
                    rows = []
                if len(cells) >= 2:
                    rows.append([cell.strip() for cell in cells])
                style = key

    def compare(self, newer: ReviewedDocument):
        """Yield page-numbered line differences between two approved snapshots."""
        for i in range(max(len(self.pages), len(newer.pages))):
            before = self.pages[i] if i < len(self.pages) else None
            after = newer.pages[i] if i < len(newer.pages) else None
            if before != after:
                yield (
                    i + 1,
                    list(
                        difflib.unified_diff(
                            before.split("\n") if before is not None else [],
                            after.split("\n") if after is not None else [],
                            fromfile="Earlier",
                            tofile="Later",
                            lineterm="",
                        )
                    ),
                )

    def export_pdf(self, destination: Path) -> None:
        """Create a new, unencrypted, text-only PDF. Never copy source PDF objects."""
        from .review_pdf import render

        data = render(self.pages)
        with open(destination, "xb", opener=lambda path, flags: os.open(path, flags, 0o600)) as file:
            file.write(data)


class DocumentWorkspace:
    """An encrypted local collection. Supply a host-managed 32-byte key."""

    def __init__(
        self,
        path: Path,
        key: bytes,
        *,
        model_root: Path,
        encoder: Path | None = None,
        reranker: Path | None = None,
        reader: Path | None = None,
        chat: Path | None = None,
        reviewer=None,
    ):
        if not isinstance(key, bytes) or len(key) != 32:
            raise ValueError("Expected a 32-byte key")
        if (reader and not reranker) or (reranker and not encoder):
            raise ValueError("Reader requires reranker and reranker requires encoder")
        self._database = {"encryptedPath": str(Path(path).absolute()), "keyHex": key.hex()}
        self._root = str(model_root)
        self._reviewer = reviewer
        self._encoder, self._reranker, self._reader, self._chat = encoder, reranker, reader, chat

    def extract(self, path: Path, policy: MaskingPolicy = MaskingPolicy(), *, pdf_ocr: str = "auto") -> Draft:
        """Extract and mask without opening the index. Missing models fail the request."""
        options = {
            "filePath": str(path),
            "modelRoot": self._root,
            "redactPII": True,
            "reconstructTables": True,
            "piiProtection": policy.preset,
        }
        if policy.terms:
            options["redactTerms"] = policy.terms
        if policy.fields:
            options["redactFields"] = policy.fields
        if Path(path).suffix.lower() == ".pdf":
            options["pdfOcr"] = pdf_ocr
        result = _call("document.extract", **options)
        return Draft(tuple(result["pages"]), result["redactions"])

    def index(self, document_id: str, approved: ReviewedDocument) -> dict:
        """Atomically add or replace one document without reindexing others."""
        if not isinstance(approved, ReviewedDocument):
            raise TypeError("Review and approve the pages before indexing")
        options = {"hybrid": {"modelPath": str(self._encoder)}} if self._encoder else {}
        return _call(
            "document.ingest",
            databasePath=self._database,
            id=document_id,
            reviewedPages=approved.pages,
            **options,
        )

    def remove(self, document_id: str):
        """Remove one document from the active collection."""
        return _call("rag.remove", databasePath=self._database, id=document_id)

    def ask_parts(self, questions: str, **options) -> list[dict]:
        """Answer up to eight explicit questions independently, preserving abstentions."""
        parts = re.split(r"(?<=[?？])\s+", questions.strip())
        if not parts[0] or len(parts) > 8:
            raise ValueError("Expected one to eight questions")
        return [dict(question=q, **self.ask(q, **options)) for q in parts]

    def ask(
        self, question: str, *, mode: str = "strict", document_ids: Sequence[str] | None = None, aliases=None
    ) -> dict:
        """Ask across selected IDs. Assisted hits and generated prose remain separate."""
        if mode not in ("strict", "assisted", "generative"):
            raise ValueError("Expected strict, assisted or generative")
        options = {"databasePath": self._database, "question": question}
        if document_ids is not None:
            if isinstance(document_ids, str):
                raise TypeError("Pass a list of IDs")
            options["documentIds"] = list(document_ids)
        if self._encoder:
            options["hybrid"] = {"modelPath": str(self._encoder)}
            if self._reranker:
                options["hybrid"]["rerankerPath"] = str(self._reranker)
        if mode == "generative":
            if not self._chat or aliases is not None:
                raise ValueError("Generation requires a local chat model and no aliases")
            result = _call("rag.answer", modelPath=str(self._chat), **options)
            result["generated"] = result.pop("answer")
            result["answer"] = None
        else:
            rewrite = {} if aliases is None else {"questionAliases": aliases}
            result = _call("rag.answer", answerMode="strict", **rewrite, **options)
            if mode == "assisted":
                if self._reranker:
                    options.update(reviewSentences=True, limit=3, minSimilarity=0)
                    if self._reader:
                        options["reviewModelPath"] = str(self._reader)
                result["suggestions"] = _call("rag.retrieve", **options)
        for hit in result["sources"] + result.get("suggestions", []):
            page = hit.get("metadata", {}).get("page")
            if (
                type(page) is not int
                or page < 1
                or document_ids is not None
                and hit["id"] not in options["documentIds"]
            ):
                raise ValueError("Missing page or out-of-scope citation")
        if mode == "assisted" and self._reviewer and not result["answer"]:
            result["highlight"] = self._reviewer.highlight(question, result["suggestions"])
        return dict(result, mode=mode)
