"""Offline scorer tests, with no dataset or SDK binary required."""
import collections
from pathlib import Path
import tempfile
import unittest

import evaluate


class RetrievalMetrics(unittest.TestCase):
    def test_duplicates_consume_ranks_but_recall_counts_unique_documents(self):
        metrics = evaluate.score(["x", "x", "a", "a", "z"], {"a", "b"})
        self.assertEqual(metrics["recall_at_1"], 0)
        self.assertEqual(metrics["recall_at_5"], 0.5)
        self.assertEqual(metrics["hit_at_5"], 1)
        self.assertAlmostEqual(metrics["mrr_at_5"], 1 / 3)

    def test_abstention_and_missing_gold_have_distinct_denominators(self):
        counts = collections.Counter()
        for hits, gold in [([], set()), (["x"], set()), ([], {"a"}), (["a"], {"a", "b"})]:
            counts.update(evaluate.score(hits, gold))
        result = evaluate.summarize(counts)
        self.assertEqual(result["absent"], 2)
        self.assertEqual(result["abstained_absent"], 1)
        self.assertEqual(result["abstained_present"], 1)
        self.assertEqual(result["recall_at_1"], 0.25)
        self.assertEqual(result["mrr_at_5"], 0.5)


class PiiMetrics(unittest.TestCase):
    def test_partial_and_duplicate_predictions(self):
        gold = [{"start": 1, "end": 4, "label": "email", "text": "a@b"}]
        partial = {"startIndex": 2, "endIndex": 4, "type": "email_address"}
        exact = dict(partial, endIndex=5)
        counts, expected, actual, overlap = evaluate.pii_counts("🙂A@B", gold, [partial])
        self.assertEqual((expected, actual, overlap), (3, 2, 2))
        self.assertEqual(counts["email_address", "fn"], 1)
        self.assertEqual(counts["email_address", "fp"], 1)
        counts, *_ = evaluate.pii_counts("🙂A@B", gold, [exact, exact])
        self.assertEqual(counts["email_address", "tp"], 1)
        self.assertEqual(counts["email_address", "fp"], 1)

    def test_unmapped_types_still_count_for_masking(self):
        spans = [{"start": 0, "end": 2, "label": "first_name", "text": "Al"}]
        counts, expected, actual, overlap = evaluate.pii_counts(
            "Al.", spans, [{"startIndex": 0, "endIndex": 3, "type": "person"}])
        self.assertFalse(counts)
        self.assertEqual((expected, actual, overlap), (2, 3, 2))
        self.assertEqual(evaluate.rates(2, 1, 0)["f1"], 0.8)

    def test_invalid_gold_offsets_abort(self):
        with self.assertRaises(ValueError):
            evaluate.pii_counts("a", [{"start": 1, "end": 2}], [])


class Assets(unittest.TestCase):
    def test_reject_changed_bytes(self):
        with tempfile.TemporaryDirectory() as folder:
            fixture = Path(folder) / "fixture"
            fixture.write_bytes(b"unexpected")
            with self.assertRaisesRegex(ValueError, "Checksum mismatch"):
                evaluate.verify(fixture, "0" * 64)
