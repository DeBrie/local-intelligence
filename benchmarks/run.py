"""Run the real React Native modules on an Android emulator or iOS simulator."""
import argparse
import json
import os
import shutil
import subprocess
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import Event, Thread

ROOT = Path(__file__).resolve().parents[1]
ANDROID = ROOT / "apps/playground/android"
ADB = shutil.which("adb") or str(Path(os.environ.get("ANDROID_HOME", "")) / "platform-tools/adb")
MODELS = {"pii": "bert-small-pii", "sentiment": "distilbert-sst2", "semantic": "minilm-l6-v2"}
PORT = 19872
PACKAGE = "com.playground.benchmark"


def adb(*args):
    return subprocess.check_output([ADB, *args], text=True, timeout=120).strip()


def fixtures(suite, ios=False, cached=False):
    assets = {}
    for key, model in MODELS.items():
        if key == "semantic" and (ios or suite == "rust"):
            continue
        if suite not in ("all", "rust", key):
            continue
        files = ["android.tflite"] if key == "semantic" else ["model.onnx", "model.onnx.data"]
        for filename in ["metadata.json", "vocab.txt", *files]:
            route = f"/{model}/latest/{filename}"
            target = ROOT / ("dist/benchmarks" + route)
            target.parent.mkdir(parents=True, exist_ok=True)
            if cached:
                if not target.is_file() or not target.stat().st_size:
                    raise SystemExit(f"Missing cached fixture {target}")
            else:
                subprocess.run(["curl", "-fsSL", "--retry", "2", "--max-time", "300",
                                "https://cdn.localintelligence.dev/models" + route,
                                "-o", str(target)], check=True)
            assets[route] = target
    return assets


IOS_PACKAGE = "org.localintelligence.benchmark"


def simctl(command, target, check=True):
    device = os.environ.get("SIMULATOR_UDID", "booted")
    flags = ["--terminate-running-process"] if command == "launch" else []
    subprocess.run(["xcrun", "simctl", command, *flags, device, target], check=check, timeout=120)


def install_ios(source):
    # Sign a copy under a dedicated ID so the benchmark cannot clear Playground's cache.
    with TemporaryDirectory() as stage:
        app = Path(stage) / "Playground.app"
        shutil.copytree(source, app, symlinks=True)
        subprocess.run([str(ROOT / "node_modules/.bin/react-native"), "bundle",
                        "--platform", "ios", "--entry-file", "../../benchmarks/native.js",
                        "--dev", "false", "--minify", "false", "--max-workers", "2",
                        "--config", "metro.config.js", "--bundle-output", str(app / "main.jsbundle")],
                       cwd=ROOT / "apps/playground", check=True)
        subprocess.run(["/usr/libexec/PlistBuddy", "-c", f"Set :CFBundleIdentifier {IOS_PACKAGE}",
                        str(app / "Info.plist")], check=True)
        subprocess.run(["codesign", "--force", "--sign", "-", str(app)], check=True)
        simctl("install", str(app))


