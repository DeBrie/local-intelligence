"""Blind-set integrity and exact answer scoring without requiring model files."""

import json
import unittest

from extractive import BASE, ROOT, ROUNDS, summarize, totals


class ExtractiveTest(unittest.TestCase):
    def test_independent_inputs(self):
        questions = set()
        for names in ROUNDS.values():
            for name in names:
                (cases,) = json.loads((BASE / name / "documents.json").read_text(encoding="utf-8")).values()
                rows = cases["questions"]
                self.assertEqual(len(rows), 200)
                self.assertEqual(len(cases["documents"]), 50)
                ids = set()
                for i in range(0, 200, 4):
                    light, near, indirect, miss = rows[i : i + 4]
                    self.assertEqual(
                        [x[0] for x in (light, near, indirect, miss)], ["positive", "unsupported"] * 2
                    )
                    self.assertEqual([len(x) for x in (light, near, indirect, miss)], [5, 2, 5, 2])
                    self.assertEqual(light[2:4], indirect[2:4])
                    self.assertEqual(light[3], 1)
                    ids.add(light[2])
                    self.assertEqual(cases["documents"][light[2]], [light[4] + " " + indirect[4]])
                self.assertEqual(ids, set(cases["documents"]))
                questions.update(x[1].casefold().strip() for x in rows)
        self.assertEqual(len(questions), sum(len(names) * 200 for names in ROUNDS.values()))
        for family in ("verification", "semantics", "paraphrases"):
            for path in (ROOT / family).glob("*/documents.json"):
                for cases in json.loads(path.read_text(encoding="utf-8")).values():
                    self.assertFalse(
                        questions.intersection(x[1].casefold().strip() for x in cases["questions"])
                    )

    def test_target_is_strict_on_unsupported_and_inclusive_on_exact(self):
        def set_results(exact, unsupported):
            return {
                "extractive": {
                    "exact": list(range(exact)),
                    "unsupported": list(range(unsupported)),
                    "indirect": 0,
                    "incorrect": [],
                }
            }

        self.assertTrue(totals({"a": set_results(60, 0)})["target_met"])
        self.assertFalse(totals({"a": set_results(59, 0)})["target_met"])
        self.assertFalse(totals({"a": set_results(80, 1)})["target_met"])
        self.assertTrue(totals({"a": set_results(62, 1), "b": set_results(58, 0)})["target_met"])

    def test_snapshot_indexes(self):
        for name, sets in ROUNDS.items():
            results = json.loads((BASE / f"{name}.json").read_text())
            self.assertEqual(set(results), set(sets))
            for report in results.values():
                for mode in ("strict", "extractive"):
                    stats = report[mode]
                    used = set()
                    for key in ("exact", "incorrect", "unsupported"):
                        for i in stats[key]:
                            self.assertIn(i, range(200))
                            self.assertEqual(i % 2, int(key == "unsupported"))
                            self.assertNotIn(i, used)
                            used.add(i)
                    self.assertEqual(stats["indirect"], sum(i % 4 == 2 for i in stats["exact"]))

    def test_credit_requires_full_quote_and_right_page(self):
        positive = ["positive", "Where?", "a", 2, "Here."]
        cases = {
            "documents": {"a": ["Here.", "Here."]},
            "questions": [positive, ["unsupported", "When?"], positive, positive],
        }

        def response(page, text):
            return {
                "status": "ok",
                "answer": "[1] " + text,
                "sources": [{"id": "a", "text": text, "metadata": {"page": page}}],
            }

        good = response(2, "Here.")
        rows = [response(1, "Here."), good, good, response(2, "Here")]
        self.assertEqual(
            summarize(cases, rows), {"exact": [2], "incorrect": [0, 3], "unsupported": [1], "indirect": 1}
        )
        for bad in (
            response(0, "Here."),
            response(2, "There."),
            dict(good, answer="Other answer"),
            dict(good, status="no_match"),
        ):
            with self.assertRaises(ValueError):
                summarize(cases, [bad] + rows[1:])
        with self.assertRaises(ValueError):
            summarize(cases, rows[:-1])
