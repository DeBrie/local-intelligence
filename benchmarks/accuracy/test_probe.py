"""Model-free tests for the dispute classifier."""

import tempfile
import unittest
from pathlib import Path

try:
    import numpy as np
except ImportError:
    np = None


@unittest.skipIf(np is None, "Dispute training needs NumPy")
class ProbeTests(unittest.TestCase):
    def test_domain_split_and_projection(self):
        from probe import predict
        from train_disputes import fit

        rng = np.random.default_rng(42)
        rows = []
        for i in range(6):
            features = rng.normal(size=(200, 2, 2, 5)).astype("f")
            features[::2, :, :, 3] += 2
            scores = np.zeros(200, np.float32)
            scores[100:] = 4.5
            rows.append((str(i), features, scores))
        model = fit(rows)
        features = rng.normal(size=(100, 2, 2, 5)).astype("f")
        features[::2, :, :, 3] += 2
        scores = predict(features, np.zeros(100), model)
        self.assertGreater((scores[::2] > scores[1::2]).sum(), 45)
        for _, f, _ in rows:
            f[100:] = 0
        changed = fit(rows)
        for a, b in zip(model, changed, strict=True):
            np.testing.assert_array_equal(a, b)
        with self.assertRaises(ValueError):
            fit(rows[:4])

    def test_projection_roundtrip(self):
        from probe import _SHAPE, encode, predict, read

        w = np.zeros(_SHAPE, np.float32)
        w[1, 2, 0] = 2
        with tempfile.TemporaryDirectory() as d:
            file = Path(d) / "probe"
            data = encode((w, np.arange(13)))
            file.write_bytes(data)
            model = read(file)
            batch = np.ones((4, *_SHAPE), np.float16)
            out = predict(batch, [-1.6, -1.5, 0, 4.25], model)
            np.testing.assert_array_equal(out, [2, 3, 6, 14])
            with self.assertRaises(ValueError):
                predict(batch, [-1, 1, 2, np.nan], model)
            batch[0] = 0
            with self.assertRaises(ValueError):
                predict(batch, np.zeros(4), model)
            for raw in (data[:-1], data + b"x", b"\xff" * len(data)):
                file.write_bytes(raw)
                with self.assertRaises(ValueError):
                    read(file)


class BlindSetsTest(unittest.TestCase):
    def test_pinned_alternative(self):
        from consistent_run import ALTERNATIVE, fixtures

        names = {name for domains in ALTERNATIVE.values() for name in domains}
        self.assertEqual(len(names), 9)
        self.assertEqual(set(fixtures("alternative")), names)


try:
    import local_intelligence_sdk
except ImportError:
    local_intelligence_sdk = None


@unittest.skipIf(local_intelligence_sdk is None or np is None, "Install the local Python SDK and NumPy")
class RoutingTest(unittest.TestCase):
    def test_rejection_and_confirmation(self):
        from probe_reader import _resolve, _route

        self.assertEqual(_route(4, 1, -3, 1, 3.2, 0.4)[1], "confirm")
        self.assertEqual(_route(4, 1, -3, 1, 3.2, 1.1)[1], "recover")
        self.assertLess(_route(4, 1, -4.1, 1, 3.2, 1.1)[0], 0)
        self.assertLess(_route(4, 1, -1, 1, 3.2, 0)[0], 0)
        self.assertGreater(_route(4, 1, 2, 1, 3.2, 0)[0], 0)
        self.assertLess(_route(4, 1, 2, 1, 3.2, np.nan)[0], 0)
        self.assertLessEqual(_resolve(-1, "confirm", 3, 3), 0)
        self.assertLessEqual(_resolve(-1, "recover", 0, 3), 0)
        self.assertLessEqual(_resolve(1, "agree", 0, 3), 0)
        self.assertLessEqual(_resolve(1, "veto", np.inf, 3), 0)

    def test_disputed_controls(self):
        import csv
        from collections import Counter

        from probe_reader import _resolve, _route

        hits = Counter()
        controls = Path(__file__).parent / "holdout" / "consistent" / "development.csv"
        with controls.open() as stream:
            for row in csv.DictReader(stream):
                accepted = float(row["support"]) >= 4.5
                if not accepted:
                    keys = ("reader", "support", "premise", "risk", "peak", "probe")
                    margin, route = _route(*(float(row[k]) for k in keys))
                    if route:
                        margin = _resolve(margin, route, float(row["comparison"]), float(row["peak"]))
                    accepted = margin > 0
                if accepted:
                    hits[int(row["question"]) % 2] += 1
        self.assertEqual(hits, {0: 546, 1: 2})
