"""Model-free checks for the blind sets and evidence scoring."""

import json
import unittest

from verification import BLIND, ROOT, calibrate, summarize


class VerificationTest(unittest.TestCase):
    def test_blind_sets(self):
        questions = set()
        for name in BLIND:
            path = ROOT / "verification" / name / "documents.json"
            (cases,) = json.loads(path.read_text(encoding="utf-8")).values()
            self.assertEqual(len(cases["documents"]), 50)
            rows = cases["questions"]
            self.assertEqual(len(rows), 200)
            documents = set()
            for i in range(0, 200, 4):
                first, near, second, miss = rows[i : i + 4]
                self.assertEqual([x[0] for x in (first, near, second, miss)], ["positive", "unsupported"] * 2)
                self.assertEqual(len(near), 2)
                self.assertEqual(len(miss), 2)
                self.assertEqual(first[2:4], second[2:4])
                self.assertEqual(first[3], 1)
                documents.add(first[2])
                self.assertEqual([first[4] + " " + second[4]], cases["documents"][first[2]])
                questions.update(x[1].casefold() for x in (first, near, second, miss))
            self.assertEqual(len(documents), 50)
        self.assertEqual(len(questions), 600)
        for path in (ROOT / "semantics").glob("*/documents.json"):
            (cases,) = json.loads(path.read_text(encoding="utf-8")).values()
            self.assertFalse(questions.intersection(x[1].casefold() for x in cases["questions"]))

    def test_threshold_excludes_ties_and_requires_full_set(self):
        rows = [{"gold": [], "rank": i, "support": 1} for i in range(800)]
        with self.assertRaises(ValueError):
            calibrate(rows, 1)
        self.assertEqual(calibrate(rows + [{"gold": ["quote"]}] * 800, 1), 795)

    def test_no_credit_for_passages_or_wrong_pages(self):
        gold = ["id", 1, "Quoted."]
        other = ["id", 2, "Quoted."]
        row = {"gold": gold, "source": gold, "top3": [gold], "strict": [], "rank": 4, "support": 1}
        rows = [
            row,
            dict(row, gold=[], rank=5),
            dict(row, source=other, rank=6),
            dict(row, gold=[], strict=[other]),
        ]
        result = summarize(rows, {"reader": 4, "verified": 5, "coverage": 4})
        self.assertEqual(result["top3"], 2)
        self.assertEqual(result["strict"]["unsupported"], [3])
        self.assertEqual(result["verified"]["exact"], [])
        self.assertEqual(result["verified"]["incorrect"], [2])
        self.assertEqual(result["verified"]["unsupported"], [1, 3])
        self.assertEqual(result["coverage"]["exact"], [0])
