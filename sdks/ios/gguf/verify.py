"""Reject mismatched SwiftPM binaries before publishing the local GGUF package."""

from pathlib import Path
import subprocess
import sys

CPU = {"_li_execute", "_llama_model_load_from_file"}
METAL = {"_ggml_backend_metal_init", "_ggml_metallib_mul_mv_start", "_ggml_metallib_mul_mv_end"}


def check_slice(symbols, simulator):
    missing = (CPU if simulator else CPU | METAL) - symbols
    if missing:
        raise ValueError(f"Missing SDK symbols: {sorted(missing)}")
    if simulator and symbols & METAL:
        raise ValueError("Metal must be disabled on the simulator")


def verify(package):
    for folder, architectures in [
        ("ios-arm64", ["arm64"]),
        ("ios-arm64_x86_64-simulator", ["arm64", "x86_64"]),
    ]:
        sdk = package / "dist/local_intelligence_sdkFFI.xcframework" / folder / "liblocal_intelligence_sdk.a"
        ort = package / "dist/onnxruntime.xcframework" / folder / "onnxruntime.framework/onnxruntime"
        for binary in (sdk, ort):
            subprocess.run(["xcrun", "lipo", binary, "-verify_arch", *architectures], check=True)
        for arch in architectures:
            names = subprocess.check_output(["xcrun", "nm", "-arch", arch, "-gUj", sdk], text=True)
            check_slice(set(names.splitlines()), folder.endswith("-simulator"))


if __name__ == "__main__":
    verify(Path(sys.argv[1]))
