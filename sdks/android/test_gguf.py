"""Exercise the Android packaging checks without a compiler or model."""

import io
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
from zipfile import ZipFile

import gguf


def library(abi):
    bits, machine = gguf.ABIS[abi]
    data = b"\x7fELF" + bytes([bits, 1]) + bytes(10) + bytes([3, 0, machine, 0])
    if bits == 2:
        data += b"GGUF has no readable chat template\x00libvulkan.so"
    return data


HEADERS = b" LOAD 0x0 0x0 0x0 0x1000 0x1000 R E 0x4000\n (NEEDED) Shared library: [libc.so]"


class PackageTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.aar = Path(temp.name) / "test.aar"
        jar = io.BytesIO()
        with ZipFile(jar, "w") as classes:
            classes.writestr("com/localintelligence/LocalIntelligence.class", b"fixture")
        with ZipFile(self.aar, "w") as aar:
            aar.writestr("classes.jar", jar.getvalue())
            for name in (
                "R.txt",
                "AndroidManifest.xml",
                "proguard.txt",
                "META-INF/com/android/build/gradle/aar-metadata.properties",
            ):
                aar.writestr(name, b"")
            for name, path in gguf.NOTICES.items():
                aar.write(path, "assets/" + name)
            for abi in gguf.ABIS:
                aar.writestr(f"jni/{abi}/liblocal_intelligence_sdk.so", library(abi))

    def test_inventory(self):
        with patch("gguf.subprocess.check_output", return_value=HEADERS) as readelf:
            gguf.verify_aar(self.aar, "llvm-readelf")
            self.assertEqual(readelf.call_count, 4)
        with ZipFile(self.aar, "a") as aar:
            aar.writestr("assets/smoke.gguf", b"test")
        with self.assertRaisesRegex(ValueError, "AAR file"):
            gguf.verify_aar(self.aar, "llvm-readelf")

    def test_rejects_mislabelled_slices(self):
        for abi, data in [
            ("x86_64", library("arm64-v8a")),
            ("arm64-v8a", library("arm64-v8a")[:-12]),
            ("x86", library("x86") + b"libvulkan.so"),
        ]:
            with self.subTest(abi=abi), self.assertRaises(ValueError):
                gguf.verify_native(abi, data, "llvm-readelf")

    def test_rejects_unaligned_and_unconditional_vulkan(self):
        for headers in [
            HEADERS.replace(b"0x4000", b"0x1000"),
            HEADERS + b"\n (NEEDED) Shared library: [libvulkan.so]",
        ]:
            with (
                patch("gguf.subprocess.check_output", return_value=headers),
                self.assertRaises(ValueError),
            ):
                gguf.verify_native("arm64-v8a", library("arm64-v8a"), "llvm-readelf")
