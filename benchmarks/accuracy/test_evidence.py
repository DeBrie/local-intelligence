"""Offline checks for the fixed SciFact evidence benchmark."""

import unittest

from evidence import check_response


class EvidenceTests(unittest.TestCase):
    def answer(self, reason, best, *logits):
        return {
            "status": "ok" if logits else "no_match",
            "answer": "[1] Evidence" if logits else None,
            "sources": [{"rerankScore": x} for x in logits],
            "evidence": {
                "minRerankScore": 0.0,
                "bestRerankScore": best,
                "reason": reason,
            },
        }

    def test_inclusive_cutoff_and_distinct_rejections(self):
        for reason, score, hits in [
            ("accepted", 0.0, [0.0]),
            ("no_candidates", None, []),
            ("below_threshold", -0.01, []),
        ]:
            self.assertEqual(check_response(self.answer(reason, score, *hits)), reason)

    def test_reject_inconsistent_reports(self):
        for answer in [
            self.answer("accepted", 1.0, 1.0, -0.01),
            self.answer("accepted", 1.0, 1.0, float("nan")),
            self.answer("accepted", 1.0, 1.0, 0.1, 0.5),
            self.answer("below_threshold", 1.0),
            self.answer("accepted", 1.0, 0.9),
            self.answer("accepted", 1.0),
            self.answer("no_candidates", -1.0),
            {**self.answer("below_threshold", -1.0), "answer": "Should abstain"},
        ]:
            with self.subTest(answer=answer), self.assertRaises(ValueError):
                check_response(answer)
