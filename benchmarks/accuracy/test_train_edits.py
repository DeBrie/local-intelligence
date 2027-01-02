"""Model-free checks for the token-level edit classifier."""

import unittest
from pathlib import Path

from consistent_run import VERIFICATION, fixtures


class TrainingSetsTest(unittest.TestCase):
    def test_blind_inputs_are_pinned(self):
        names = {name for domains in VERIFICATION.values() for name in domains}
        self.assertEqual(len(names), 9)
        self.assertEqual(set(fixtures("verification")), names)


try:
    import numpy as np
except ImportError:
    np = None


@unittest.skipIf(np is None, "Edit training requires NumPy")
class TrainingTest(unittest.TestCase):
    def test_training_domains_are_retired(self):
        from train_edits import _DOMAINS

        self.assertEqual(len(set(_DOMAINS)), 27)
        from verification_bounds import DOMAINS

        training = {Path(d).name for d in _DOMAINS}
        self.assertTrue(training.isdisjoint(DOMAINS))
        for series in ("verification", "alternative", "recovery"):
            self.assertTrue(training.isdisjoint(fixtures(series)))

    def test_alignment_is_local_to_each_pair(self):
        from train_edits import _targets

        # Substitute one word, then delete a word in a separate pair.
        labels, _ = _targets(np.array([4, 4, 3, 2]), np.array([1, 2, 3, 4, 1, 8, 3, 4, 3, 1, 5, 3, 5]))
        self.assertEqual(np.flatnonzero(labels[:, 0]).tolist(), [5])
        self.assertEqual(np.flatnonzero(labels[:, 1]).tolist(), [6])
        self.assertEqual(np.flatnonzero(labels[:, 2]).tolist(), [5, 6, 7])
        self.assertEqual(np.flatnonzero(labels[:, 3]).tolist(), [5, 6, 7, 12])

    def test_fitting_and_shape_validation(self):
        from train_edits import fit

        ids = np.array([1, 2, 3, 1, 4, 3])
        data = np.eye(6, dtype=np.float16)
        weights, bias = fit([(np.array([3, 3]), ids, data)])
        self.assertEqual(weights.shape, (6, 4))
        self.assertEqual(bias.shape, (4,))
        self.assertGreater(weights[4, 0], weights[1, 0])
        with self.assertRaises(ValueError):
            fit([(np.array([6]), ids, data)])
