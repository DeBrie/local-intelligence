"""Offline regression checks for the speech installer and CDN manifests."""
import contextlib
import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import fetch


class SpeechPackages(unittest.TestCase):
    def test_default_does_not_fetch_noncommercial_weights(self):
        with patch.object(fetch, "install") as install, patch.object(fetch, "install_model") as model:
            fetch.main([])
        speech, transcription = install.call_args_list
        self.assertEqual(speech.args[0], fetch.ROOT / "kokoro-82m-v1-int8")
        self.assertTrue(all(url.startswith(fetch.CDN + "/kokoro-82m-v1-int8/latest/")
                            for _, url, _ in speech.args[1]))
        model.assert_called_once_with("wav2vec2-base-960h-int8", fetch.ROOT / "asr")
        self.assertEqual([name for name, _, _ in transcription.args[1]], ["jfk.wav"])

    def test_evaluation_opt_in_warns_before_download(self):
        with contextlib.redirect_stdout(io.StringIO()) as output:
            def check_notice(root, files):
                self.assertIn("non-commercial evaluation only", output.getvalue())
                self.assertIn("CC BY-NC 4.0", output.getvalue())
                self.assertEqual(files, fetch.MMS_FILES)

            with patch.object(fetch, "install", side_effect=check_notice) as install:
                fetch.main(["--speech", "mms-evaluation", "--speech-only"])
                install.assert_called_once()

    def test_each_voice_package_includes_license_and_attribution(self):
        for profile in ("int8", "uint8"):
            model = json.loads((fetch.KOKORO / f"{profile}.json").read_text())
            self.assertEqual(model["license"], "Apache-2.0")
            self.assertEqual(model["id"], "kokoro-82m-v1-" + profile)
            files = model["files"]
            self.assertEqual(files["model.onnx"]["sha256"], model["sha256"])
            self.assertIn(model["default_voice"], model["voices"])
            for name in ("NOTICE.txt", "LICENSE.txt"):
                self.assertEqual(files[name]["sha256"], fetch.sha256(fetch.KOKORO / name))
            for voice in model["voices"]:
                self.assertEqual(files[voice + ".bin"]["size_bytes"], 510 * 256 * 4)

    def test_failed_checksum_never_installs_or_replaces_a_file(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            files = [("model.onnx", "unused", "0" * 64)]
            with patch.object(fetch.subprocess, "run", side_effect=lambda cmd, **kw: Path(cmd[-1]).write_bytes(b"bad")):
                with self.assertRaises(RuntimeError):
                    fetch.install(folder, files)
            self.assertFalse((folder / "model.onnx").exists())
            (folder / "model.onnx").write_bytes(b"existing")
            with self.assertRaises(ValueError):
                fetch.install(folder, files)
            self.assertEqual((folder / "model.onnx").read_bytes(), b"existing")


if __name__ == "__main__":
    unittest.main()
