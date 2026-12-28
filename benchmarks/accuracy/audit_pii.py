"""Score complete annotations and spillover on disjoint local Nemotron-PII rows.

Only aggregate counts leave the evaluator. Like evaluate.py, this requires the
pinned Parquet and ONNX files, and never fetches data.
"""
import argparse
import ast
import hashlib
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
import json
import os
import re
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


def audit(rows, call, policy, entity_model=None, high_recall=False):
    total = Counter()
    by_label = defaultdict(Counter)
    options = {"piiEntityModelPath": str(entity_model)} if entity_model else {}
    if high_recall:
        options["piiEntityMode"] = "highRecall"
    for text, raw in rows:
        predictions = call(op="pii", modelRoot=str(evaluate.PII_ROOT), text=text,
                           piiProtection=policy, minConfidence=0.5, **options)
        counts, classes = coverage(text, ast.literal_eval(raw), predictions)
        total.update(counts)
        for key, label in classes.items():
            by_label[key].update(label)
    for key in ("values", "fully_hidden"):
        total[key] = sum(c[key] for c in by_label.values())
    return {"policy": policy, "overall": total, "by_label": by_label}


def parallel_audit(rows, policy, jobs, entity_model=None, high_recall=False):
    def worker(batch):
        with evaluate.sdk(1) as call:
            return audit(batch, call, policy, entity_model, high_recall)

    total = Counter()
    by_label = defaultdict(Counter)
    with ThreadPoolExecutor(max_workers=jobs) as pool:
        for result in pool.map(worker, [rows[i::jobs] for i in range(jobs)]):
            total.update(result["overall"])
            for label, counts in result["by_label"].items():
                by_label[label].update(counts)
    return {"policy": policy, "overall": total, "by_label": by_label}


def prose_sample(rows):
    """Preselect narrative-like records from the ordered rows, ignoring labels."""
    selected = []
    seen = set()
    for text, spans in rows:
        if (text in seen or len(text.split()) < 25 or len(text.splitlines()) > 3
                or re.search(r'[|{}<>*#=]|[^0-9]:', text)
                or len(re.findall(r'[.!?](?: |$)', text)) < 2):
            continue
        seen.add(text)
        selected.append((text, spans))
        if len(selected) == 1000:
            break
    return selected


def mixed_prose(db):
    """Fixed non-training windows used to compare sensitivity settings."""
    result = []
    windows = [(1, 500, 6000, 2000, 800), (501, 900, 9000, 2500, 450)]
    for low, high, offset, limit, count in windows:
        rows = db.execute("""
            SELECT text, spans FROM read_parquet(?) WHERE length(text) BETWEEN ? AND ?
            ORDER BY uid, text LIMIT ? OFFSET ?
        """, [str(evaluate.DATA / "pii.parquet"), low, high, limit, offset]).fetchall()
        result.extend(prose_sample(rows)[:count])
    return result


def main():
    import duckdb

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--offset", type=int, default=5000)
    parser.add_argument("--prose", action="store_true",
                        help="Select 1,000 narrative-like records from the next 7,000 rows")
    parser.add_argument("--long-prose", action="store_true",
                        help="Apply the prose filter to records of 501 to 900 characters")
    parser.add_argument("--policy", choices=["standard", "enhanced", "contract", "business"], default="enhanced")
    parser.add_argument("--jobs", type=int, choices=range(1, 9), default=1)
    parser.add_argument("--check", type=Path, help="Compare with an aggregate report")
    parser.add_argument("--entity-model", type=Path, help="Add a local private-span model")
    parser.add_argument("--high-recall", action="store_true", help="Use the more sensitive entity mode")
    parser.add_argument("--mixed-prose", action="store_true", help="Fixed sample of 800 short and 450 longer messages")
    args = parser.parse_args()
    if args.high_recall and not args.entity_model:
        parser.error("--high-recall requires --entity-model")
    if args.mixed_prose and (args.prose or args.long_prose or args.offset != 5000):
        parser.error("--mixed-prose selects its own ranges")
    if args.prose and args.long_prose:
        parser.error("Select one prose length range")
    narrative = args.prose or args.long_prose
    low, high = (501, 900) if args.long_prose else (0, 500)
    if args.offset < 2000:
        parser.error("Reserve the first 2,000 rows for development")
    evaluate.DATA = Path(os.getenv("PII_DATA", evaluate.DATA))
    evaluate.prepare("pii", download=False)
    with duckdb.connect(config={"threads": 1}) as db:
        rows = mixed_prose(db) if args.mixed_prose else db.execute("""
            SELECT text, spans FROM read_parquet(?) WHERE length(text) BETWEEN ? AND ?
            ORDER BY uid, text LIMIT ? OFFSET ?
        """, [str(evaluate.DATA / "pii.parquet"), low, high, 7000 if narrative else 1000, args.offset]).fetchall()
    if narrative:
        rows = prose_sample(rows)
    expected = 1250 if args.mixed_prose else 1000
    if len(rows) != expected or len({text for text, _ in rows}) != expected:
        raise ValueError(f"Expected {expected} distinct records")
    report = parallel_audit(rows, args.policy, args.jobs, args.entity_model, args.high_recall)
    if args.entity_model:
        with args.entity_model.open("rb") as stream:
            report["entity_model_sha256"] = hashlib.file_digest(stream, "sha256").hexdigest()
    if args.high_recall:
        report["entity_mode"] = "highRecall"
    if args.mixed_prose:
        report["sample"] = "mixed-prose"
    else:
        report["offset"] = args.offset
    if narrative:
        report["sample"] = "long-prose" if args.long_prose else "prose"
    print(json.dumps(report, sort_keys=True, indent=2))
    if args.check and report != json.loads(args.check.read_text(encoding="utf-8")):
        raise SystemExit("Changed coverage or spillover. Review the affected classes.")


if __name__ == "__main__":
    main()
