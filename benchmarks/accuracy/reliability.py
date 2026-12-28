"""Reproduce the local strict QA and high-recall privacy checks without downloads."""
import argparse
import ast
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
import re
from pathlib import Path

import audit_pii
import evaluate
from holdout_review import HERE, masking, units, verify_policy
from strict.strict_qa import measure

ROOT = HERE / "reliability"
WINDOWS = {"target": (0, 500, 24000, 1000), "additional": (501, 900, 18500, 500),
           "short": (0, 500, 25000, 500)}


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def sample(db, name):
    if name == "mixed":
        rows = audit_pii.mixed_prose(db)
        size = 1250
    else:
        low, high, offset, size = WINDOWS[name]
        rows = db.execute("""
            SELECT text, spans FROM read_parquet(?) WHERE length(text) BETWEEN ? AND ?
            ORDER BY uid, text LIMIT ? OFFSET ?
        """, [str(evaluate.DATA / "pii.parquet"), low, high, size, offset]).fetchall()
    if len(rows) != size or len({text for text, _ in rows}) != size:
        raise ValueError(f"Unexpected sample size in {name}")
    return rows


def reviewed(text, spans, predictions, decisions):
    """Use exact previously reviewed UTF-16 intervals only, never exempt an entire row."""
    raw, classes = audit_pii.coverage(text, spans, predictions)
    for key in ("values", "fully_hidden"):
        raw[key] = sum(c[key] for c in classes.values())
    if decisions is None:
        return raw
    hidden = {u for p in predictions for u in range(p["startIndex"], p["endIndex"])}
    visible = set()
    for index, span in enumerate(spans):
        start = evaluate.units(text[:span["start"]])
        end = evaluate.units(text[:span["end"]])
        missing = set(range(start, end)) - hidden
        item = decisions.get(index)
        if item and item["status"] == "non_value":
            if item["label"] != span["label"]:
                raise ValueError("Review refers to a different annotation")
            for a, b in item["visible"]:
                if not start <= a < b <= end:
                    raise ValueError("Review outside annotation")
                missing.difference_update(range(a, b))
        visible.update(missing)
    raw.update(unresolved_units=len(visible), unresolved_records=int(bool(visible)))
    return raw


def review_index(name):
    records = {}
    for item in read(ROOT / "review.json").get(name, []):
        decisions = records.setdefault(item["row"], {})
        if item["span"] in decisions or item["status"] not in ("non_value", "sensitive_context"):
            raise ValueError("Invalid annotation review")
        decisions[item["span"]] = item
    return records


def corpus(name, rows, model, jobs):
    index = review_index(name)

    def worker(start):
        total = Counter()
        with evaluate.sdk(1) as call:
            for j in range(start, len(rows), jobs):
                text, raw = rows[j]
                entities = call(op="pii", text=text, modelRoot=str(evaluate.PII_ROOT),
                                minConfidence=0.5, piiProtection="enhanced",
                                piiEntityModelPath=str(model), piiEntityMode="highRecall")
                decisions = index.get(j, {}) if index else None
                total.update(reviewed(text, ast.literal_eval(raw), entities, decisions))
        return total

    counts = Counter()
    with ThreadPoolExecutor(max_workers=jobs) as pool:
        for batch in pool.map(worker, range(jobs)):
            counts.update(batch)
    return counts


def messages(folder, model):
    with evaluate.sdk(1) as call:
        def sensitive(**options):
            return call(**options, piiEntityModelPath=str(model), piiEntityMode="highRecall")

        examples = read(folder / "masking.json")
        result = masking(sensitive, examples, "enhanced")
        # Some authors include the pay period in a financial label and
        # others explicitly preserve it. Retain the raw score and verify
        # that no uncovered part of an amount can be mistaken for a unit.
        for group, rows in examples.items():
            for number in result[group]["rows_with_misses"]:
                text, secrets, _ = rows[number - 1]
                entities = sensitive(op="pii", modelRoot=str(evaluate.PII_ROOT), text=text,
                                     piiProtection="enhanced", minConfidence=0.5)
                covered = {u for p in entities for u in range(p["startIndex"], p["endIndex"])}
                for secret, span in zip(secrets, units(text, secrets), strict=True):
                    if span <= covered:
                        continue
                    amount = re.fullmatch(r"([£€$][0-9.,]+) (?:a|per) (?:month|year)", secret)
                    if not amount or not set(range(min(span), min(span) + evaluate.units(amount[1]))) <= covered:
                        raise ValueError(f"Private value visible in {folder.name}/{group}/{number}")
        return result


def run(task, jobs):
    if task == "documents":
        results = {}
        for path in sorted(ROOT.glob("*/documents.json")):
            report = {k: measure(evaluate.DRIVER, **cases) for k, cases in read(path).items()}
            verify_policy({"documents": report})
            results[path.parent.name] = report
        return results
    model = Path(os.environ["LI_ENTITY_MODEL"])
    with model.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    if digest != read(HERE / "models/unseen-high.json")["entity_model_sha256"]:
        raise ValueError("Unexpected private-span weights")
    if task == "messages":
        for path, _, expected in evaluate.assets("pii"):
            if path.name != "pii.parquet":
                evaluate.verify(path, expected)
        paths = sorted(ROOT.glob("*/masking.json"))
        with ThreadPoolExecutor(max_workers=jobs) as pool:
            return dict(zip((p.parent.name for p in paths),
                            pool.map(lambda p: messages(p.parent, model), paths), strict=True))

    import duckdb
    evaluate.DATA = Path(os.getenv("PII_DATA", evaluate.DATA))
    evaluate.prepare("pii", download=False)
    with duckdb.connect(config={"threads": 1}) as db:
        return {name: corpus(name, sample(db, name), model, jobs) for name in (*WINDOWS, "mixed")}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("task", choices=("documents", "messages", "corpus"))
    parser.add_argument("--jobs", type=int, default=1, choices=range(1, 9))
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    result = run(args.task, args.jobs)
    print(json.dumps(result, indent=2, sort_keys=True, ensure_ascii=False))
    if args.check and result != read(ROOT / f"{args.task}.json"):
        raise SystemExit(f"Unexpected {args.task} results. Inspect differences.")


if __name__ == "__main__":
    main()
