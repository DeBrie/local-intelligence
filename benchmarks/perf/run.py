"""Compare local release builds with the same model assets, one process at a time."""
import argparse
import hashlib
import importlib
import json
import math
import shutil
import statistics
import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from queue import Empty, Queue
from threading import Event, Thread

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from run import fixtures  # benchmarks/run.py, shared model downloads

RESULTS = HERE.parent / "results/perf"
PORT = 19873
PAIR = "native,rust,rust,native,rust,native,native,rust"
# Each build runs four times and has the same average position in the sequence.
TRIPLE = "native,previous,rust,rust,previous,native,previous,rust,native,native,rust,previous"
# All six orders, paired with their reverses to balance time and launch position.
ANDROID_THREADS = ("native,rust,auto,auto,rust,native,"
                   "rust,auto,native,native,auto,rust,"
                   "auto,native,rust,rust,native,auto")


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        if self.path == "/config":
            data = json.dumps(self.server.config).encode()
            self.send_response(200)
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)
        elif self.path in self.server.assets:
            path = self.server.assets[self.path]
            self.send_response(200)
            self.send_header("Content-Length", str(path.stat().st_size))
            self.end_headers()
            with path.open("rb") as source:
                shutil.copyfileobj(source, self.wfile)
        else:
            self.send_error(404)

    def do_POST(self):
        if self.path != "/stage":
            return self.send_error(404)
        length = int(self.headers.get("Content-Length", 0))
        if not 0 < length < 1000000:
            return self.send_error(400)
        message = json.loads(self.rfile.read(length))
        # Wait at stage boundaries while the host samples idle or warm memory.
        resume = Event()
        self.server.messages.put((message, resume))
        if not resume.wait(30):
            return self.send_error(504)
        self.send_response(200)
        self.send_header("Content-Length", "0")
        self.end_headers()


def thread_override(model, variant, order):
    if model == "semantic":
        return None
    if variant == "previous" or (variant == "rust" and "auto" in order):
        return 2
    return None


def measure(server, device, variant, seed):
    server.config["seed"] = seed
    server.config["intraOpNumThreads"] = thread_override(server.config["model"], variant, server.order)
    server.messages = Queue()
    pid = device.launch(variant)
    start_ticks = None

    def rss():
        value = device.memory_kib(pid)
        if value <= 0:
            raise RuntimeError(f"No RSS reading for {pid}")
        return value

    def stage(expected, during=None):
        nonlocal start_ticks
        deadline = time.monotonic() + 180
        while time.monotonic() < deadline:
            try:
                message, resume = server.messages.get(timeout=0.05)
            except Empty:
                if during is not None:
                    during.append(rss())
                continue
            try:
                if message.get("stage") != expected:
                    raise RuntimeError(f"Expected {expected}, received {message}")
                del message["stage"]
                if expected in ("idle", "warm"):
                    time.sleep(0.35)
                    readings = []
                    for _ in range(5):
                        readings.append(rss())
                        time.sleep(0.05)
                    if expected == "warm" and hasattr(server, "ticks_per_second"):
                        start_ticks = device.cpu_ticks(pid)
                    return readings
                if expected == "done" and start_ticks is not None:
                    ticks = device.cpu_ticks(pid) - start_ticks
                    message["processCpuMs"] = 1000 * ticks / server.ticks_per_second
                return message
            finally:
                resume.set()
        raise TimeoutError(f"{variant} timed out waiting for {expected}")

    try:
        if seed:
            stage("seeded")
            return
        idle = stage("idle")
        loading = []
        warm = stage("warm", loading)
        # Leave timed inference undisturbed by ps or adb polling.
        result = stage("done")
        if result.get("intraOpNumThreads") != server.config["intraOpNumThreads"]:
            raise ValueError(f"{variant} loaded the wrong thread setting. Rebuild the benchmark apps.")
        times = result["latencyMs"]
        if (len(times) != server.config["samples"] or len(result["outputs"]) != 5
                or any(not math.isfinite(t) or t <= 0 for t in times + [result["firstMs"]])):
            raise ValueError(f"Invalid timing or output data {result}")
        return dict(variant=variant, idleKiB=statistics.median(idle),
                    warmKiB=statistics.median(warm), sampledPeakKiB=max(loading + warm),
                    loadSampleCount=len(loading), **result)
    finally:
        device.stop(variant)


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("platform", choices=["ios", "android"])
    parser.add_argument("--model", choices=["pii", "sentiment", "semantic"], required=True)
    parser.add_argument("--samples", type=int, default=20)
    sequence = parser.add_mutually_exclusive_group()
    sequence.add_argument("--order", default=PAIR)
    sequence.add_argument("--with-previous", dest="order", action="store_const", const=TRIPLE,
                          help="Include the two-thread Rust control on iOS")
    sequence.add_argument("--with-auto", dest="order", action="store_const", const=ANDROID_THREADS,
                          help="Compare native, two-thread and automatic Rust on Android")
    parser.add_argument("--download", action="store_true", help="Refresh local fixture files from CDN")
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    order = args.order.split(",")
    allowed = {"native", "rust", "previous" if args.platform == "ios" else "auto"}
    if not set(order) <= allowed:
        parser.error(f"Supported variants for {args.platform} are {', '.join(sorted(allowed))}")
    if args.samples < 5 or args.samples % 5:
        parser.error("Use a positive multiple of five samples")
    if args.platform == "ios" and args.model == "semantic":
        parser.error("iOS uses system embeddings in both versions")
    device = importlib.import_module(args.platform)
    directory = RESULTS / "android-threading" if "auto" in order else RESULTS
    destination = args.output or directory / f"{args.platform}-{args.model}.json"
    destination.parent.mkdir(exist_ok=True, parents=True)
    with ThreadingHTTPServer(("127.0.0.1", PORT), Handler) as server:
        server.assets = fixtures(args.model, cached=not args.download)
        server.config = {"model": args.model, "samples": args.samples}
        server.order = order
        data = dict(platform=args.platform, **server.config, order=order, runs=[],
                    harnessSha256=sha256(HERE.parent / "performance.js"),
                    fixtures={route: sha256(path) for route, path in server.assets.items()})
        if "auto" in order:
            server.ticks_per_second = int(device.adb("shell", "getconf", "CLK_TCK"))
            data["ticksPerSecond"] = server.ticks_per_second
        builds = HERE.parents[1] / "dist/benchmarks/perf" / args.platform
        extension = ".apk" if args.platform == "android" else ".zip"
        data["packageSha256"] = {
            variant: sha256(builds / (variant + extension)) for variant in sorted(set(order))
        }
        Thread(target=server.serve_forever, daemon=True).start()
        try:
            for variant in dict.fromkeys(order):
                print(f"Installing and seeding {variant} {args.model}", flush=True)
                device.install(variant)
                measure(server, device, variant, True)
            for variant in order:
                time.sleep(1)
                result = measure(server, device, variant, False)
                data["runs"].append(result)
                print(f"{args.model} {variant}: {statistics.median(result['latencyMs']):.2f} ms, "
                      f"{result['warmKiB'] / 1024:.1f} MiB warm", flush=True)
            destination.write_text(json.dumps(data, indent=2) + "\n")
        finally:
            server.shutdown()
            if hasattr(device, "cleanup"):
                device.cleanup()


if __name__ == "__main__":
    main()
