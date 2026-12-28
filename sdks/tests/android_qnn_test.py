"""Host checks for the Android QNN report contract. No ADB or QNN needed."""

import contextlib
import hashlib
import io
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import android_qnn


class QnnTest(unittest.TestCase):
    def setUp(self):
        self.config = {
            "workload": "vision.classify",
            "policy": "qnn",
            "graphSha256": hashlib.sha256(b"fixture").hexdigest(),
            "emulator": False,
        }
        self.data = {
            "config": self.config,
            "graphSha256": self.config["graphSha256"],
            "stage": "complete",
            "abi": "arm64-v8a",
            "is64Bit": True,
            "providers": ["qnn", "cpu"],
            "probe": {"provider": "qnn"},
            "benchmark": {
                "recommended": "cpu",
                "results": [
                    {
                        "provider": "cpu",
                        "status": "ok",
                        "cosine": 1.0,
                        "medianMs": 2.0,
                        "kernels": {"CPUExecutionProvider": 8},
                    },
                    {
                        "provider": "qnn",
                        "status": "ok",
                        "cosine": 0.999,
                        "medianMs": 4.0,
                        "kernels": {"QNNExecutionProvider": 1},
                    },
                ],
            },
        }

    def test_placement_does_not_imply_speedup(self):
        self.assertEqual(
            android_qnn.verify(self.data, self.config),
            {"verified": True, "cpuOverQnnMedian": 0.5},
        )

    def test_rejects_unverified_graph_and_runtime(self):
        for change in [
            {"config": {}},
            {"graphSha256": "bad"},
            {"abi": "x86_64"},
            {"is64Bit": False},
            {"providers": ["cpu"]},
            {"probe": {"provider": "cpu"}},
            {"stage": "probe"},
            {"benchmark": {}},
            {"benchmark": {"results": []}},
        ]:
            with self.subTest(change=change), self.assertRaises(ValueError):
                android_qnn.verify({**self.data, **change}, self.config)
        self.config["emulator"] = True
        with self.assertRaisesRegex(ValueError, "physical"):
            android_qnn.verify(self.data, self.config)

    def test_rejects_empty_or_mixed_placement_and_bad_numerics(self):
        rows = self.data["benchmark"]["results"]
        baseline = rows[1]
        for change in [
            {"status": "failed"},
            {"kernels": {}},
            {"kernels": {"QNNExecutionProvider": 0}},
            {"kernels": {"QNNExecutionProvider": 1, "CPUExecutionProvider": 1}},
            {"kernels": {"NNAPIExecutionProvider": 7}},
            {"kernels": {"QNNExecutionProvider": True}},
            {"cosine": 0.9989},
            {"cosine": float("nan")},
            {"medianMs": 0},
            {"medianMs": True},
            {"medianMs": float("inf")},
        ]:
            rows[1] = {**baseline, **change}
            with self.subTest(change=change), self.assertRaises(ValueError):
                android_qnn.verify(self.data, self.config)
        rows[1] = baseline
        rows[0]["kernels"] = {}
        with self.assertRaisesRegex(ValueError, "CPUExecutionProvider"):
            android_qnn.verify(self.data, self.config)

    @patch("android_qnn.instrument")
    @patch("android_qnn.subprocess.check_output", return_value=b"")
    def test_stages_only_graph_and_saves_failure(self, props, instrument):
        with tempfile.TemporaryDirectory() as d:
            graph = Path(d) / "fixed.onnx"
            graph.write_bytes(b"fixture")
            out = Path(d) / "report.json"
            self.data["providers"] = ["cpu"]
            instrument.return_value = json.dumps(self.data)
            with (
                self.assertRaisesRegex(SystemExit, "advertise"),
                contextlib.redirect_stdout(io.StringIO()),
            ):
                android_qnn.run(["adb"], graph, "vision.classify", out)
            instrument.assert_called_once_with(
                ["adb"], {"graph.onnx": graph}, "QnnTest", config=self.config
            )
            self.assertFalse(json.loads(out.read_text())["verification"]["verified"])
            props.return_value = b"1\n"
            with self.assertRaisesRegex(SystemExit, "physical"):
                android_qnn.run(["adb"], graph, "vision.classify", out)
            self.assertEqual(instrument.call_count, 1)

    def test_operator_must_request_qnn_and_supply_compatible_workload(self):
        for args in (
            ["--policy", "qnn", "--workload", "embed"],
            ["--qnn-graph", "fixed.onnx"],
            ["--policy", "qnn", "--qnn-graph", "fixed.onnx", "--workload", "gguf"],
        ):
            run = subprocess.run(
                [
                    sys.executable,
                    str(Path(__file__).with_name("android-hardware.py")),
                    "--serial",
                    "fixture",
                    *args,
                ],
                check=False,
                capture_output=True,
                text=True,
            )
            self.assertEqual(run.returncode, 2)
            self.assertIn("qnn", run.stderr)


if __name__ == "__main__":
    unittest.main()
