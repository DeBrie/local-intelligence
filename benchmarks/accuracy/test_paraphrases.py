from collections import Counter
import unittest

from paraphrases import ROOT, SIZES, SUITES, verify
from reliability import read


class Paraphrases(unittest.TestCase):
    def test_distinct_questions_and_exact_evidence(self):
        seen, paragraphs = set(), set()
        for name in SUITES:
            data = read(ROOT / name / "documents.json")
            self.assertEqual(set(data), {"natural"})
            documents = data["natural"]["documents"]
            questions = data["natural"]["questions"]
            self.assertEqual(len(documents), SIZES[name])
            for (paragraph,) in documents.values():
                self.assertTrue(paragraph.strip())
                self.assertNotIn(paragraph, paragraphs)
                paragraphs.add(paragraph)
            self.assertEqual(Counter(row[0] for row in questions), {"positive": 2 * SIZES[name], "unsupported": 2 * SIZES[name]})
            for kind, question, *gold in questions:
                key = question.strip().casefold()
                self.assertTrue(key)
                self.assertNotIn(key, seen)
                seen.add(key)
                if kind == "positive":
                    doc, page, quote = gold
                    self.assertEqual(page, 1)
                    self.assertTrue(quote.strip())
                    self.assertEqual(documents[doc][0].count(quote), 1, question)
                else:
                    self.assertFalse(gold)

    def test_count_pairs(self):
        pairs = read(ROOT / "counts.json")
        self.assertEqual(len(pairs), 32)
        self.assertEqual(len({question for _, *qs in pairs for question in qs}), 64)
        for text, positive, negative in pairs:
            self.assertTrue(text and positive and negative)
            self.assertNotEqual(positive, negative)

    def test_stored_reports_preserve_each_correct_answer(self):
        baseline = read(ROOT / "baseline.json")
        results = read(ROOT / "results.json")
        verify(results, baseline)
        first = read(ROOT / "first.json")
        verify(results, first)
        for name in SUITES:
            cases = read(ROOT / name / "documents.json")["natural"]
            positives = {q for kind, q, *_ in cases["questions"] if kind == "positive"}
            for report in (baseline[name], first[name], results[name]):
                self.assertEqual(set(report), {"natural"})
                row = report["natural"]
                self.assertEqual(row["documents"], len(cases["documents"]))
                self.assertEqual(row["questions"], len(cases["questions"]))
                self.assertEqual({k: v["cases"] for k, v in row["groups"].items()},
                                 Counter(q[0] for q in cases["questions"]))
                errors = {error["question"] for error in row["errors"]}
                self.assertEqual(len(errors), len(row["errors"]))
                self.assertLessEqual(errors, {q[1] for q in cases["questions"]})
                self.assertEqual(row["groups"]["positive"].get("correct_answers", 0),
                                 len(positives - errors))

    def test_citation_mismatch_fails_even_with_updated_snapshot(self):
        results = read(ROOT / "results.json")
        results["a"]["natural"]["citations"]["matches_gold"] += 1
        with self.assertRaises(ValueError):
            verify(results, read(ROOT / "baseline.json"))
