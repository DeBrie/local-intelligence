import unittest
from pathlib import Path
from unittest.mock import patch

from verify import CPU, METAL, check_slice, verify


class SwiftPackageTests(unittest.TestCase):
    @patch("verify.subprocess.check_output")
    @patch("verify.subprocess.run")
    def test_lipo_checks_one_architecture_per_binary(self, run, symbols):
        symbols.side_effect = ["\n".join(CPU | METAL), "\n".join(CPU), "\n".join(CPU)]
        verify(Path("package"))
        for invocation in symbols.call_args_list:
            self.assertIn("--no-llvm-bc", invocation.args[0])
        arches = []
        for invocation in run.call_args_list:
            tool, command, path, flag, arch = invocation.args[0]
            self.assertEqual((tool, command, flag), ("xcrun", "lipo", "-verify_arch"))
            self.assertTrue(invocation.kwargs["check"])
            arches.append((path.name, arch))
        self.assertCountEqual(arches, [
            (binary, arch)
            for binary in ["liblocal_intelligence_sdk.a", "onnxruntime"]
            for arch in ["arm64", "arm64", "x86_64"]
        ])

    def test_device_requires_gguf_and_embedded_metal(self):
        check_slice(CPU | METAL, simulator=False)
        for symbol in CPU | METAL:
            with self.subTest(symbol=symbol), self.assertRaises(ValueError):
                check_slice((CPU | METAL) - {symbol}, simulator=False)

    def test_simulator_requires_cpu_gguf(self):
        check_slice(CPU, simulator=True)
        for symbols in [CPU | METAL, {"_li_execute"}]:
            with self.assertRaises(ValueError):
                check_slice(symbols, simulator=True)
