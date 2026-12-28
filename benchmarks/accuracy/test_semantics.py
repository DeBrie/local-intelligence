from collections import Counter
import unittest

from reliability import read
from semantics import ROOT, SUITES, summarize, verify


class Semantics(unittest.TestCase):
    def test_independent_questions_and_evidence(self):
        questions, documents = set(), set()
        for name in SUITES:
            data, = read(ROOT / name / "documents.json").values()
            self.assertEqual(len(data["documents"]), 50)
            self.assertEqual(Counter(q[0] for q in data["questions"]),
                             {"positive": 100, "unsupported": 100})
            for paragraph, in data["documents"].values():
                self.assertTrue(paragraph.strip())
                self.assertNotIn(paragraph, documents)
                documents.add(paragraph)
            quotes = set()
            for label, q, *gold in data["questions"]:
                self.assertNotIn(q.strip().casefold(), questions)
                questions.add(q.strip().casefold())
                if label == "positive":
                    doc, page, sentence = gold
                    self.assertEqual(page, 1)
                    self.assertEqual(data["documents"][doc][0].count(sentence), 1)
                    self.assertNotIn((doc, sentence), quotes)
                    quotes.add((doc, sentence))
                else:
                    self.assertFalse(gold)
            self.assertEqual(Counter(doc for doc, _ in quotes),
                             dict.fromkeys(data["documents"], 2))
        pairs = read(ROOT / "contrast.json")
        self.assertEqual(len(pairs), 48)
        self.assertEqual(len({q for _, *qs in pairs for q in qs}), 96)

    def test_individual_answers_preserved(self):
        results = read(ROOT / "results.json")
        for name in (*SUITES, "contrast"):
            if name == "contrast":
                positives = {q for _, q, _ in read(ROOT / "contrast.json")}
            else:
                data, = read(ROOT / name / "documents.json").values()
                positives = {q for kind, q, *_ in data["questions"] if kind == "positive"}
            answered = results[name]["correct"]
            self.assertEqual(sorted(set(answered)), answered)
            self.assertLessEqual(set(answered), positives)
        for report in ("baseline", "first"):
            verify(results, read(ROOT / f"{report}.json"))
        baseline = read(ROOT / "baseline.json")
        results["contrast"]["correct"].remove(baseline["contrast"]["correct"][0])
        with self.assertRaises(ValueError):
            verify(results, baseline)

    def test_wrong_citation_fails_even_if_snapshot_is_replaced(self):
        row = {"citations": {"total": 1, "matches_gold": 0, "verbatim_at_source": 1}}
        with self.assertRaises(ValueError):
            summarize({}, row)
