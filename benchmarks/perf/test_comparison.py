"""Checks for the two- and three-build performance comparisons."""
import io
import json
import runpy
import sys
import tempfile
import unittest
from collections import Counter
from contextlib import redirect_stdout
from pathlib import Path

HERE = Path(__file__).resolve().parent
runner = runpy.run_path(str(HERE / "run.py"))
report = runpy.run_path(str(HERE / "summarize.py"))["report"]
sys.path.insert(0, str(HERE))
threading_experiment = runpy.run_path(str(HERE / "android_threading.py"))
sys.path.pop(0)


class ComparisonTest(unittest.TestCase):
    def test_only_the_onnx_control_receives_two_threads(self):
        for schedule, fixed in (("PAIR", None), ("TRIPLE", "previous"), ("ANDROID_THREADS", "rust")):
            order = runner[schedule].split(",")
            for variant in set(order):
                for model in ("pii", "sentiment", "semantic"):
                    count = runner["thread_override"](model, variant, order)
                    self.assertEqual(count, 2 if variant == fixed and model != "semantic" else None)

    def test_equal_launch_counts_and_mean_positions(self):
        for schedule, variants in (("PAIR", ["native", "rust"]),
                                   ("TRIPLE", ["native", "previous", "rust"])):
            order = runner[schedule].split(",")
            self.assertEqual(Counter(order), {v: 4 for v in variants})
            for variant in variants:
                positions = [i for i, v in enumerate(order, 1) if v == variant]
                self.assertEqual(sum(positions) / len(positions), (len(order) + 1) / 2)

    def comparison(self, schedule, mismatch=False):
        durations = {"native": 10, "previous": 20, "rust": 9}
        runs = [
            dict(variant=v, latencyMs=[durations[v]] * 5, firstMs=30, idleKiB=1024,
                 warmKiB=2048, sampledPeakKiB=3072,
                 outputs=["negative" if mismatch and v == "previous" else "positive"] * 5)
            for v in runner[schedule].split(",")
        ]
        output = io.StringIO()
        with tempfile.TemporaryDirectory() as tmp, redirect_stdout(output):
            directory = Path(tmp)
            (directory / "ios-sentiment.json").write_text(json.dumps({"runs": runs}))
            status = report(directory)
        return status, output.getvalue()

    def test_separate_baselines(self):
        for schedule in ("PAIR", "TRIPLE"):
            status, summary = self.comparison(schedule)
            self.assertEqual(status, 0)
            self.assertIn("10.00 → 9.00 | -10.0%", summary)
            self.assertEqual("20.00 → 9.00 | -55.0%" in summary, schedule == "TRIPLE")

    def test_previous_output_mismatch_fails_comparison(self):
        status, summary = self.comparison("TRIPLE", mismatch=True)
        self.assertEqual(status, 1)
        self.assertIn("outputs differ", summary)


class AndroidThreadingTest(unittest.TestCase):
    def setUp(self):
        order = runner["ANDROID_THREADS"].split(",")
        durations = {"native": 10, "rust": 12, "auto": 9}
        self.data = dict(
            order=order, samples=5, packageSha256={v: str(t) for v, t in durations.items()},
            runs=[dict(variant=v, latencyMs=[durations[v]] * 5, processCpuMs=90,
                       outputs=["positive"] * 5) for v in order],
        )

    def test_six_balanced_blocks(self):
        runs = threading_experiment["validate"](self.data)
        for position in range(3):
            counts = Counter(run["variant"] for run in runs[position::3])
            self.assertEqual(counts, {"native": 2, "rust": 2, "auto": 2})

    def test_reject_duplicated_block(self):
        self.data["order"][3:6] = self.data["order"][:3]
        self.data["runs"][3:6] = self.data["runs"][:3]
        with self.assertRaisesRegex(ValueError, "six"):
            threading_experiment["validate"](self.data)

    def test_reject_duplicated_rust_package(self):
        self.data["packageSha256"]["auto"] = self.data["packageSha256"]["rust"]
        with self.assertRaisesRegex(ValueError, "APKs"):
            threading_experiment["validate"](self.data)

    def test_reject_automatic_output_mismatch(self):
        self.data["runs"][2]["outputs"][0] = "negative"
        with self.assertRaisesRegex(ValueError, "outputs"):
            threading_experiment["validate"](self.data)


if __name__ == "__main__":
    unittest.main()
