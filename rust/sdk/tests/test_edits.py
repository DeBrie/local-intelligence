"""Model-free tests for the experimental local edit detector."""

import csv
import math
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock

import numpy as np
from local_intelligence_sdk._contextual import _CUTOFF
from local_intelligence_sdk._edits import EditIndex, _decision, _load, _signals, pack


class EditTest(unittest.TestCase):
    def test_historical_score_replay(self):
        # Use the saved per-candidate margins to check the decision rule alone.
        # Fresh rounds always run the full reader.
        root = Path(__file__).resolve().parents[3] / "benchmarks/accuracy/holdout"
        idx = EditIndex.__new__(EditIndex)
        idx.verifier = Mock()
        idx.comparison = Mock()
        totals = {}
        with (root / "consistent/development.csv").open(newline="") as stream:
            for row in csv.DictReader(stream):
                support = float(row["support"])
                idx._forward = Mock(
                    return_value=[(support, float(row["risk"] or 0), float(row["peak"] or 0))]
                )
                idx.verifier.score.return_value = [float(row["premise"] or 0)]
                idx.comparison.score.return_value = [float(row["comparison"] or 0)]
                (value,) = idx._scores([("Question?", "Evidence.")], [float(row["reader"])])
                result = totals.setdefault(row["domain"], [0, 0])
                # All six historical sets alternate supported and unsupported.
                if value > _CUTOFF:
                    result[int(row["question"]) % 2] += 1
        self.assertEqual(
            totals,
            {
                "business": [94, 0],
                "finance": [88, 1],
                "makers": [94, 0],
                "operations": [92, 0],
                "public": [88, 0],
                "rental": [88, 1],
            },
        )
        self.assertEqual(idx.comparison.score.call_count, 61)

    def test_classifier_layout(self):
        weights = np.arange(4096 * 4).reshape(4096, 4)
        bias = np.array([3, -1, 0, 2])
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "edits-v1.f64"
            content = pack(weights, bias)
            path.write_bytes(content)
            w, b = _load(path)
            np.testing.assert_array_equal(weights, w)
            np.testing.assert_array_equal(bias, b)
            for invalid in [content[:-1], content + b"x", content[:-8] + np.array([np.nan], "<f8").tobytes()]:
                path.write_bytes(invalid)
                with self.assertRaises(ValueError):
                    _load(path)

    def test_recent_edits_align_with_preceding_tokens(self):
        # Four orthogonal states with RMS one. The second and third classifiers
        # fire after the first token. All three signals should align with it.
        states = np.eye(4, dtype=np.float16) * 2
        w = np.diag([3.0, 6.0, 9.0, 4.0]) / 2
        risk, peak = _signals(states, (w, np.zeros(4)))
        self.assertAlmostEqual(risk, 10)
        self.assertAlmostEqual(peak, 2.25)
        self.assertEqual(_signals(states[:1], (w, np.zeros(4))), (math.inf, math.inf))

    def test_veto_and_rescue_boundaries(self):
        self.assertGreater(_decision(0, 3, -1.5, 3.7, 4), 0)
        self.assertLess(_decision(0, 3, -1.5, 3.71, 4), 0)
        self.assertGreater(_decision(0, 3, -1, 4, 4), 0)
        self.assertGreater(_decision(0, 0.1, -1, 0, 2.85), 0)
        self.assertEqual(_decision(0, 0.1, -1, 0, 2.86), 0)
        self.assertLess(_decision(0, 0, -1, 0, 0), 0)
        self.assertLess(_decision(0, -2, 20, 0, 0), 0)
        for pos in range(5):
            for bad in [math.nan, math.inf, -math.inf]:
                args = [0, 3, 0, 0, 0]
                args[pos] = bad
                self.assertEqual(_decision(*args), -math.inf)

    def test_retry_replaces_batched_decision_for_one_pair(self):
        idx = EditIndex.__new__(EditIndex)
        pairs = [("Q?", "S."), ("Longer?", "S."), ("M?", "N.")]
        idx.verifier = Mock()
        idx.verifier.score.side_effect = [[-1.0], [-1.0]]
        idx.comparison = Mock()
        idx.comparison.score.return_value = [-1.0]
        idx._forward = Mock(side_effect=[[(6, 0, 0), (0.1, 0, 2.8), (-4, 0, 0)], [(0.1, 0, 3.2)]])
        votes = idx._scores(pairs, [0, 0, 0])
        self.assertEqual([s > _CUTOFF for s in votes], [False, True, False])
        self.assertEqual(idx._forward.call_count, 2)
        self.assertEqual(idx._forward.call_args.args[0], [pairs[0]])

    def test_review_checks_a_challenged_approval_and_a_close_decline(self):
        idx = EditIndex.__new__(EditIndex)
        idx.verifier = Mock()
        idx.comparison = Mock()
        idx._forward = Mock(return_value=[(3, 1, 2), (0.5, 2, 4), (3, 1, 2), (3, 5, 2)])
        idx.verifier.score.return_value = [-1.5, -1.5, -1.5, -2]
        idx.comparison.score.return_value = [1.0, 1.0, math.nan]
        pairs = [(str(i), "S.") for i in range(4)]
        votes = idx._scores(pairs, [0] * 4)
        self.assertEqual([v > _CUTOFF for v in votes], [False, True, False, False])
        idx.comparison.score.assert_called_once_with(pairs[:3])
        self.assertLess(_decision(0, 0.1, -6, 0, 0), 0)

    def test_nonfinite_token_outputs_cannot_pass_even_on_strong_votes(self):
        idx = EditIndex.__new__(EditIndex)
        idx._forward = Mock(return_value=[(5, math.nan, 0), (6, 0, math.inf)])
        idx.verifier = Mock()
        self.assertEqual(idx._scores([("Q", "S")] * 2, [0, 0]), [-math.inf] * 2)
        idx.verifier.score.assert_not_called()


if __name__ == "__main__":
    unittest.main()
