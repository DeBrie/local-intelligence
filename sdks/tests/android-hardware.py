"""Run device benchmarks and offline integration tests with an installed debug test APK."""

import argparse
import hashlib
import json
import shutil
import subprocess
from pathlib import Path

from android_fixture import instrument
from android_qnn import run as run_qnn
from measurement import annotate

ROOT = Path(__file__).resolve().parents[2]


def emulator_flag(adb):
    if adb[-1].startswith("emulator-"):
        return True
    for prop in ("ro.kernel.qemu", "ro.boot.qemu"):
        value = (
            subprocess.check_output([*adb, "shell", "getprop", prop], timeout=30)
            .strip()
            .lower()
        )
        if value not in (b"", b"0", b"false"):
            return True
    return False


def verify_sustained(data, config, require_physical):
    if data.get("config") != config:
        raise SystemExit("Unexpected measurement configuration")
    if type(data.get("emulator")) is not bool or (
        config["emulator"] and not data["emulator"]
    ):
        raise SystemExit("Conflicting Android emulator flags")
    if require_physical and (
        data["emulator"]
        or data.get("environment") != "Android-device"
        or data.get("abi") != "arm64-v8a"
        or data.get("is64Bit") is not True
        or any(
            data.get(field) in ("", "unknown", None)
            for field in ("hardware", "deviceModel")
        )
    ):
        raise SystemExit("Expected a physical ARM64 device and a current test APK")
    if config["workload"] == "gguf":
        if data.get("modelSha256") != config["weightSha256"]:
            raise SystemExit("Check model SHA-256 and rebuild the test APK from source")
        if data.get("stopReason") == "complete":
            placement = data.get("placement", {})
            provider = placement.get("provider")
            policy = config["policy"]
            if (
                provider not in ("cpu", "vulkan")
                or (policy != "auto" and provider != policy)
                or type(placement.get("offloadedLayers")) is not int
                or (provider == "cpu" and placement["offloadedLayers"] != 0)
                or (provider == "vulkan" and placement["offloadedLayers"] <= 0)
            ):
                raise SystemExit("Unexpected GGUF provider placement")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--serial",
        required=True,
        help="Explicit ADB serial of a test phone or emulator",
    )
    parser.add_argument(
        "--gguf", type=Path, help="Optional trusted instruction model for GGUF builds"
    )
    parser.add_argument(
        "--reranker", type=Path, help="Optional cross-encoder directory"
    )
    parser.add_argument(
        "--workload",
        choices=["integration", "gguf", "embed", "vision.classify"],
        default="integration",
    )
    parser.add_argument(
        "--policy", choices=["auto", "cpu", "nnapi", "vulkan", "qnn"], default="auto"
    )
    parser.add_argument(
        "--seconds", type=int, default=60, help="Timed load duration, 5–900 seconds"
    )
    parser.add_argument(
        "--baseline-seconds",
        type=int,
        default=30,
        help="Idle interval before model warmup, 0–300",
    )
    parser.add_argument(
        "--require-physical",
        action="store_true",
        help="Reject virtual or unidentified devices in sustained ARM64 runs",
    )
    parser.add_argument(
        "--output", type=Path, help="Save complete report including raw samples"
    )
    parser.add_argument(
        "--qnn-graph",
        type=Path,
        help="Trusted fixed-shape, standalone ONNX graph for --policy qnn",
    )
    args = parser.parse_args()
    adb = [shutil.which("adb") or "adb", "-s", args.serial]
    if args.require_physical and (
        args.workload not in ("gguf", "embed") or args.policy == "qnn"
    ):
        parser.error("--require-physical is only for sustained GGUF or embedding tests")
    if args.policy == "qnn":
        if not args.qnn_graph or args.workload not in ("embed", "vision.classify"):
            parser.error(
                "QNN requires --qnn-graph and --workload embed or vision.classify"
            )
        if (
            args.gguf
            or args.reranker
            or args.seconds != 60
            or args.baseline_seconds != 30
        ):
            parser.error(
                "QNN checks only the supplied graph and uses fixed timing samples"
            )
        return run_qnn(adb, args.qnn_graph, args.workload, args.output)
    if args.qnn_graph or args.workload == "vision.classify":
        parser.error(
            "--qnn-graph and the vision.classify diagnostic require --policy qnn"
        )
    sustained = args.workload != "integration"
    if args.workload == "gguf" and not args.gguf:
        parser.error("--workload gguf requires --gguf")
    if args.policy == "vulkan" and args.workload != "gguf":
        parser.error("Use --workload gguf for Vulkan")
    if args.policy == "nnapi" and args.workload != "embed":
        parser.error("Use --workload embed for NNAPI")
    if not 5 <= args.seconds <= 900 or not 0 <= args.baseline_seconds <= 300:
        parser.error("Invalid duration")
    if not sustained and args.policy != "auto":
        parser.error("--policy requires --workload gguf or embed")
    files = {}
    dist = ROOT / "dist"
    for name in ("mobilenet.onnx", "imagenet.txt", "dog.jpg", "sample.png"):
        files[name] = dist / "parity/vision" / name
    for name in ("det.onnx", "rec.onnx"):
        files["pp-ocrv4/" + name] = dist / "parity/vision" / name
    for name in ("vocab.txt", "model_quantized.onnx"):
        files["minilm/" + name] = dist / "parity/language/minilm" / name
        if args.reranker:
            files["reranker/" + name] = args.reranker / name
    for line in (ROOT / "sdks/models/bert.sha256").read_text().splitlines():
        name = line.split()[1]
        if name.startswith("bert-small-pii/latest/"):
            files[name] = dist / "benchmarks" / name
    if args.gguf:
        files["model.gguf"] = args.gguf
    if sustained:
        files = {
            name: path
            for name, path in files.items()
            if (
                name.startswith("minilm/")
                if args.workload == "embed"
                else name == "model.gguf"
            )
        }
    if args.output and any(
        args.output.resolve() == source.resolve()
        or (args.output.exists() and source.exists() and args.output.samefile(source))
        for source in files.values()
    ):
        parser.error("The report must not overwrite an input file")
    if sustained:
        emulator = emulator_flag(adb)
        if args.require_physical and emulator:
            parser.error("A physical Android device is required")
        digest = hashlib.sha256()
        graph = files[
            "model.gguf" if args.workload == "gguf" else "minilm/model_quantized.onnx"
        ]
        if not graph.is_file() or graph.is_symlink():
            parser.error("Expected a regular model file")
        with graph.open("rb") as f:
            for chunk in iter(lambda: f.read(1048576), b""):
                digest.update(chunk)
        config = {
            "workload": args.workload,
            "policy": args.policy,
            "durationSeconds": args.seconds,
            "baselineSeconds": args.baseline_seconds,
            "emulator": emulator,
            "weightSha256": digest.hexdigest(),
        }
    report = instrument(
        adb,
        files,
        "SustainedTest" if sustained else "AcceleratorTest",
        config=config if sustained else None,
        timeout=600 + args.seconds + args.baseline_seconds,
    )
    data = json.loads(report)
    if sustained:
        verify_sustained(data, config, args.require_physical)
        annotate(data)
    encoded = json.dumps(data, indent=2, allow_nan=False)
    if args.output:
        args.output.write_text(encoded + "\n")
    print(encoded)
    if sustained and (data["stopReason"] != "complete" or not data["load"]["requests"]):
        raise SystemExit("Incomplete sustained run")


if __name__ == "__main__":
    main()
