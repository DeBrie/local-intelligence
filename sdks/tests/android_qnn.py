"""Fail-closed Qualcomm HTP graph verification for an explicitly selected Android device."""

import hashlib
import json
import math
import subprocess

from android_fixture import instrument


def verify(data, config):
    if not isinstance(data, dict) or data.get("config") != config:
        raise ValueError("Unexpected QNN benchmark configuration")
    if data.get("graphSha256") != config["graphSha256"]:
        raise ValueError("Device graph SHA-256 differs from the local file")
    if (
        config.get("emulator") is not False
        or data.get("abi") != "arm64-v8a"
        or data.get("is64Bit") is not True
    ):
        raise ValueError("A physical ARM64 Android device is required")
    providers = data.get("providers")
    if not isinstance(providers, list) or "qnn" not in providers:
        raise ValueError("The installed runtime did not advertise QNN")
    if data.get("probe") != {"provider": "qnn"}:
        raise ValueError("Explicit QNN graph probe failed")
    benchmark = data.get("benchmark")
    if (
        data.get("stage") != "complete"
        or data.get("failure")
        or not isinstance(benchmark, dict)
    ):
        raise ValueError("The graph benchmark failed")
    rows = benchmark.get("results")
    if not isinstance(rows, list) or not all(isinstance(r, dict) for r in rows):
        raise ValueError("Expected provider measurements")

    def number(value):
        return type(value) in (int, float) and math.isfinite(value)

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
        if not number(row.get("medianMs")) or row["medianMs"] <= 0:
            raise ValueError(f"Invalid {provider} timing")
        if not number(row.get("cosine")) or not 0.999 <= row["cosine"] <= 1:
            raise ValueError(f"Insufficient {provider} cosine agreement with CPU")
        return row["medianMs"]

    cpu = measurement("cpu")
    qnn = measurement("qnn")
    return {"verified": True, "cpuOverQnnMedian": cpu / qnn}


def run(adb, graph, workload, output):
    if not graph.is_file() or graph.is_symlink():
        raise SystemExit("Expected a local standalone ONNX graph, not a symbolic link")
    if output and output.resolve() == graph.resolve():
        raise SystemExit("The report must not overwrite the graph")
    with graph.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    emulator = any(
        subprocess.check_output([*adb, "shell", "getprop", prop], timeout=30).strip()
        == b"1"
        for prop in ["ro.kernel.qemu", "ro.boot.qemu"]
    )
    if emulator:
        raise SystemExit("QNN verification requires a physical device")
    config = {
        "policy": "qnn",
        "workload": workload,
        "graphSha256": digest,
        "emulator": emulator,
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
