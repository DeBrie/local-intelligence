"""Exercise the actual SDK build script's output routing without cross-compilers."""

import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import unittest

BUILD = Path(__file__).resolve().parents[2] / "rust/mobile/build.sh"


class StagingTest(unittest.TestCase):
    def test_isolated_sdk_binding_output(self):
        with TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "debug").mkdir()
            (root / "cargo").write_text("#!/bin/sh\nexit 0\n")
            bindgen = root / "debug/tokenizer-bindgen"
            bindgen.write_text(
                '#!/bin/sh\nwhile [ $# -gt 0 ]; do\n'
                '  if [ "$1" = --out-dir ]; then touch "$2/generated"; exit; fi\n'
                '  shift\ndone\nexit 1\n'
            )
            for tool in (root / "cargo", bindgen):
                tool.chmod(0o755)
            env = dict(os.environ, PATH=f"{root}:{os.environ['PATH']}",
                       LI_BINDINGS_TARGET_DIR=temp, CARGO_TARGET_DIR=temp)
            stage = root / "sdk stage"
            subprocess.run([BUILD, "host", "sdk", stage], env=env, check=True)
            self.assertTrue((stage / "host/generated").is_file())
            for invalid in [("sdk", "relative"), ("sdk", "/"), ("", str(stage))]:
                with self.subTest(args=invalid):
                    result = subprocess.run([BUILD, "host", *invalid], env=env, capture_output=True)
                    self.assertEqual(result.returncode, 2)
