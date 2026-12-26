"""Compare paired mobile benchmark JSON files and print Markdown tables."""
import argparse
import json
import math
import sys
from pathlib import Path
from statistics import median

PLATFORMS = {"ios": "iOS", "android": "Android"}
MODELS = {"pii": "PII", "sentiment": "Sentiment", "semantic": "MiniLM"}
VARIANTS = ("native", "rust")


def number(value):
    if type(value) not in (int, float) or not math.isfinite(value) or value < 0:
        raise ValueError(f"Expected a finite nonnegative measurement, got {value!r}")
    return value


def canonical(value):
    if isinstance(value, float):
        if not math.isfinite(value):
            raise ValueError("Nonfinite model output")
        return round(value, 5)
    if isinstance(value, list):
        return [canonical(item) for item in value]
    if isinstance(value, dict):
        return {key: canonical(item) for key, item in value.items()}
    return value


def summarize(runs):
    samples = sorted(number(ms) for run in runs for ms in run["latencyMs"])
    return {
        "median": median(samples),
        "p95": samples[math.ceil(0.95 * len(samples)) - 1],
        "first": median(number(r["firstMs"]) for r in runs),
        "warm": median(number(r["warmKiB"]) for r in runs) / 1024,
        "peak": median(number(r["sampledPeakKiB"]) for r in runs) / 1024,
        "growth": median(r["warmKiB"] - number(r["idleKiB"]) for r in runs) / 1024,
    }


def compare(pair, metrics, baseline="native"):
    cells = []
    for metric in metrics:
        before, after = pair[baseline][metric], pair["rust"][metric]
        change = f"{(after - before) / before:+.1%}" if before > 0 else "n/a"
        cells.extend([f"{before:.2f} → {after:.2f}", change])
    return cells


def table(title, header, rows):
    if not rows:
        return
    print(f"\n## {title}\n")
    for row in [header, ["---"] * len(header), *rows]:
        print("| " + " | ".join(str(cell).replace("|", "\\|").replace("\n", " ") for cell in row) + " |")


def report(directory):
    latency, memory, sizes, detail = [], [], [], []
    descriptions, ranges, previous = [], [], []
    missing, errors = [], []
    for platform, label in PLATFORMS.items():
        path = directory / f"{platform}-size.json"
        if path.exists():
            builds = json.loads(path.read_text())
            description = " → ".join(dict.fromkeys(builds[v]["description"] for v in VARIANTS))
            descriptions.append(f"**{label}** {description}")
            for key, metric in (("compressed", "Compressed"), ("uncompressed", "Uncompressed")):
                before, after = (number(builds[v][key]) / 2**20 for v in VARIANTS)
                change = f"{(after - before) / before:+.1%}" if before else "n/a"
                sizes.append([label, metric, f"{before:.2f}", f"{after:.2f}",
                              f"{after - before:+.2f}", change])
        else:
            missing.append(path.name)
        for model, name in MODELS.items():
            if platform == "ios" and model == "semantic":
                continue
            path = directory / f"{platform}-{model}.json"
            if not path.exists():
                missing.append(path.name)
                continue
            runs = json.loads(path.read_text())["runs"]
            allowed = (*VARIANTS, "previous") if platform == "ios" else VARIANTS
            if any(r["variant"] not in allowed for r in runs):
                raise ValueError(f"Unknown variant in {path.name}")
            groups = {v: [r for r in runs if r["variant"] == v] for v in allowed}
            if not all(groups[v] for v in VARIANTS):
                missing.append(f"{path.name} (unpaired)")
                continue
            if any(not r["latencyMs"] or not r["outputs"] for r in runs):
                raise ValueError(f"Missing timings or outputs in {path.name}")
            summaries = {v: summarize(group) for v, group in groups.items() if group}
            first = canonical(runs[0]["outputs"])
            mismatches = [str(i) for i, r in enumerate(runs, 1) if canonical(r["outputs"]) != first]
            if mismatches:
                errors.append(f"{label} {name} outputs differ from run 1 in runs {', '.join(mismatches)}.")
            row = [label, name]
            if "previous" in summaries:
                count = sum(len(r["latencyMs"]) for r in groups["previous"])
                previous.append(row + [count] + compare(summaries, ["median", "p95", "warm"], "previous"))
            latency.append(row + compare(summaries, ["median", "p95", "first"]))
            memory.append(row + compare(summaries, ["warm", "peak", "growth"]))
            limits = []
            for variant in VARIANTS:
                group = groups[variant]
                medians = [median(r["latencyMs"]) for r in group]
                rss = [r["warmKiB"] / 1024 for r in group]
                for values in (medians, rss):
                    limits.append(f"{min(values):.2f}–{max(values):.2f}")
            ranges.append(row + limits)
            counts = [str(sum(len(r["latencyMs"]) for r in groups[v])) for v in VARIANTS]
            ordered = ", ".join(f"{r['variant']} {median(r['latencyMs']):.2f}" for r in runs)
            detail.append(row + [" → ".join(counts), ordered, "Mismatch" if mismatches else "Match"])

    if not latency and not sizes:
        raise ValueError(f"No paired results in {directory}")
    print("Pairs show **native → Rust** unless otherwise labelled. Changes are relative to the first value.")
    if missing:
        print("\nPartial results. Missing " + ", ".join(missing) + ".")
    for issue in errors:
        print(f"\n**Warning** {issue}")
    table("Inference latency (ms)",
          ["Platform", "Model", "Warm median", "Change", "Warm p95", "Change", "First call", "Change"], latency)
    table("Previous Rust → current Rust",
          ["Platform", "Model", "Previous calls", "Median (ms)", "Change", "p95 (ms)", "Change",
           "Warm RSS (MiB)", "Change"], previous)
    table("Process RSS (MiB)",
          ["Platform", "Model", "Warm", "Change", "Sampled peak", "Change", "Warm minus idle", "Change"], memory)
    table("App size (MiB)",
          ["Platform", "Measure", "Native", "Rust", "Difference", "Change"], sizes)
    for description in descriptions:
        print("\n" + description)
    table("Range across launches",
          ["Platform", "Model", "Native median (ms)", "Native warm RSS (MiB)",
           "Rust median (ms)", "Rust warm RSS (MiB)"], ranges)
    table("Run variability and output checks",
          ["Platform", "Model", "Warm calls", "Run medians in order (ms)", "Outputs"], detail)
    if latency:
        print("\nWarm calls are pooled across runs. The p95 uses nearest rank. First-call latency "
              "and RSS are medians across launches. Warm minus idle is calculated per launch "
              "before taking the median. Output checks compare the recorded samples across all "
              "launches, rounding floating-point values to five decimal places.")
    return int(bool(errors))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    try:
        sys.exit(report(parser.parse_args().directory))
    except (OSError, KeyError, TypeError, ValueError) as exc:
        parser.error(str(exc))
