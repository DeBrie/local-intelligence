"""Lifecycle and RSS for the arm64 Android emulator benchmark."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import time
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[2]
APKS = ROOT / "dist/benchmarks/perf/android"
ADB = shutil.which("adb") or str(Path(os.environ.get("ANDROID_HOME", "")) / "platform-tools/adb")
PACKAGES = {"native": "com.playground.perfa", "rust": "com.playground.perfb",
            "auto": "com.playground.perfc"}
PORT = "tcp:19873"
_reverse = False


def adb(*args):
    return subprocess.check_output([ADB, *args], text=True, timeout=120).strip()


def install(variant):
    global _reverse
    if adb("shell", "getprop", "ro.kernel.qemu") != "1":
        raise RuntimeError("Select an Android emulator with ANDROID_SERIAL.")
    if adb("shell", "getprop", "ro.product.cpu.abi") != "arm64-v8a":
        raise RuntimeError("These benchmark APKs require an arm64-v8a emulator.")
    apk = APKS / (variant + ".apk")
    response = adb("install", "-r", str(apk))
    if "Success" not in response:
        raise RuntimeError(response)
    if not _reverse:
        adb("reverse", "--no-rebind", PORT, PORT)
        _reverse = True


def launch(variant):
    package = PACKAGES[variant]
    result = adb("shell", "am", "start", "-S", "-n", package + "/com.playground.MainActivity")
    for _ in range(100):
        pid = adb("shell", f"pidof {package} || true")
        if pid:
            return int(pid)
        time.sleep(0.1)
    raise RuntimeError(f"No PID for {package}: {result}")


def stop(variant):
    adb("shell", "am", "force-stop", PACKAGES[variant])


def memory_kib(pid):
    # VmRSS already uses KiB regardless of the emulator's kernel page size.
    line = adb("shell", "grep", "^VmRSS:", f"/proc/{int(pid)}/status")
    return int(line.split()[1])


def cpu_ticks(pid):
    # /proc/<pid>/stat aggregates all threads. The name may contain spaces and ')'.
    fields = adb("shell", "cat", f"/proc/{int(pid)}/stat").rsplit(")", 1)[1].split()
    return int(fields[11]) + int(fields[12])


def cleanup():
    global _reverse
    if _reverse:
        adb("reverse", "--remove", PORT)
        _reverse = False


def apk_size(variant):
    apk = APKS / (variant + ".apk")
    with ZipFile(apk) as archive:
        files = archive.infolist()
        libs = [f for f in files if f.filename.startswith("lib/") and f.filename.endswith(".so")]
        architectures = {f.filename.split("/")[1] for f in libs}
        if architectures != {"arm64-v8a"}:
            raise RuntimeError(f"Unexpected APK architectures: {architectures}")
        sizes = {Path(f.filename).name: f.file_size for f in libs}
        if ("liblocal_intelligence_mobile.so" in sizes) != (variant in ("rust", "auto")):
            raise RuntimeError(f"Unexpected Rust library presence in {variant}")
        if ("libop-sqlite.so" in sizes) != (variant == "native"):
            raise RuntimeError(f"Unexpected op-sqlite library presence in {variant}")
        return {
            "compressed": apk.stat().st_size,
            "uncompressed": sum(f.file_size for f in files),
            "nativeLibrariesBytes": sizes,
            "hermesBundleBytes": archive.getinfo("assets/index.android.bundle").file_size,
            "dexBytes": sum(f.file_size for f in files if f.filename.endswith(".dex")),
            "description": (
                "arm64-v8a release APK, Hermes, R8 off, debug signing. Compressed is the "
                "APK file length including signing and alignment. Uncompressed is the "
                "sum of ZIP member sizes. Neither includes downloaded models."
            ),
        }


def check_threading_apks():
    with ZipFile(APKS / "rust.apk") as fixed, ZipFile(APKS / "auto.apk") as auto:
        for member in ("assets/index.android.bundle", "lib/arm64-v8a/libonnxruntime.so",
                       "lib/arm64-v8a/liblocal_intelligence_mobile.so"):
            if fixed.read(member) != auto.read(member):
                raise ValueError(f"Rust APKs differ in {member}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--with-auto", action="store_true")
    args = parser.parse_args()
    directory = ROOT / "benchmarks/results/perf"
    if args.with_auto:
        check_threading_apks()
        directory /= "android-threading"
    output = directory / "android-size.json"
    output.parent.mkdir(parents=True, exist_ok=True)
    data = {variant: apk_size(variant) for variant in PACKAGES if args.with_auto or variant != "auto"}
    output.write_text(json.dumps(data, indent=2) + "\n")
    print(output.read_text())
