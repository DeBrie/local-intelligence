import json
import unittest
from collections import Counter

from holdout_review import CHALLENGES, HERE, PRIVACY_ONLY, SUITES as PREVIOUS, score
from model_review import FRESH, QUESTIONS_ONLY, ROOT, SUITES, support_label


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


class ModelReview(unittest.TestCase):
    def test_splits_and_labels(self):
        seen = set()
        for folder in [*(HERE / s for s in (*PREVIOUS, *CHALLENGES, *PRIVACY_ONLY)),
                       *(ROOT / s for s in SUITES + QUESTIONS_ONLY)]:
            if (folder / "documents.json").is_file():
                for group in read(folder / "documents.json").values():
                    for kind, question, *gold in group["questions"]:
                        self.assertNotIn(question, seen)
                        seen.add(question)
                        if kind == "positive":
                            doc, page, quote = gold
                            self.assertGreaterEqual(page, 1)
                            self.assertIn(quote, group["documents"][doc][page - 1])
                        else:
                            self.assertFalse(gold)
            if folder.name in QUESTIONS_ONLY:
                continue
            for rows in read(folder / "masking.json").values():
                for text, private, public in rows:
                    self.assertNotIn(text, seen)
                    seen.add(text)
                    score(text, private, public, [], dict(redactedText=text, redactions=0))

    def test_non_finite_or_incomplete_support_is_invalid(self):
        self.assertFalse(support_label([]))
        self.assertFalse(support_label([{"review": {}}]))
        for item in [dict(recommended=True), dict(supportScore=float("nan"), recommended=True),
                     dict(supportScore=-1, recommended=False), dict(supportScore=1, recommended=1)]:
            with self.assertRaises(ValueError):
                support_label([{"review": item}])

    def test_review_highlights_are_not_automatic_answers(self):
        total = Counter()
        for suite in SUITES + QUESTIONS_ONLY:
            folder = ROOT / suite
            report = read(folder / "semantic.json")
            baseline = read(folder / "baseline-semantic.json")
            for name, group in read(folder / "documents.json").items():
                strict = report[name]["strict"]
                search = report[name]["search"]
                labels = Counter(q[0] for q in group["questions"])
                self.assertEqual(search["answerable"], labels["positive"])
                self.assertEqual(search["unsupported"], labels["unsupported"])
                self.assertEqual(strict["unsupported"]["abstained"], labels["unsupported"])
                self.assertEqual(strict["positive"].get("unsupported_answers", 0), 0)
                self.assertEqual(search["incorrect_recommendations"], 0)
                self.assertEqual(search["unsupported_recommended"], 0)
                self.assertLessEqual(search["correct_recommendations"], search["exact_first_highlight"])
                self.assertLessEqual(search["exact_first_highlight"], search["top_three_contain_gold"])
                self.assertLessEqual(search["top_three_contain_gold"], labels["positive"])
                correct = strict["positive"].get("correct_answers", 0)
                earlier = baseline[name]["strict"]["positive"].get("correct_answers", 0)
                self.assertGreaterEqual(correct, earlier)
                self.assertLessEqual(correct + search["correct_after_strict_abstention"],
                                     labels["positive"])
                total["strict_gain"] += correct - earlier
                total.update(search)
        self.assertGreaterEqual(total["strict_gain"], 30)
        self.assertGreaterEqual(total["correct_after_strict_abstention"], 15)
        self.assertGreaterEqual(total["top_three_contain_gold"], 0.95 * total["answerable"])

    def test_private_values_and_controls(self):
        models = set()
        for suite in SUITES:
            folder = ROOT / suite
            report = read(folder / "privacy.json")
            models.add(report["entity_model_sha256"])
            for name, rows in read(folder / "masking.json").items():
                before = report["enhanced"][name]
                after = report["combined"][name]
                self.assertEqual(after["records"], len(rows))
                self.assertEqual(after["values"], sum(len(row[1]) for row in rows))
                self.assertEqual(after["preserve_values"], sum(len(row[2]) for row in rows))
                self.assertGreater(after["fully_masked"], before["fully_masked"])
                self.assertLess(after["exposed_units"], before["exposed_units"])
                self.assertLessEqual(set(after["rows_with_misses"]), set(before["rows_with_misses"]))
                self.assertGreaterEqual(after["preserved"], 0.8 * after["preserve_values"])
                self.assertEqual(after["fully_masked"], after["values"])
                self.assertEqual(after["exposed_units"], 0)
                if suite in FRESH:
                    high = report["high_recall"][name]
                    self.assertEqual(high["fully_masked"], after["values"])
                    self.assertEqual(high["exposed_units"], 0)
                    self.assertGreaterEqual(high["preserved"], 0.70 * after["preserve_values"])
                    self.assertLessEqual(high["preserved"], after["preserved"])
        for sample, baseline in [("prose", ROOT / "before-prose.json"),
                                 ("long", HERE / "nemotron/enhanced-long-prose-11500.json")]:
            learned = read(ROOT / f"combined-{sample}.json")
            models.add(learned["entity_model_sha256"])
            earlier = read(baseline)
            for key in ("sample", "offset", "policy"):
                self.assertEqual(learned[key], earlier[key])
            a, b = earlier["overall"], learned["overall"]
            for key in ("values", "records", "total_units", "sensitive_units"):
                self.assertEqual(a[key], b[key])
            self.assertGreater(b["fully_hidden"], a["fully_hidden"])
            self.assertLess(b["records_with_leaks"], a["records_with_leaks"] / 2)
            self.assertLess(b["unlabelled_units_masked"], 0.02 * b["total_units"])
        balanced = read(ROOT / "mixed-balanced.json")
        high = read(ROOT / "mixed-high.json")
        for report in (balanced, high):
            models.add(report["entity_model_sha256"])
            self.assertEqual(report["sample"], "mixed-prose")
            self.assertEqual(report["overall"]["records"], 1250)
            self.assertEqual(report["overall"]["values"], 8791)
            for key in ("fully_hidden", "values", "exposed_units"):
                self.assertEqual(report["overall"][key],
                                 sum(d[key] for d in report["by_label"].values()))
        self.assertEqual(high["entity_mode"], "highRecall")
        for label, data in balanced["by_label"].items():
            current = high["by_label"][label]
            self.assertEqual(current["values"], data["values"])
            self.assertGreaterEqual(current["fully_hidden"], data["fully_hidden"])
            self.assertLessEqual(current["exposed_units"], data["exposed_units"])
        a, b = balanced["overall"], high["overall"]
        self.assertLess(b["records_with_leaks"], a["records_with_leaks"] / 3)
        self.assertLess(b["unlabelled_units_masked"], 0.05 * b["total_units"])
        self.assertEqual(len(models), 1)

    def test_unseen_sample_uses_identical_labels_and_weights(self):
        balanced = read(ROOT / "unseen-balanced.json")
        high = read(ROOT / "unseen-high.json")
        self.assertEqual(balanced["offset"], 24000)
        for key in ("entity_model_sha256", "policy", "offset"):
            self.assertEqual(high[key], balanced[key])
        for key in ("records", "total_units", "sensitive_units", "values"):
            self.assertEqual(high["overall"][key], balanced["overall"][key])
        self.assertEqual(high["by_label"].keys(), balanced["by_label"].keys())
        for label, before in balanced["by_label"].items():
            after = high["by_label"][label]
            self.assertEqual(before["values"], after["values"])
            self.assertGreaterEqual(after["fully_hidden"], before["fully_hidden"])
            self.assertLessEqual(after["exposed_units"], before["exposed_units"])
        a, b = balanced["overall"], high["overall"]
        self.assertLess(b["records_with_leaks"], a["records_with_leaks"] / 2)
        self.assertLess(b["unlabelled_units_masked"], b["total_units"] * 0.06)
