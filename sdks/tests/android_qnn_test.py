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
            "emulator": False,
            "processArch": "aarch64",
            "androidApi": 35,
            "hardware": "qcom",
            "deviceModel": "test-phone",
            "runtimeSha256": {
                "libonnxruntime.so": "a" * 64,
                "libQnnHtp.so": "b" * 64,
                "libQnnHtpV73Stub.so": "c" * 64,
            },
            "probeMs": 4.5,
            "providers": ["qnn", "cpu"],
            "probe": {"provider": "qnn"},
            "benchmark": {
                "recommended": "cpu",
                "results": [
                    {
                        "provider": "cpu",
                        "status": "ok",
                        "loadMs": 12.5,
                        "cosine": 1.0,
                        "medianMs": 2.0,
                        "kernels": {"CPUExecutionProvider": 8},
                    },
                    {
                        "provider": "qnn",
                        "status": "ok",
                        "loadMs": 12.5,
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
            {"emulator": True},
            {"emulator": 0},
            {"processArch": "x86_64"},
            {"deviceModel": "  "},
            {"hardware": "unknown"},
            {"hardware": "ranchu"},
            {"androidApi": 23},
            {"probeMs": float("inf")},
            {"probeMs": 0},
            {"probeMs": True},
            {"failure": "LinkageError"},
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

    def test_rejects_invalid_configuration_even_if_echoed(self):
        for change in [
            {"policy": "auto"},
            {"workload": "chat"},
            {"graphSha256": "z" * 64},
            {"emulator": 0},
            {"extra": True},
        ]:
            config = {**self.config, **change}
            with self.subTest(change=change), self.assertRaises(ValueError):
                android_qnn.verify({**self.data, "config": config}, config)

    def test_rejects_missing_or_malformed_runtime_receipts(self):
        libs = self.data["runtimeSha256"]
        for invalid in [
            None,
            {"libonnxruntime.so": "a" * 64},
            {"libQnnHtp.so": "b" * 64},
            {**libs, "libonnxruntime.so": "broken"},
            {**libs, "libQnnHtpV73Stub.so": None},
            {**libs, "../other.so": "c" * 64},
        ]:
            with (
                self.subTest(libs=invalid),
                self.assertRaisesRegex(ValueError, "libraries"),
            ):
                android_qnn.verify({**self.data, "runtimeSha256": invalid}, self.config)

    def test_rejects_overflow_and_underflow_of_latency_ratio(self):
        cpu, qnn = self.data["benchmark"]["results"]
        for cpu_ms, qnn_ms in [(1e308, 1e-300), (1e-300, 1e308)]:
            cpu["medianMs"], qnn["medianMs"] = cpu_ms, qnn_ms
            with self.assertRaisesRegex(ValueError, "ratio"):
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
            {"loadMs": 0},
            {"loadMs": float("nan")},
            {"medianMs": 10**400},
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
    @patch("android_qnn.subprocess.check_output")
    def test_stages_only_graph_and_saves_failure(self, props, instrument):
        with tempfile.TemporaryDirectory() as d:
            values = {
                "ro.kernel.qemu": b"",
                "ro.boot.qemu": b"0",
                "ro.product.cpu.abi": b"arm64-v8a",
                "ro.hardware": b"qcom",
                "ro.product.model": b"test-phone",
            }
            props.side_effect = lambda cmd, timeout: values[cmd[-1]]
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
            for prop, invalid in [
                ("ro.kernel.qemu", b"1\n"),
                ("ro.boot.qemu", b"true"),
                ("ro.product.cpu.abi", b"x86_64"),
                ("ro.hardware", b"unknown"),
                ("ro.product.model", b"Android Emulator"),
                ("ro.product.model", b""),
            ]:
                with (
                    self.subTest(prop=prop),
                    patch.dict(values, {prop: invalid}),
                    self.assertRaisesRegex(SystemExit, "physical"),
                ):
                    android_qnn.run(["adb"], graph, "vision.classify", out)
            with self.assertRaisesRegex(SystemExit, "physical"):
                android_qnn.run(["adb", "-s", "emulator-5554"], graph, "embed", out)
            with self.assertRaisesRegex(SystemExit, "workload"):
                android_qnn.run(["adb"], graph, "chat", out)
            alias = Path(d) / "alias"
            alias.hardlink_to(graph)
            with self.assertRaisesRegex(SystemExit, "overwrite"):
                android_qnn.run(["adb"], graph, "embed", alias)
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
