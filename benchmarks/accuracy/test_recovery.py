"""Model-free coverage and safety checks for the reader fallback."""

import csv
import json
import math
import unittest
from collections import Counter
from unittest.mock import Mock, patch

from consistent_run import BASE, RECOVERY, archived_gains, fixtures
from verification_bounds import DOMAINS

try:
    import local_intelligence_sdk
    import numpy as np
except ImportError:
    local_intelligence_sdk = np = None


class BlindSetsTest(unittest.TestCase):
    def test_pinned_recovery(self):
        names = {name for domains in RECOVERY.values() for name in domains}
        self.assertEqual(len(names), 9)
        self.assertEqual(set(fixtures("recovery")), names)

    def test_paired_contributions(self):
        lines = (BASE / "recovery-run.txt").read_text().splitlines()
        gains = {}
        for tag, names in RECOVERY.items():
            results = json.loads((BASE / f"{tag}.json").read_text())
            gains[tag] = [0, 0, 0, 0]
            for name in names:
                (position,) = [i for i, line in enumerate(lines) if line.startswith(f"{tag} {name} exact ")]
                row = json.loads(lines[position - 1].removeprefix("Recovered "))
                self.assertEqual(archived_gains(name, results[name]), row)
                for i, key in enumerate(("exact", "incorrect", "unsupported")):
                    self.assertTrue(set(row[key]).issubset(results[name][key]))
                    self.assertEqual(len(row[key]), len(set(row[key])))
                    gains[tag][i] += len(row[key])
                self.assertEqual(row["indirect"], sum(j % 4 == 2 for j in row["exact"]))
                gains[tag][3] += row["indirect"]
        self.assertEqual(gains, {"m": [1, 0, 0, 0], "n": [2, 0, 0, 0], "o": [1, 0, 1, 0]})


@unittest.skipIf(local_intelligence_sdk is None or np is None, "Install the local Python SDK and NumPy")
class RecoveryTest(unittest.TestCase):
    def test_confidence_limits(self):
        from recovery_reader import confident

        self.assertFalse(confident(2.49, 100, -100))
        self.assertTrue(confident(2.5, 0.5, -1))
        self.assertTrue(confident(4.5, -1, 2))
        for bad in (math.inf, -math.inf, math.nan):
            self.assertFalse(confident(bad, 0, 0))
            self.assertFalse(confident(4.5, bad, 0))
            self.assertFalse(confident(4.5, 0, bad))

    def test_declined_verified_candidate_never_reenters(self):
        from probe_reader import DisputeIndex
        from recovery_reader import RecoveryIndex

        index = object.__new__(RecoveryIndex)
        src = ("note", 1, "The studio is open.")
        index._retrieve = Mock(return_value=[(src, 5), (("other", 1, "Other."), 4)])
        index.reader = Mock()
        index.reader.score.return_value = [-15, -math.inf]
        index._forward = Mock(return_value=[(4.25, -1, 2, 0.25)])
        with (
            patch.object(DisputeIndex, "_rerank", return_value=[(0, -10, src)]),
            patch.object(DisputeIndex, "_scores", return_value=[-math.inf]) as primary,
        ):
            results = index.answer(["verified", "low", "oversize", "masked ***"])
        self.assertEqual([r["status"] for r in results], ["no_match", "ok", "no_match", "no_match"])
        self.assertEqual(index.recovered, {1})
        self.assertEqual(results[1]["sources"][0]["id"], "note")
        primary.assert_called_once_with([("verified", src[2])], [-10])
        self.assertEqual(index._forward.call_args.args[0], [("low", src[2])])
        self.assertEqual(index._retrieve.call_count, 2)

    def test_batch_indexing_records_only_recovered_answers(self):
        from local_intelligence_sdk.extractive import _answer
        from recovery_reader import _run

        answers = [_answer(("doc", 1, str(i)), 25) for i in range(66)]
        with patch("recovery_reader.RecoveryIndex") as cls:
            index = cls.return_value

            def answer(questions):
                index.recovered = {len(questions) - 1}
                return [answers[i] for i in questions]

            index.answer.side_effect = answer
            primary, added = _run("unused", [], list(range(66)))
        self.assertEqual(primary, answers)
        self.assertEqual([i for i, a in enumerate(added) if a["sources"]], [63, 65])

    def test_archived_candidates(self):
        from local_intelligence_sdk.documents import ReviewedDocument
        from local_intelligence_sdk.extractive import _sentences
        from recovery_reader import confident

        with (BASE / "low-confidence.csv").open() as stream:
            records = list(csv.DictReader(stream))
        self.assertEqual(len({(r["domain"], r["question"]) for r in records}), 253)
        totals = Counter()
        admitted = Counter()
        for domain in DOMAINS:
            parent = "verification" if domain in ("business", "operations") else "extractive"
            cases = json.loads((BASE.parent / parent / domain / "documents.json").read_text())["natural"]
            documents = {k: ReviewedDocument(tuple(v)) for k, v in cases["documents"].items()}
            sources = list(_sentences(documents))
            for row in records:
                if row["domain"] != domain:
                    continue
                self.assertLess(float(row["max_reader"]), -10)
                question = cases["questions"][int(row["question"])]
                totals[question[0]] += 1
                if confident(*(float(row[k]) for k in ("support", "probe", "risk"))):
                    admitted[domain] += 1
                    self.assertEqual(question[0], "positive")
                    self.assertEqual(sources[int(row["top"])], tuple(question[2:]))
        self.assertEqual(totals, {"positive": 11, "unsupported": 242})
        self.assertEqual(admitted, {"finance": 1, "public": 2, "rental": 1})
