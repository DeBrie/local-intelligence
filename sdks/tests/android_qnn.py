"""Fail-closed Qualcomm HTP graph verification for an explicitly selected Android device."""

import hashlib
import json
import math
import re
import subprocess

from android_fixture import instrument, valid_device_name


def _digest(value):
    return isinstance(value, str) and re.fullmatch(r"[a-f0-9]{64}", value) is not None


def _number(value):
    try:
        return type(value) in (int, float) and math.isfinite(value)
    except OverflowError:
        return False


def verify(data, config):
    if (
        not isinstance(data, dict)
        or not isinstance(config, dict)
        or set(config) != {"policy", "workload", "graphSha256", "emulator"}
        or config["policy"] != "qnn"
        or config["workload"] not in ("vision.classify", "embed")
        or not _digest(config["graphSha256"])
        or data.get("config") != config
    ):
        raise ValueError("Unexpected QNN benchmark configuration")
    if data.get("graphSha256") != config["graphSha256"]:
        raise ValueError("Device graph SHA-256 differs from the local file")
    if (
        config["emulator"] is not False
        or data["config"]["emulator"] is not False
        or data.get("emulator") is not False
        or data.get("abi") != "arm64-v8a"
        or data.get("processArch") not in ("aarch64", "arm64", "arm64-v8a")
        or data.get("is64Bit") is not True
        or not valid_device_name(data.get("hardware"))
        or not valid_device_name(data.get("deviceModel"))
        or type(data.get("androidApi")) is not int
        or data["androidApi"] < 24
    ):
        raise ValueError("A physical ARM64 Android device is required")
    libraries = data.get("runtimeSha256")
    if (
        not isinstance(libraries, dict)
        or not {"libonnxruntime.so", "libQnnHtp.so"} <= libraries.keys()
        or not all(
            isinstance(name, str)
            and re.fullmatch(r"[A-Za-z0-9_.+-]+[.]so", name)
            and _digest(digest)
            for name, digest in libraries.items()
        )
    ):
        raise ValueError("Expected SHA-256 receipts for the installed ARM64 libraries")
    providers = data.get("providers")
    if (
        not isinstance(providers, list)
        or "qnn" not in providers
        or "cpu" not in providers
    ):
        raise ValueError("The installed runtime did not advertise QNN")
    if data.get("probe") != {"provider": "qnn"}:
        raise ValueError("Explicit QNN graph probe failed")
    if not _number(data.get("probeMs")) or data["probeMs"] <= 0:
        raise ValueError("Invalid probe timing")
    benchmark = data.get("benchmark")
    if (
        data.get("stage") != "complete"
        or "failure" in data
        or not isinstance(benchmark, dict)
    ):
        raise ValueError("The graph benchmark failed")
    rows = benchmark.get("results")
    if not isinstance(rows, list) or not all(isinstance(r, dict) for r in rows):
        raise ValueError("Expected provider measurements")

    def measurement(provider):
        matches = [r for r in rows if r.get("provider") == provider]
        if len(matches) != 1 or matches[0].get("status") != "ok":
            raise ValueError(f"Missing or failed {provider} measurement")
        row = matches[0]
        kernels = row.get("kernels")
        expected = provider.upper() + "ExecutionProvider"
        if (
            not isinstance(kernels, dict)
            or set(kernels) != {expected}
            or type(kernels[expected]) is not int
            or kernels[expected] <= 0
        ):
            raise ValueError(f"Expected exclusive nonzero {expected} kernel placement")
        for key in ("medianMs", "loadMs"):
            if not _number(row.get(key)) or row[key] <= 0:
                raise ValueError(f"Invalid {provider} {key} timing")
        if not _number(row.get("cosine")) or not 0.999 <= row["cosine"] <= 1:
            raise ValueError(f"Insufficient {provider} cosine agreement with CPU")
        return float(row["medianMs"])

    cpu = measurement("cpu")
    qnn = measurement("qnn")
    ratio = cpu / qnn
    if not math.isfinite(ratio) or ratio <= 0:
        raise ValueError("Invalid CPU to QNN latency ratio")
    return {"verified": True, "cpuOverQnnMedian": ratio}


def run(adb, graph, workload, output):
    if workload not in ("vision.classify", "embed"):
        raise SystemExit("Expected a QNN classification or embedding workload")
    if not graph.is_file() or graph.is_symlink() or graph.stat().st_size == 0:
        raise SystemExit("Expected a local standalone ONNX graph, not a symbolic link")
    if output and output.exists() and output.samefile(graph):
        raise SystemExit("The report must not overwrite the graph")
    with graph.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()

    def prop(name):
        return (
            subprocess.check_output([*adb, "shell", "getprop", name], timeout=30)
            .decode()
            .strip()
        )

    if (
        adb[-1].startswith("emulator-")
        or any(
            prop(key).lower() not in ("", "0", "false")
            for key in ("ro.kernel.qemu", "ro.boot.qemu")
        )
        or prop("ro.product.cpu.abi") != "arm64-v8a"
        or not valid_device_name(prop("ro.hardware"))
        or not valid_device_name(prop("ro.product.model"))
    ):
        raise SystemExit("QNN verification requires a physical ARM64 device")
    config = {
        "policy": "qnn",
        "workload": workload,
        "graphSha256": digest,
        "emulator": False,
    }
    report = json.loads(
        instrument(adb, {"graph.onnx": graph}, "QnnTest", config=config)
    )
    try:
        result = verify(report, config)
    except ValueError as exc:
        result = {"verified": False, "reason": str(exc)}
    encoded = json.dumps(
        {"verification": result, "deviceReport": report}, indent=2, allow_nan=False
    )
    if output:
        output.write_text(encoded + "\n")
    print(encoded)
    if not result["verified"]:
        raise SystemExit(result["reason"])
