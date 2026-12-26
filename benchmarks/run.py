"""Run the real React Native modules on a booted Android emulator."""
import argparse
import json
import os
import shutil
import subprocess
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Event, Thread

ROOT = Path(__file__).resolve().parents[1]
ANDROID = ROOT / "apps/playground/android"
ADB = shutil.which("adb") or str(Path(os.environ.get("ANDROID_HOME", "")) / "platform-tools/adb")
MODELS = {"pii": "bert-small-pii", "sentiment": "distilbert-sst2", "semantic": "minilm-l6-v2"}
PORT = 19872
PACKAGE = "com.playground.benchmark"


def adb(*args):
    return subprocess.check_output([ADB, *args], text=True, timeout=120).strip()


def fixtures(suite):
    assets = {}
    for key, model in MODELS.items():
        if suite not in ("all", key):
            continue
        files = ["android.tflite"] if key == "semantic" else ["model.onnx", "model.onnx.data"]
        for filename in ["metadata.json", "vocab.txt", *files]:
            route = f"/{model}/latest/{filename}"
            target = ROOT / ("dist/benchmarks" + route)
            target.parent.mkdir(parents=True, exist_ok=True)
            subprocess.run(["curl", "-fsSL", "--retry", "2", "--max-time", "300",
                            "https://cdn.localintelligence.dev/models" + route,
                            "-o", str(target)], check=True)
            assets[route] = target
    return assets


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("suite", choices=["all", *MODELS])
    suite = parser.parse_args().suite
    if adb("shell", "getprop", "ro.kernel.qemu") != "1":
        raise SystemExit("Select a running Android emulator via ANDROID_SERIAL.")
    abi = adb("shell", "getprop", "ro.product.cpu.abi")
    subprocess.run(["./gradlew", ":app:assembleDebug", "-PnativeBenchmark",
                    f"-PreactNativeArchitectures={abi}", "--max-workers=4"], cwd=ANDROID, check=True)
    assets = fixtures(suite)
    adb("install", "-r", str(ANDROID / "app/build/outputs/apk/debug/app-debug.apk"))
    results = []
    finished = Event()

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            if self.path == "/config":
                self.send_response(200)
                self.end_headers()
                self.wfile.write(json.dumps({"suite": suite}).encode())
            elif self.path in assets:
                path = assets[self.path]
                self.send_response(200)
                self.send_header("Content-Length", str(path.stat().st_size))
                self.end_headers()
                with path.open("rb") as source:
                    shutil.copyfileobj(source, self.wfile)
            else:
                self.send_error(404)

        def do_POST(self):
            if self.path != "/result":
                return self.send_error(404)
            result = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            results.append(result)
            print(json.dumps(result), flush=True)
            self.send_response(200)
            self.end_headers()
            if "error" in result or result.get("done"):
                finished.set()

    with ThreadingHTTPServer(("127.0.0.1", PORT), Handler) as server:
        Thread(target=server.serve_forever, daemon=True).start()
        port = f"tcp:{PORT}"
        adb("reverse", "--no-rebind", port, port)
        try:
            adb("shell", "am", "start", "-S", "-n", PACKAGE + "/com.playground.MainActivity")
            if not finished.wait(600):
                raise SystemExit("Timed out. Check adb logcat for native errors.")
        finally:
            server.shutdown()
            output = ROOT / "benchmarks/results" / (suite + ".json")
            output.parent.mkdir(exist_ok=True)
            output.write_text(json.dumps(results, indent=2) + "\n")
            adb("reverse", "--remove", port)
            adb("shell", "am", "force-stop", PACKAGE)
    expected = len(MODELS) if suite == "all" else 1
    if not results[-1].get("done") or sum(r.get("passed") is True for r in results) != expected:
        raise SystemExit("Native check or accuracy threshold failed.")


if __name__ == "__main__":
    main()
