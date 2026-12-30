import json
import tempfile
import unittest
from pathlib import Path

from routing import LABELS, ROUTING, SHA, TRAIN_SHA, examples, inputs, metrics


class RoutingTests(unittest.TestCase):
    def test_scoring(self):
        a, b = "cancel_transfer", "change_pin"
        report = metrics([a, a, b, b], [a, b, b, b])
        self.assertEqual(report["count"], 4)
        self.assertEqual(report["accuracy"], 0.75)
        self.assertEqual(report["confusion"][a][b], 1)
        self.assertAlmostEqual(report["macroF1"], (2 / 3 + 4 / 5) / 2)

    def test_abstention_denominators(self):
        a, b = "cancel_transfer", "change_pin"
        report = metrics([a, b, b, "unknown", "unknown"], [a, a, None, b, None])
        self.assertEqual(report["count"], 3)
        self.assertEqual(report["accuracy"], 1 / 3)
        self.assertEqual(report["coverage"], 2 / 3)
        self.assertEqual(report["accuracyWhenSelected"], 1 / 2)
        self.assertEqual(report["unsupportedAbstentionRate"], 1 / 2)
        self.assertEqual(report["precisionAcrossAllCalls"], 1 / 3)
        empty = metrics([a, "unknown"], [None, None])
        self.assertIsNone(empty["accuracyWhenSelected"])
        self.assertIsNone(empty["precisionAcrossAllCalls"])

    def test_partial_run(self):
        with self.assertRaises(ValueError):
            metrics(["change_pin"], [])

    def test_reject_substituted_data(self):
        with tempfile.TemporaryDirectory() as root:
            data = Path(root) / "test.csv"
            data.write_text("text,category\n")
            with self.assertRaises(ValueError):
                inputs(data)
            with self.assertRaises(ValueError):
                examples(data)

    def test_published_scores(self):
        for path in Path(__file__).parent.glob("*.json"):
            with self.subTest(path=path.name):
                report = json.loads(path.read_text())
                self.assertEqual(report["testSha256"], SHA)
                if report["method"] == "examples":
                    self.assertEqual(report["trainSha256"], TRAIN_SHA)
                    self.assertEqual(report["positiveExamples"], 42)
                    self.assertEqual(report["negativeExamples"], 213)
                expected = set(LABELS)
                if report["method"] in ROUTING:
                    self.assertEqual(report["thresholds"], ROUTING[report["method"]])
                    expected.add("unsupported")
                self.assertEqual(set(report["confusion"]), expected)
                actual, guesses = [], []
                for label, row in report["confusion"].items():
                    self.assertEqual(sum(row.values()), 40 if label in LABELS else 2840)
                    for guess, count in row.items():
                        actual.extend([label] * count)
                        guesses.extend([None if guess == "abstain" else guess] * count)
                for key, value in metrics(actual, guesses).items():
                    self.assertEqual(value, report[key])