def install_android(skip_install=False):
    if adb("shell", "getprop", "ro.kernel.qemu") != "1":
        raise SystemExit("Select a running Android emulator via ANDROID_SERIAL.")
    if skip_install:
        return
    abi = adb("shell", "getprop", "ro.product.cpu.abi")
    subprocess.run(["./gradlew", ":app:assembleDebug", "-PnativeBenchmark",
                    f"-PreactNativeArchitectures={abi}", "--max-workers=4"], cwd=ANDROID, check=True)
    adb("install", "-r", str(ANDROID / "app/build/outputs/apk/debug/app-debug.apk"))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("suite", choices=["all", "rust", "retrieval", "parity", *MODELS])
    parser.add_argument("--ios-app", type=Path, help="Built Playground.app for a booted iOS simulator")
    parser.add_argument("--bert-root", help="Also test installed PII and sentiment packages in this app-readable SDK folder")
    parser.add_argument("--report", type=Path, help="Override the default benchmark result file")
    parser.add_argument("--cached", action="store_true", help="Use existing model fixtures without downloading")
    parser.add_argument("--speech-model", choices=["kokoro-82m-v1-int8", "kokoro-82m-v1-uint8"],
                        help="Use the production CDN speech installer in the parity app")
    parser.add_argument("--cdn-models", action="store_true", help="Cold-install all portable CDN defaults")
    parser.add_argument("--requests", type=Path, help="Parity requests as UTF-8 JSONL with device paths")
    parser.add_argument("--responses", type=Path, help="Destination for ordered parity results as UTF-8 JSONL")
    parser.add_argument("--skip-install", action="store_true", help="Use a preinstalled test app with staged fixtures")
    args = parser.parse_args()
    suite = args.suite
    config = {"suite": suite}
    if args.bert_root:
        if suite not in ("all", "rust"):
            parser.error("--bert-root requires all or rust")
        config["bertRoot"] = args.bert_root
    if suite == "parity":
        if not args.requests or not args.responses:
            parser.error("parity requires --requests and --responses")
        if args.requests.resolve() == args.responses.resolve():
            parser.error("choose separate request and response files")
        requests = []
        with args.requests.open(encoding="utf-8") as source:
            for number, line in enumerate(source, 1):
                try:
                    request = json.loads(line)
                except ValueError as exc:
                    parser.error(f"Invalid JSON at line {number}: {exc}")
                if not isinstance(request, dict) or not isinstance(request.get("op"), str):
                    parser.error(f"Missing operation at line {number}")
                requests.append(request)
        if not requests:
            parser.error("No parity requests")
        config["requests"] = requests
        if args.cdn_models:
            if args.speech_model:
                parser.error("--cdn-models already includes the default speech model")
            config["cdnModels"] = json.loads((ROOT / "rust/sdk/src/defaults.json").read_text())
        if args.speech_model:
            if not any(request["op"] == "speech" for request in requests):
                parser.error("--speech-model requires a speech request")
            config["speechModel"] = args.speech_model
    elif args.requests or args.responses or (args.skip_install and not args.bert_root) or args.speech_model or args.cdn_models:
        parser.error("Use --skip-install with parity or --bert-root. Request and response files require parity.")
    if args.ios_app:
        if not args.skip_install:
            install_ios(args.ios_app.resolve())
    else:
        install_android(args.skip_install)
    assets = fixtures(suite, bool(args.ios_app), args.cached)
    results = []
    finished = Event()

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            if self.path == "/config":
                self.send_response(200)
                self.end_headers()
                self.wfile.write(json.dumps(config).encode())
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
            if suite != "parity" or "error" in result or "installedModel" in result:
                print(json.dumps(result), flush=True)
            self.send_response(200)
            self.end_headers()
            if "error" in result or result.get("done"):
                finished.set()

    with ThreadingHTTPServer(("127.0.0.1", PORT), Handler) as server:
        Thread(target=server.serve_forever, daemon=True).start()
        port = f"tcp:{PORT}"
        if not args.ios_app:
            adb("reverse", "--no-rebind", port, port)
        try:
            if args.ios_app:
                simctl("launch", IOS_PACKAGE)
            else:
                adb("shell", "am", "start", "-S", "-n", PACKAGE + "/com.playground.MainActivity")
            if not finished.wait(1800 if args.cdn_models else 600):
                raise SystemExit("Timed out. Check simulator or emulator logs for native errors.")
        finally:
            server.shutdown()
            if suite != "parity":
                prefix = "ios-" if args.ios_app else ""
                output = args.report or ROOT / "benchmarks/results" / (prefix + suite + ".json")
                output.parent.mkdir(exist_ok=True)
                output.write_text(json.dumps(results, indent=2) + "\n")
            if args.ios_app:
                simctl("terminate", IOS_PACKAGE, check=False)
            else:
                adb("reverse", "--remove", port)
                adb("shell", "am", "force-stop", PACKAGE)
    if suite == "parity":
        if args.cdn_models and results[-1].get("installed") != config["cdnModels"]:
            raise SystemExit("Native benchmark did not confirm every requested CDN model")
        if args.speech_model and results[-1].get("speechModel") != args.speech_model:
            raise SystemExit("Native benchmark did not confirm the requested speech download")
        responses = results[-1].get("responses")
        if not results[-1].get("done") or not isinstance(responses, list) or len(responses) != len(requests):
            raise SystemExit("Incomplete React Native parity results")
        args.responses.parent.mkdir(parents=True, exist_ok=True)
        args.responses.write_text("".join(json.dumps(r, ensure_ascii=False) + "\n" for r in responses),
                                  encoding="utf-8")
        return
    expected = 3 if suite in ("all", "rust") else 1
    if not results[-1].get("done") or sum(r.get("passed") is True for r in results) != expected:
        raise SystemExit("Native check or accuracy threshold failed.")


if __name__ == "__main__":
    main()
