"""Reproduce the 90%/under-1% blind evaluations of the contextual reader."""

import argparse
import hashlib
import json
import sys
from pathlib import Path

from consistent import consistency, evaluate, round_totals, validate_cases
from verification import ROOT

BASE = ROOT / "consistent"
ROUNDS = {
    "a": ("harbor", "housing", "arts"),
    "b": ("garden", "insurance", "library"),
    "c": ("utilities", "workshops", "campus"),
}


def normalized(text):
    return " ".join(text.casefold().split())


def fixtures():
    """Reject duplicate questions or quotes and changed files before running inference."""
    prior = set()
    historical = {"extractive": 12, "verification": 3, "semantics": 16, "paraphrases": 14}
    for family, minimum in historical.items():
        paths = list((ROOT / family).glob("*/documents.json"))
        if len(paths) < minimum:
            raise ValueError(f"Missing historical files in {family}")
        for path in paths:
            for cases in json.loads(path.read_text(encoding="utf-8")).values():
                prior.update(normalized(row[1]) for row in cases["questions"])
                prior.update(normalized(row[4]) for row in cases["questions"] if len(row) == 5)
    files = json.loads((BASE / "sha256.json").read_text())
    if set(files) != {name for names in ROUNDS.values() for name in names}:
        raise ValueError("Wrong set names in checksum file")
    all_cases = {}
    for names in ROUNDS.values():
        for name in names:
            content = (BASE / name / "documents.json").read_bytes()
            if hashlib.sha256(content).hexdigest() != files[name]:
                raise ValueError(f"Fixture changed: {name}")
            (cases,) = json.loads(content).values()
            validate_cases(cases)
            for i, row in enumerate(cases["questions"]):
                for text in row[1::3]:
                    key = normalized(text)
                    if key in prior:
                        raise ValueError(f"Duplicate in {name} row {i}")
                    prior.add(key)
            all_cases[name] = cases
    return all_cases


def measure(cases, models):
    from local_intelligence_sdk.documents import ReviewedDocument
    from local_intelligence_sdk.extractive import ExtractiveIndex

    docs = {d: ReviewedDocument(tuple(pages)) for d, pages in cases["documents"].items()}
    with ExtractiveIndex(models, docs, profile="contextual") as index:
        return evaluate(cases, index.ask_many)


def fingerprint():
    """Identify the Python inference code and fixed model file digests."""
    import local_intelligence_sdk.extractive as sdk

    path = Path(sdk.__file__).parent
    files = [path / name for name in ("_contextual.py", "_reader.py", "extractive.py", "evidence.py")]
    files.append(BASE / "sha256.json")
    return {f.name: hashlib.sha256(f.read_bytes()).hexdigest() for f in files}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("models", type=Path, nargs="?")
    parser.add_argument("--round", choices=ROUNDS)
    parser.add_argument(
        "--check", action="store_true", help="Require the same exact, incorrect and unsupported row IDs"
    )
    parser.add_argument(
        "--summary", action="store_true", help="Read and score the saved reports without models"
    )
    parser.add_argument(
        "--require-target", action="store_true", help="Exit nonzero unless every round passes"
    )
    args = parser.parse_args()
    if args.summary:
        if args.models or args.round or args.check:
            parser.error("--summary reads all saved reports without running models")
    elif not args.models:
        parser.error("Pass a local model directory or --summary")
    if args.require_target and args.round:
        parser.error("Consistency requires all rounds")
    cases = fixtures()
    if not args.summary:
        frozen = fingerprint()
        print("SHA256", json.dumps(frozen, sort_keys=True), file=sys.stderr, flush=True)
    results = {}
    for tag, names in ROUNDS.items():
        if args.round and args.round != tag:
            continue
        path = BASE / f"{tag}.json"
        if args.summary:
            reports = json.loads(path.read_text())
        else:
            reports = {}
            for name in names:
                reports[name] = measure(cases[name], args.models)
                if frozen != fingerprint():
                    raise ValueError("Reader or input manifest changed during evaluation")
                stats = reports[name]
                print(
                    tag,
                    name,
                    "exact",
                    len(stats["exact"]),
                    "unsupported",
                    len(stats["unsupported"]),
                    "incorrect",
                    len(stats["incorrect"]),
                    "indirect",
                    stats["indirect"],
                    file=sys.stderr,
                    flush=True,
                )
            if args.check and reports != json.loads(path.read_text()):
                raise ValueError(f"Replay differs from {path}")

        if set(reports) != set(names):
            raise ValueError(f"Wrong set names for {tag}")
        results[tag] = reports
        print(tag, round_totals(reports), file=sys.stderr)
    if not args.check and not args.summary:
        print(json.dumps(results[args.round] if args.round else results, indent=2))
    if not args.round:
        passed = consistency(results)
        print("All rounds passed", passed, file=sys.stderr)
        if args.require_target and not passed:
            raise SystemExit(1)


if __name__ == "__main__":
    main()
