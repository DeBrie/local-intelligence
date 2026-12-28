import unittest

from holdout_review import score, verify_policy
from reliability import ROOT, read, reviewed, review_index


class Reliability(unittest.TestCase):
    def test_strict_answers_keep_prior_evidence(self):
        before = read(ROOT / "baseline-documents.json")
        current = read(ROOT / "documents.json")
        self.assertEqual(before.keys(), current.keys())
        seen = set()
        gains = 0
        for suite, groups in current.items():
            verify_policy({"documents": groups})
            for key, cases in read(ROOT / suite / "documents.json").items():
                result = groups[key]
                misses = {e["question"] for e in result["errors"]}
                earlier = {e["question"] for e in before[suite][key]["errors"]}
                self.assertLessEqual(misses, earlier)
                gains += len(earlier - misses)
                quotes = 0
                for kind, question, *gold in cases["questions"]:
                    self.assertNotIn(question, seen)
                    seen.add(question)
                    if kind == "positive":
                        doc, page, sentence = gold
                        self.assertIn(sentence, cases["documents"][doc][page - 1])
                        quotes += int(question not in misses)
                    else:
                        self.assertFalse(gold)
                self.assertEqual(quotes, result["citations"]["total"])
                self.assertEqual(len(cases["questions"]),
                                 sum(v["cases"] for v in result["groups"].values()))
        self.assertGreater(gains, 0)

    def test_no_extra_control_or_public_losses(self):
        current = read(ROOT / "messages.json")
        before = read(ROOT / "baseline-messages.json")
        self.assertEqual(current.keys(), before.keys())
        seen = set()
        for suite, groups in current.items():
            for key, rows in read(ROOT / suite / "masking.json").items():
                original, result = before[suite][key], groups[key]
                for text, values, public in rows:
                    self.assertNotIn(text, seen)
                    seen.add(text)
                    score(text, values, public, [], dict(redactedText=text, redactions=0))
                self.assertEqual(result["records"], len(rows))
                self.assertEqual(result["values"], sum(len(r[1]) for r in rows))
                self.assertEqual(result["preserve_values"], sum(len(r[2]) for r in rows))
                if suite == "rates":
                    # The live scorer also verifies both amounts character by character.
                    self.assertEqual(result["rows_with_misses"], [23, 24])
                    self.assertEqual(result["fully_masked"], result["values"] - 2)
                    self.assertEqual(result["exposed_units"], len(" a year per month"))
                else:
                    self.assertEqual(result["fully_masked"], result["values"])
                    self.assertEqual(result["exposed_units"], 0)
                self.assertGreaterEqual(result["preserved"], original["preserved"])
                self.assertLessEqual(set(result["rows_with_lost_values"]),
                                     set(original["rows_with_lost_values"]))
                for metric in ("altered_controls", "unlabelled_units_masked"):
                    self.assertLessEqual(result[metric], original[metric])

    def test_non_value_decision_cannot_hide_new_loss(self):
        text = "📄 Dr."
        spans = [dict(start=2, end=5, text="Dr.", label="title")]
        decisions = {0: dict(status="non_value", label="title", visible=[[5, 6]])}
        partial = [dict(type="custom", startIndex=3, endIndex=5)]
        counts = reviewed(text, spans, partial, decisions)
        self.assertEqual(counts["records_with_leaks"], 1)
        self.assertEqual(counts["exposed_units"], 1)
        self.assertEqual(counts["unresolved_units"], 0)
        self.assertEqual(reviewed(text, spans, [], decisions)["unresolved_units"], 2)
        decisions[0]["visible"] = [[2, 6]]
        with self.assertRaises(ValueError):
            reviewed(text, spans, partial, decisions)

    def test_raw_corpus_and_reviewed_exposures(self):
        before = read(ROOT / "baseline-corpus.json")
        current = read(ROOT / "corpus.json")
        self.assertEqual(before.keys(), current.keys())
        for name, old in before.items():
            report = current[name]
            index = review_index(name)
            items = [item for row in index.values() for item in row.values()]
            self.assertEqual(len(index), old["records_with_leaks"])
            self.assertEqual(len(items), old["values"] - old["fully_hidden"])
            for key in ("records", "values", "sensitive_units", "total_units"):
                self.assertEqual(report[key], old[key])
            self.assertLessEqual(report["unlabelled_units_masked"], old["unlabelled_units_masked"])
            self.assertEqual(report["unresolved_units"], 0)
            self.assertEqual(report["unresolved_records"], 0)
            self.assertEqual(report["exposed_units"] + old["unresolved_units"], old["exposed_units"])
            self.assertEqual(report["fully_hidden"] - old["fully_hidden"],
                             sum(item["status"] == "sensitive_context" for item in items))
