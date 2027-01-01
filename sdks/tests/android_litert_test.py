import hashlib
import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import android_litert as runner


class LiteRtValidation(unittest.TestCase):
    def setUp(self):
        self.model = b"fixture"
        self.digest = hashlib.sha256(self.model).hexdigest()
        self.report = dict(
            config=runner.configuration(self.digest), modelSha256=self.digest,
            abi="arm64-v8a", is64Bit=True, hardware="test", deviceModel="test",
            emulator=False, androidApi=34, backend="cpu", runtime="litertlm-android:0.21.0",
            stage="complete", cancelled=True, initial={"elapsedMs": 1, "text": "Paris."},
            reloaded={"elapsedMs": 1.2, "text": "Paris"},
        )

    def test_device_contract(self):
        runner.verify(self.report, self.digest)
        for key, value in (
            ("modelSha256", "0" * 64), ("config", {}), ("abi", "x86_64"),
            ("is64Bit", 1), ("hardware", ""), ("deviceModel", "unknown"),
            ("androidApi", 22), ("emulator", True), ("cancelled", False),
            ("stage", "load"), ("runtime", "other"), ("backend", "gpu"),
            ("failure", "failed"), ("reloaded", None),
        ):
            with self.subTest(key=key), self.assertRaises(ValueError):
                runner.verify({**self.report, key: value}, self.digest)

    def test_answer_and_timing(self):
        for step in ("initial", "reloaded"):
            for value in (0, -1, True, None, float("inf"), float("nan"), 1):
                row = {"elapsedMs": value, "text": "not Paris" if value == 1 else "Paris"}
                with self.subTest(step=step, row=row), self.assertRaises(ValueError):
                    runner.verify({**self.report, step: row}, self.digest)

    @patch("sys.stdout", new_callable=io.StringIO)
    @patch("android_litert.instrument")
    @patch("android_litert.subprocess.check_output")
    def test_run(self, shell, instrument, stdout):
        adb = ["adb", "-s", "test"]
        with tempfile.TemporaryDirectory() as tmp:
            model, output = Path(tmp) / "model.litertlm", Path(tmp) / "result"
            model.write_bytes(self.model)
            with self.assertRaises(SystemExit):
                runner.run(adb, model, "0" * 64, output)
            shell.assert_not_called()
            shell.return_value = b"1"
            with self.assertRaises(SystemExit):
                runner.run(adb, model, self.digest, output)
            instrument.assert_not_called()
            shell.return_value = b"0"
            instrument.return_value = json.dumps(self.report)
            runner.run(adb, model, self.digest, output)
            instrument.assert_called_once_with(
                adb, {"model.litertlm": model}, "chat.LiteRtTest", config=self.report["config"]
            )
            self.assertTrue(json.loads(output.read_text())["verified"])
            with self.assertRaises(SystemExit):
                runner.run(adb, model, self.digest, output)
            instrument.return_value = json.dumps({**self.report, "emulator": True})
            failure = Path(tmp) / "failure"
            with self.assertRaises(SystemExit):
                runner.run(adb, model, self.digest, failure)
            self.assertFalse(json.loads(failure.read_text())["verified"])


if __name__ == "__main__":
    unittest.main()
