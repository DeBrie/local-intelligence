"""Score complete annotations and spillover on disjoint local Nemotron-PII rows.

Only aggregate counts leave the evaluator. Like evaluate.py, this requires the
pinned Parquet and ONNX files, and never fetches data.
"""
import argparse
import ast
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path

import evaluate


def coverage(text, spans, predictions):
    # Reuse the reference scorer's offset validation and character accounting.
    _, sensitive, masked, covered = evaluate.pii_counts(text, spans, predictions)
    positions = set()
    data = text.encode("utf-16-le")
    for entity in predictions:
        start, end = entity["startIndex"], entity["endIndex"]
        if not 0 <= start < end <= len(data) // 2:
            raise ValueError("Invalid PII prediction")
        data[2 * start:2 * end].decode("utf-16-le")
        positions.update(range(start, end))
    classes = defaultdict(Counter)
    for span in spans:
        start = evaluate.units(text[:span["start"]])
        end = evaluate.units(text[:span["end"]])
        count = len(positions.intersection(range(start, end)))
        classes[span["label"]].update(values=1, fully_hidden=int(count == end - start),
                                      exposed_units=end - start - count)
    counts = Counter(records=1, records_with_leaks=int(covered != sensitive),
                     sensitive_units=sensitive, exposed_units=sensitive - covered,
                     unlabelled_units_masked=masked - covered,
                     total_units=len(data) // 2)
    return counts, classes


def audit(rows, call, policy):
    total = Counter()
    by_label = defaultdict(Counter)
    for text, raw in rows:
        predictions = call(op="pii", modelRoot=str(evaluate.PII_ROOT), text=text,
                           piiProtection=policy, minConfidence=0.5)
        counts, classes = coverage(text, ast.literal_eval(raw), predictions)
        total.update(counts)
        for key, label in classes.items():
            by_label[key].update(label)
    for key in ("values", "fully_hidden"):
        total[key] = sum(c[key] for c in by_label.values())
    return {"policy": policy, "overall": total, "by_label": by_label}


def parallel_audit(rows, policy, jobs):
    def worker(batch):
        with evaluate.sdk(1) as call:
            return audit(batch, call, policy)

    total = Counter()
    by_label = defaultdict(Counter)
    with ThreadPoolExecutor(max_workers=jobs) as pool:
        for result in pool.map(worker, [rows[i::jobs] for i in range(jobs)]):
            total.update(result["overall"])
            for label, counts in result["by_label"].items():
                by_label[label].update(counts)
    return {"policy": policy, "overall": total, "by_label": by_label}


def main():
    import duckdb

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--offset", type=int, default=5000)
    parser.add_argument("--policy", choices=["standard", "enhanced", "contract", "business"], default="enhanced")
    parser.add_argument("--jobs", type=int, choices=range(1, 9), default=1)
    parser.add_argument("--check", type=Path, help="Compare with an aggregate report")
    args = parser.parse_args()
    if args.offset < 2000:
        parser.error("Reserve the first 2,000 rows for development")
    evaluate.DATA = Path(os.getenv("PII_DATA", evaluate.DATA))
    evaluate.prepare("pii", download=False)
    with duckdb.connect(config={"threads": 1}) as db:
        rows = db.execute("""
            SELECT text, spans FROM read_parquet(?) WHERE length(text) <= 500
            ORDER BY uid, text LIMIT 1000 OFFSET ?
        """, [str(evaluate.DATA / "pii.parquet"), args.offset]).fetchall()
    if len(rows) != 1000 or len(set(text for text, _ in rows)) != 1000:
        raise ValueError("Expected 1,000 distinct records")
    report = parallel_audit(rows, args.policy, args.jobs)
    report["offset"] = args.offset
    print(json.dumps(report, sort_keys=True, indent=2))
    if args.check and report != json.loads(args.check.read_text(encoding="utf-8")):
        raise SystemExit("Changed coverage or spillover. Review the affected classes.")


if __name__ == "__main__":
    main()
