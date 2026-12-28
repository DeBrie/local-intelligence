import json
import unittest
from holdout_review import HERE, PRIVACY_ONLY, SUITES, score, verify_policy


class Fixtures(unittest.TestCase):
    def test_splits_have_distinct_examples_and_valid_annotations(self):
        questions, records = set(), set()
        for suite in (*SUITES, PRIVACY_ONLY):
            folder = HERE / suite
            documents = {}
            if suite != PRIVACY_ONLY:
                documents = json.loads((folder / "documents.json").read_text(encoding="utf-8"))
            for cases in documents.values():
                for group, question, *gold in cases["questions"]:
                    self.assertNotIn(question, questions)
                    questions.add(question)
                    if group == "positive":
                        doc, page, quote = gold
                        self.assertGreaterEqual(page, 1)
                        self.assertIn(quote, cases["documents"][doc][page - 1])
                    else:
                        self.assertFalse(gold)
            labels = json.loads((folder / "masking.json").read_text(encoding="utf-8"))
            for rows in labels.values():
                for text, secrets, preserve in rows:
                    self.assertNotIn(text, records)
                    records.add(text)
                    score(text, secrets, preserve, [], {"redactedText": text, "redactions": 0})


class RegressionChecks(unittest.TestCase):
    def test_unsupported_answer_cannot_be_blessed(self):
        report = {"documents": {"sample": {
            "citations": {"total": 1, "matches_gold": 0, "verbatim_at_source": 1},
            "groups": {"positive": {"cases": 1, "unsupported_answers": 1}},
        }}}
        with self.assertRaises(ValueError):
            verify_policy(report)
        report["documents"]["sample"]["citations"]["matches_gold"] = 1
        report["documents"]["sample"]["groups"]["wrong_scope"] = {"cases": 1}
        with self.assertRaises(ValueError):
            verify_policy(report)

    def test_extra_rules_must_preserve_model_coverage(self):
        report = {"documents": {}, "masking": {
            "standard": {"sample": {"fully_masked": 1, "exposed_units": 1}},
            "enhanced": {"sample": {"fully_masked": 1, "exposed_units": 2}},
        }}
        with self.assertRaises(ValueError):
            verify_policy(report)

    def test_known_reports_retain_coverage(self):
        # First-pass failures stay in separate files. A wholesale abstention
        # or blanket mask must not be able to pass via a snapshot update.
        for name in (*SUITES, PRIVACY_ONLY):
            report = json.loads((HERE / name / "results.json").read_text(encoding="utf-8"))
            verify_policy(report)
            positive = [row["groups"]["positive"] for row in report["documents"].values()]
            self.assertGreaterEqual(sum(g.get("correct_answers", 0) for g in positive),
                                    0.5 * sum(g["cases"] for g in positive), name)
            for policy in ("enhanced", "contract", "business"):
                rows = report["masking"][policy].values()
                self.assertEqual(sum(x["exposed_units"] for x in rows), 0, (name, policy))
                self.assertGreater(sum(x["preserved"] for x in rows), 0, (name, policy))


class MaskScoring(unittest.TestCase):
    def test_overlapping_categories_do_not_double_count_units(self):
        result = score("abc", ["abc"], [], [{"startIndex": 0, "endIndex": 2},
                                             {"startIndex": 1, "endIndex": 3}],
                       {"redactedText": "[REDACTED]", "redactions": 1})
        self.assertEqual(result["fully_masked"], 1)
        self.assertEqual(result["sensitive_units"], 3)

    def test_partial_mask_does_not_count_as_hidden(self):
        result = score("🚲abc 12", ["abc"], ["12"], [{"startIndex": 2, "endIndex": 4}],
                       {"redactedText": "🚲[REDACTED]c 12", "redactions": 1})
        self.assertEqual(result["exposed_units"], 1)
        self.assertEqual(result["fully_masked"], 0)
        self.assertEqual(result["preserved"], 1)

    def test_no_secret_control_and_preserved_fields(self):
        result = score("Box 18", [], ["18"], [{"startIndex": 4, "endIndex": 6}],
                       {"redactedText": "Box [REDACTED]", "redactions": 1})
        self.assertEqual(result["preserved"], 0)
        self.assertEqual(result["altered_controls"], 1)
        self.assertEqual(result["unlabelled_units_masked"], 2)

    def test_invalid_boundaries_and_annotations_fail(self):
        with self.assertRaises(ValueError):
            score("🚲abc", ["abc"], [], [{"startIndex": 1, "endIndex": 3}], {})
        with self.assertRaises(ValueError):
            score("a a", ["a"], [], [], {})
        with self.assertRaises(ValueError):
            score("abc", ["abc"], ["a"], [], {})
        with self.assertRaises(ValueError):
            score("abc", ["abc"], [], [], {"redactedText": "[REDACTED]", "redactions": 1})
