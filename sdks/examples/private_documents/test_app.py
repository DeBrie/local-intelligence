"""Run from this directory after installing the SDK and Textual."""

import secrets
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

from app import Desk, DocumentWorkspace, MaskingPolicy, citation
from local_intelligence_sdk.documents import Draft
from textual.widgets import Input, RichLog, TextArea


class DeskTest(unittest.IsolatedAsyncioTestCase):
    def test_visual_citation_checks_utf16(self):
        hit = {
            "id": "item",
            "metadata": {"page": 2},
            "text": "🌱 Here.",
            "review": {"startIndex": 3, "endIndex": 8, "quote": "Here."},
        }
        self.assertIn("🌱 Here.", citation(hit).plain)
        hit["review"]["quote"] = "Elsewhere."
        with self.assertRaises(ValueError):
            citation(hit)

    async def test_only_approved_edits_are_saved(self):
        with TemporaryDirectory() as folder:
            index = Path(folder) / "notes.li"
            ws = DocumentWorkspace(index, secrets.token_bytes(32), model_root=Path(folder))
            desk = Desk(ws, MaskingPolicy())
            draft = Draft(("missed", "The renewal fee is £450."), 0)
            with patch.object(ws, "extract", return_value=draft):
                async with desk.run_test(size=(125, 38)) as pilot:
                    await pilot.click("#load")
                    await pilot.pause()
                    self.assertTrue(desk.query_one("#save").disabled)
                    desk.query_one(TextArea).load_text("[REDACTED]")
                    await pilot.click("#approve")
                    self.assertTrue(desk.query_one("#save").disabled)
                    self.assertFalse(index.exists())
                    await pilot.click("#approve")
                    await pilot.click("#save")
                    await pilot.pause()
                    self.assertEqual(desk.history[-1][1].pages[0], "[REDACTED]")
                    desk.query_one("#question", Input).value = "What is the renewal fee? Who paid?"
                    await pilot.click("#ask")
                    await pilot.pause()
                    text = "\n".join(line.text for line in desk.query_one(RichLog).lines)
                    self.assertIn("page 2", text)
                    self.assertIn("£450", text)
                    self.assertIn("no match", text)
                    self.assertNotIn("missed", text)


if __name__ == "__main__":
    unittest.main()
