"""Summarize an Android three-way threading experiment, including paired blocks."""
import argparse
import json
from itertools import permutations
from pathlib import Path
from statistics import median

from summarize import MODELS, canonical, number, summarize, table

BUILDS = {"native": "Kotlin", "rust": "Rust (2)", "auto": "Rust (auto)"}


def percent(change):
    return "0.0%" if abs(change) < 0.0005 else f"{change:+.1%}"


def validate(data):
    runs = data["runs"]
    order = [run["variant"] for run in runs]
    blocks = [tuple(order[i:i + 3]) for i in range(0, len(order), 3)]
    if order != data["order"] or sorted(blocks) != sorted(permutations(BUILDS)):
        raise ValueError("Expected each of the six three-build launch orders exactly once")
    if len(set(data["packageSha256"].values())) != 3 or set(data["packageSha256"]) != set(BUILDS):
        raise ValueError("Expected three different APKs")
    outputs = canonical(runs[0]["outputs"])
    for run in runs:
        if len(outputs) != 5 or canonical(run["outputs"]) != outputs:
            raise ValueError("Model outputs differ between launches or are missing")
        if (len(run["latencyMs"]) != data["samples"] or not run["latencyMs"]
                or min(run["latencyMs"]) <= 0 or number(run["processCpuMs"]) <= 0):
            raise ValueError("Incomplete warm measurements")
    return runs


def report(directory, onnx_only=False):
    metrics, comparisons, sizes = [], [], []
    builds = json.loads((directory / "android-size.json").read_text())
    for key, name in BUILDS.items():
        build = builds[key]
        sizes.append([name, build["compressed"], build["uncompressed"],
                      build["nativeLibrariesBytes"].get("liblocal_intelligence_mobile.so", "—")])
    identity = None
    for model, name in MODELS.items():
        if onnx_only and model == "semantic":
            continue
        data = json.loads((directory / f"android-{model}.json").read_text())
        if data["platform"] != "android" or data["model"] != model:
            raise ValueError(f"Incorrect workload for {model}")
        current = data["packageSha256"], data["harnessSha256"]
        if identity and identity != current:
            raise ValueError("APKs or workload changed between models")
        identity = current
        runs = validate(data)
        stats, launches = {}, {}
        for variant, label in BUILDS.items():
            group = [run for run in runs if run["variant"] == variant]
            result = summarize(group)
            result["cpu"] = median(run["processCpuMs"] / len(run["latencyMs"]) for run in group)
            stats[variant] = result
            launches[variant] = [median(run["latencyMs"]) for run in group]
            ratio = median(run["processCpuMs"] / sum(run["latencyMs"]) for run in group)
            columns = ("median", "p95", "first", "warm", "peak", "cpu")
            metrics.append([name, label, *(f"{result[k]:.2f}" for k in columns), f"{ratio:.2f}"])
        for baseline in ("rust", "native"):
            # Each group is in launch order, with exactly one launch in each block.
            pairs = list(zip(launches[baseline], launches["auto"]))
            changes = [after / before - 1 for before, after in pairs]
            deltas = [stats["auto"][k] / stats[baseline][k] - 1 for k in ("median", "p95", "cpu")]
            comparisons.append([name, BUILDS[baseline], *(percent(d) for d in deltas),
                                percent(median(changes)), f"{sum(x < 0 for x in changes)}/{len(changes)}",
                                f"{stats['auto']['warm'] - stats[baseline]['warm']:+.2f}"])
    table("Automatic Rust relative to each baseline",
          ["Model", "Baseline", "Median", "p95", "CPU/call", "Median paired change", "Faster blocks", "Warm RSS Δ (MiB)"],
          comparisons)
    table("Measurements",
          ["Model", "Build", "Median (ms)", "p95 (ms)", "First (ms)", "Warm RSS (MiB)", "Peak RSS (MiB)",
           "CPU ms/call", "CPU/wall"], metrics)
    table("Release size in bytes", ["Build", "APK", "Unpacked", "Rust library"], sizes)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--onnx-only", action="store_true", help="Summarize only PII and sentiment")
    args = parser.parse_args()
    try:
        report(args.directory, args.onnx_only)
    except (OSError, KeyError, TypeError, ValueError) as exc:
        parser.error(str(exc))
