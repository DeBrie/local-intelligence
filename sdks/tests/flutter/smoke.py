"""Install a temporary Flutter smoke-test app on a simulator and run offline inference."""
import argparse
from pathlib import Path
import shutil
import subprocess
import time

ROOT = Path(__file__).resolve().parents[3]
VISION = ROOT / "dist/parity/vision"


def run(*cmd, check=True, stdin=None):
    result = subprocess.run(cmd, check=check, timeout=180, capture_output=True, stdin=stdin)
    return result.stdout.decode().strip()


def wait(read):
    for _ in range(600):
        message = read()
        if message:
            if message.startswith("LI_PASS "):
                print(message)
                return
            raise RuntimeError(message)
        time.sleep(1)
    raise RuntimeError("No Flutter test result after ten minutes")


def ios(device, app, files):
    command = ["xcrun", "simctl"]
    bundle = "dev.localintelligence.checkSdk"
    if run(*command, "get_app_container", device, bundle, "app", check=False):
        raise RuntimeError("Test app already installed")
    expected = run("/usr/libexec/PlistBuddy", "-c", "Print :CFBundleIdentifier", app / "Info.plist")
    if expected != bundle:
        raise ValueError("Unexpected iOS bundle")
    run(*command, "install", device, app)
    try:
        root = Path(run(*command, "get_app_container", device, bundle, "data")) / "tmp"
        folder = root / "li-models"
        folder.mkdir()
        for name, path in files.items():
            shutil.copyfile(path, folder / name)
        run(*command, "launch", device, bundle)
        output = root / "li-result.txt"
        wait(lambda: output.read_text() if output.exists() else "")
    finally:
        run(*command, "uninstall", device, bundle)


def android(serial, apk, files):
    adb = ["adb", "-s", serial]
    bundle = "dev.localintelligence.check_sdk"
    if run(*adb, "shell", "getprop", "ro.kernel.qemu") != "1":
        raise RuntimeError("Use a running test emulator")
    if run(*adb, "shell", "pm", "path", bundle, check=False):
        raise RuntimeError("Test app already installed")
    if run("apkanalyzer", "manifest", "application-id", apk) != bundle:
        raise ValueError("Unexpected Android app ID")
    run(*adb, "install", "-R", apk)
    try:
        user = ["run-as", bundle]
        folder = "code_cache/li-models"
        run(*adb, "shell", *user, "mkdir", "-p", folder)
        for name, path in files.items():
            with path.open("rb") as source:
                run(*adb, "shell", "-T", *user, "dd", f"of={folder}/{name}", "bs=65536", stdin=source)
            size = run(*adb, "shell", *user, "stat", "-c", "%s", f"{folder}/{name}")
            if int(size) != path.stat().st_size:
                raise RuntimeError(f"Could not stage {name}")
        run(*adb, "shell", "am", "start", "-n", bundle + "/.MainActivity")
        wait(lambda: run(*adb, "shell", *user, "cat", "code_cache/li-result.txt", check=False))
    finally:
        run(*adb, "uninstall", bundle)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--android", help="ADB emulator serial")
    mode.add_argument("--ios", help="Booted simulator UDID")
    parser.add_argument("--app", type=Path, required=True, help="Built check_sdk .app or .apk")
    parser.add_argument("--vision", type=Path, help="Optional directory containing SmolVLM Q8 assets")
    args = parser.parse_args()
    files = {name: VISION / name for name in ("dog.jpg", "imagenet.txt", "mobilenet.onnx")}
    if args.vision:
        model = "SmolVLM-256M-Instruct-Q8_0.gguf"
        files["model.gguf"] = args.vision / model
        files["mmproj.gguf"] = args.vision / ("mmproj-" + model)
    for path in files.values():
        if not path.is_file():
            parser.error(f"Missing {path}")
    try:
        (android if args.android else ios)(args.android or args.ios, args.app, files)
    except subprocess.CalledProcessError as exc:
        raise SystemExit(exc.stderr.decode() or exc.stdout.decode() or str(exc)) from exc
