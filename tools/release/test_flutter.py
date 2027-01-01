import importlib.util
import subprocess
import unittest
from pathlib import Path
from unittest.mock import patch

source = Path(__file__).resolve().parents[2] / "sdks/flutter/package.py"
spec = importlib.util.spec_from_file_location("flutter_package", source)
flutter = importlib.util.module_from_spec(spec)
spec.loader.exec_module(flutter)

SYMBOLS = "0010 T _li_execute\n0020 T _li_free\n"


class FlutterArchiveTests(unittest.TestCase):
    def test_links_both_simulator_slices_with_the_flutter_roots(self):
        path = Path("ios-arm64_x86_64-simulator/lib.a")
        with patch("subprocess.check_output", side_effect=["arm64 x86_64", SYMBOLS, SYMBOLS]) as nm, \
                patch("subprocess.run") as link:
            flutter.require_symbols(path)
        self.assertEqual(link.call_count, 2)
        for i, arch in enumerate(["arm64", "x86_64"]):
            cmd = link.call_args_list[i].args[0]
            self.assertEqual(cmd[:7], ["xcrun", "ld", "-r", "-arch", arch,
                                       "-platform_version", "ios-simulator"])
            self.assertEqual(cmd[9:13], ["-u", "_li_execute", "-u", "_li_free"])
            self.assertEqual(cmd[-1], path)
            self.assertTrue(link.call_args_list[i].kwargs["check"])
            self.assertEqual(nm.call_args_list[i+1].args[0], ["xcrun", "nm", "--no-llvm-bc", "-gU", cmd[-2]])

    def test_missing_slice_stops_before_linking(self):
        with patch("subprocess.check_output", return_value="arm64"), patch("subprocess.run") as link:
            with self.assertRaisesRegex(ValueError, "Missing iOS slices"):
                flutter.require_symbols(Path("ios-arm64_x86_64-simulator/lib.a"))
            link.assert_not_called()

    def test_undefined_symbols_and_link_errors_fail_closed(self):
        path = Path("ios-arm64/lib.a")
        with patch("subprocess.check_output", side_effect=["arm64", "0010 T _li_execute\n U _li_free\n"]), \
                patch("subprocess.run") as link:
            with self.assertRaisesRegex(ValueError, "Missing li_free"):
                flutter.require_symbols(path)
            self.assertEqual(link.call_args.args[0][6], "ios")
        with patch("subprocess.check_output", return_value="arm64"), \
                patch("subprocess.run", side_effect=subprocess.CalledProcessError(1, "ld")):
            with self.assertRaises(subprocess.CalledProcessError):
                flutter.require_symbols(path)

    def test_native_symbol_scan_failure_is_not_ignored(self):
        path = Path("ios-arm64/lib.a")
        with patch("subprocess.check_output", side_effect=[
            "arm64", subprocess.CalledProcessError(1, "nm", output=SYMBOLS)
        ]), patch("subprocess.run"):
            with self.assertRaises(subprocess.CalledProcessError):
                flutter.require_symbols(path)

    def test_android_still_checks_the_dynamic_symbol_table(self):
        with patch("subprocess.check_output", return_value=SYMBOLS.replace("_li_", "li_")) as nm:
            flutter.require_symbols(Path("x86/lib.so"), android=True)
        self.assertEqual(nm.call_args.args[0][1:3], ["-D", "--defined-only"])
