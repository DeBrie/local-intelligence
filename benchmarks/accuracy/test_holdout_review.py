import json
import unittest
from holdout_review import CHALLENGES, HERE, PRIVACY_ONLY, SUITES, score, verify_policy
from review_passages import verify_review


class Fixtures(unittest.TestCase):
    def test_splits_have_distinct_examples_and_valid_annotations(self):
        questions, records = set(), set()
        for suite in (*SUITES, *CHALLENGES, *PRIVACY_ONLY):
            folder = HERE / suite
            documents = {}
            if suite not in PRIVACY_ONLY:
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
    def test_review_uses_original_page_and_utf16(self):
        docs = {"note": ["Archive. 🧩 Case closed."]}
        item = dict(quote="Case closed.", startIndex=3, endIndex=15, score=-3.0)
        hit = dict(id="note", metadata={"page": 1}, text="🧩 Case closed.", review=item)
        verify_review(hit, docs)
        for patch in (dict(quote="case closed."), dict(score=float("inf")),
                      dict(startIndex=1), dict(endIndex=16)):
            with self.assertRaises(ValueError):
                verify_review(hit | {"review": item | patch}, docs)
        with self.assertRaises(ValueError):
            verify_review(hit | {"metadata": {"page": 0}}, docs)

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

    def test_challenges_separate_review_hits_from_strict_support(self):
        for suite in CHALLENGES:
            folder = HERE / suite
            report = json.loads((folder / "results.json").read_text(encoding="utf-8"))
            verify_policy(report)
            search = json.loads((folder / "retrieval.json").read_text(encoding="utf-8"))
            first = json.loads((folder / "first-pass.json").read_text(encoding="utf-8"))
            self.assertEqual(set(search), set(report["documents"]))
            for name, group in report["documents"].items():
                positive = group["groups"]["positive"]
                original = first["documents"][name]["groups"]["positive"]
                n = positive["cases"]
                self.assertEqual(n, original["cases"])
                self.assertGreaterEqual(positive.get("correct_answers", 0),
                                        original.get("correct_answers", 0))
                hits = search[name]
                self.assertEqual(hits["answerable"], n)
                self.assertEqual(hits["unanswerable"], group["questions"] - n)
                self.assertLessEqual(hits["unanswerable_with_hit"], hits["unanswerable"])
                self.assertGreaterEqual(hits["first_highlight_matches_gold"], n / 2)
                self.assertLessEqual(hits["first_highlight_matches_gold"], hits["top_one_contains_gold"])
                self.assertLessEqual(hits["first_highlight_matches_gold"], hits["any_highlight_matches_gold"])
                self.assertLessEqual(hits["any_highlight_matches_gold"], hits["top_three_contain_gold"])
                self.assertLessEqual(hits["top_one_contains_gold"], hits["top_three_contain_gold"])
                self.assertLessEqual(hits["top_three_contain_gold"], n)
                self.assertGreaterEqual(hits["top_three_contain_gold"], 0.9 * n)
            earlier = json.loads((folder / "before.json").read_text(encoding="utf-8"))
            for group, result in report["masking"]["enhanced"].items():
                old = earlier["masking"]["enhanced"][group]
                self.assertEqual(result["values"], old["values"])
                self.assertGreaterEqual(result["fully_masked"], old["fully_masked"])
                self.assertGreaterEqual(result["fully_masked"],
                                        first["masking"]["enhanced"][group]["fully_masked"])
                self.assertGreater(result["preserved"], result["preserve_values"] / 2)

    def test_independent_notes_keep_public_text(self):
        folder = HERE / "check-notes"
        reports = []
        for name in ("before", "first-pass", "results"):
            report = json.loads((folder / f"{name}.json").read_text(encoding="utf-8"))
            verify_policy(report)
            self.assertFalse(report["documents"])
            reports.append(report["masking"]["enhanced"]["messages"])
        for row in reports:
            self.assertEqual(row["records"], 40)
            self.assertEqual(row["values"], 37)
            self.assertEqual(row["preserve_values"], 89)
        self.assertGreaterEqual(reports[-1]["fully_masked"],
                                max(row["fully_masked"] for row in reports[:-1]))
        self.assertGreater(reports[-1]["preserved"], reports[-1]["preserve_values"] / 2)

    def test_known_reports_retain_coverage(self):
        # First-pass failures stay in separate files. A wholesale abstention
        # or blanket mask must not be able to pass via a snapshot update.
        for name in (*SUITES, "confirmation"):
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
