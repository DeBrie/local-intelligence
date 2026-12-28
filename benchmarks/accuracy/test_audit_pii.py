import json
import unittest
from contextlib import contextmanager
from pathlib import Path
from unittest.mock import patch

from audit_pii import audit, coverage, parallel_audit, prose_sample


class SensitiveCoverage(unittest.TestCase):
    def test_audit_snapshots_use_matching_samples_and_account_for_every_value(self):
        folder = Path(__file__).parent / "holdout" / "nemotron"
        samples = [(n, n, None) for n in (5000, 15000, 23000, 25500)]
        samples.extend([("prose", 8000, "prose"), ("prose-16000", 16000, "prose"),
                        ("long-prose", 2000, "long-prose"),
                        ("long-prose-11500", 11500, "long-prose")])
        for sample, offset, kind in samples:
            with self.subTest(offset=offset):
                reports = []
                for version in ("before", "enhanced"):
                    path = folder / f"{version}-{sample}.json"
                    report = json.loads(path.read_text(encoding="utf-8"))
                    overall = report["overall"]
                    labels = report["by_label"]
                    self.assertEqual(report["offset"], offset)
                    self.assertEqual(report["policy"], "enhanced")
                    self.assertEqual(report.get("sample"), kind)
                    self.assertEqual(overall["records"], 1000)
                    for key in ("values", "fully_hidden"):
                        self.assertEqual(overall[key], sum(row[key] for row in labels.values()))
                    self.assertLessEqual(overall["records_with_leaks"],
                                         overall["values"] - overall["fully_hidden"])
                    reports.append(report)
                before, after = reports
                for key in ("total_units", "sensitive_units"):
                    self.assertEqual(before["overall"][key], after["overall"][key])
                def frequencies(report):
                    return {label: row["values"] for label, row in report["by_label"].items()}
                self.assertEqual(frequencies(before), frequencies(after))
                self.assertGreater(after["overall"]["fully_hidden"], before["overall"]["fully_hidden"])
                self.assertLess(after["overall"]["records_with_leaks"], before["overall"]["records_with_leaks"])

    def test_prose_filter_selects_unique_narratives_without_reading_annotations(self):
        narrative = "Yesterday I visited the office after lunch and spoke to the team. We exchanged ideas and agreed to meet at 10:15 next week to go over the work."
        rows = [(prefix + narrative, None) for prefix in
                ("--|--", "Name: ", "<p>", "user=", "**Heading**", "a\nb\nc\n")]
        rows.extend([("Too short. Hi.", None), (narrative, None), (narrative, "duplicate")])
        self.assertEqual(prose_sample(rows), [(narrative, None)])

    def test_counts_whole_values_and_unlabelled_masking(self):
        text = "💡AB ∆C"
        spans = [dict(start=1, end=3, text="AB", label="id"),
                 dict(start=4, end=6, text="∆C", label="id")]
        entities = [dict(startIndex=2, endIndex=3, type="custom"),
                    dict(startIndex=3, endIndex=6, type="person"),
                    dict(startIndex=5, endIndex=6, type="custom")]
        counts, labels = coverage(text, spans, entities)
        self.assertEqual(labels["id"], dict(values=2, fully_hidden=1, exposed_units=1))
        self.assertEqual(counts, dict(records=1, records_with_leaks=1, sensitive_units=4,
                                      exposed_units=1, unlabelled_units_masked=1, total_units=7))

    def test_rejects_split_surrogates(self):
        with self.assertRaises(ValueError):
            coverage("💡", [], [dict(startIndex=1, endIndex=2, type="person")])

    def test_parallel_and_single_process_counts_match(self):
        rows = [(x, repr([dict(start=0, end=1, text=x, label="id")])) for x in "ABCDE"]

        def fake(text, **options):
            return [] if text == "C" else [dict(startIndex=0, endIndex=1, type="custom")]

        @contextmanager
        def session(threads):
            yield fake

        with patch("audit_pii.evaluate.sdk", session):
            result = parallel_audit(rows, "enhanced", 3)
        self.assertEqual(result, audit(rows, fake, "enhanced"))
        self.assertEqual(result["overall"]["records_with_leaks"], 1)

    def test_high_recall_reaches_the_detector_alongside_its_model(self):
        def detector(**options):
            self.assertEqual(options["piiEntityMode"], "highRecall")
            self.assertEqual(options["piiEntityModelPath"], "local.bin")
            self.assertEqual(options["minConfidence"], 0.5)
            return []

        audit([("OK", "[]")], detector, "enhanced", Path("local.bin"), True)
