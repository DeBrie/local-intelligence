"""Offline checks for the PII comparison and the checked-in aggregate counts."""

import json
import unittest
from pathlib import Path
from unittest.mock import patch

import contract_dates
import evaluate
import protection


class ProtectionChecks(unittest.TestCase):
    def test_contract_retention_and_birth_date_coverage_require_whole_values(self):
        def result(start, end):
            def driver(**request):
                self.assertEqual(request["text"], "A 2027. B 1990.")
                return [{"source": "rule", "startIndex": start, "endIndex": end}]

            return contract_dates.measure(driver, "contract")

        with patch.object(contract_dates, "BUSINESS", [("A ", "2027")]), patch.object(
            contract_dates, "PERSONAL", [("B ", "1990")]
        ):
            self.assertEqual(result(10, 14)["both"], 1)
            self.assertEqual(result(10, 13)["birthDateMasked"], 0)
            self.assertEqual(result(5, 14)["businessDateKept"], 0)
            with self.assertRaises(ValueError):
                result(0, 10000000)

    def test_distinct_cohorts_and_mode(self):
        def score(db, call, *, offset):
            return offset, call(op="pii")[0]["source"]

        def driver(**request):
            self.assertEqual(request, {"op": "pii", "piiProtection": "enhanced"})
            return [{"source": "rule"}]

        with patch.object(evaluate, "pii", score):
            self.assertEqual(
                protection.measure(None, driver, "enhanced"),
                {"original": (0, "rule"), "second": (1000, "rule")},
            )
            with self.assertRaisesRegex(ValueError, "provenance"):
                protection.measure(None, lambda **kwargs: [{}], "enhanced")

    def test_published_counts(self):
        folder = Path(__file__).parent
        reports = json.loads((folder / "protection.json").read_text())
        baseline = json.loads((folder / "results.json").read_text())["nemotron_pii"]
        self.assertEqual(reports["standard"]["original"], baseline)
        for label in ("original", "second"):
            reference = reports["standard"][label]
            for mode in ("standard", "enhanced"):
                result = reports[mode][label]
                self.assertEqual(result["documents"], 1000)
                self.assertEqual(result["annotations"], reference["annotations"])
                by_type = result["exact_by_type"]
                counts = [
                    sum(row[k] for row in by_type.values()) for k in ("tp", "fp", "fn")
                ]
                self.assertEqual(result["exact_mapped_micro"], evaluate.rates(*counts))
                for metric in ("all_types_utf16_micro", "exact_mapped_micro"):
                    row = result[metric]
                    old = reference[metric]
                    self.assertEqual(row["tp"] + row["fn"], old["tp"] + old["fn"])
                    self.assertEqual(
                        row, evaluate.rates(row["tp"], row["fp"], row["fn"])
                    )
            # Adding rules cannot remove coverage provided by the original detector.
            self.assertGreaterEqual(
                reports["enhanced"][label]["all_types_utf16_micro"]["tp"],
                reference["all_types_utf16_micro"]["tp"],
            )
