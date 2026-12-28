import json
import unittest

from form_review import ROOT, extract
from holdout_review import score


class FormReview(unittest.TestCase):
    def test_distinct_labels_and_configured_coverage(self):
        seen = set()
        for suite in ("forms", "forms-check"):
            rows = json.loads((ROOT / suite / "forms.json").read_text(encoding="utf-8"))
            private_count = public_count = 0
            for row in rows:
                text, private, public = row["text"], row["private"], row["public"]
                self.assertNotIn(text, seen)
                seen.add(text)
                self.assertTrue(private.keys().isdisjoint(public))
                private_count += len(private)
                public_count += len(public)
                score(text, private.values(), public.values(), [],
                      {"redactedText": text, "redactions": 0})
            for snapshot in ("first-pass.json", "results.json"):
                report = json.loads((ROOT / suite / snapshot).read_text(encoding="utf-8"))
                self.assertEqual(report["configured"]["fully_masked"], private_count)
                for counts in report.values():
                    self.assertEqual(counts["records"], len(rows))
                    self.assertEqual(counts["values"], private_count)
                    self.assertEqual(counts["preserve_values"], public_count)
                    self.assertLessEqual(counts["public_fields_cited"], counts["preserved"])
                    self.assertGreater(counts["public_fields_cited"], public_count / 2)
            self.assertEqual(report["automatic"]["exposed_units"], 0)

    def test_citations_use_page_relative_utf16_offsets(self):
        quote = "Topic: Space"
        source = dict(quote=quote, startIndex=3, endIndex=15, page=2)
        field = dict(label="Topic", status="found", value="Space", citations=[source])

        def call(**kwargs):
            return {"fields": [field]}

        def check():
            return extract(call, "🛰\n" + quote, {"Topic": "Space"})

        self.assertEqual(check(), 1)
        for key, bad in (("page", 1), ("startIndex", 2), ("endIndex", 14), ("quote", "Space")):
            field["citations"] = [source | {key: bad}]
            with self.assertRaises(ValueError):
                check()
        field.update(status="redacted", value=None)
        with self.assertRaises(ValueError):
            check()
