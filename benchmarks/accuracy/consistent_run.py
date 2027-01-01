"""Reproduce the 90%/under-1% blind evaluations of the contextual reader."""

import argparse
import hashlib
import json
import sys
from pathlib import Path

from consistent import (
    consistency,
    evaluate,
    round_totals,
    validate_cases,
    validate_report,
)
from verification import ROOT

BASE = ROOT / "consistent"
ROUNDS = {
    "a": ("harbor", "housing", "arts"),
    "b": ("garden", "insurance", "library"),
    "c": ("utilities", "workshops", "campus"),
}


FOLLOWUP = {
    "d": ("rail", "markets", "sports"),
    "e": ("theatre", "clinic", "forestry"),
    "f": ("archives", "hospitality", "conservation"),
}
VERIFICATION = {
    "g": ("animals", "trades", "fieldwork"),
    "h": ("apparel", "observatories", "recycling"),
    "i": ("registry", "trekking", "electronics"),
}
ALTERNATIVE = {
    "j": ("fleet", "grocers", "planning"),
    "k": ("jewellery", "post", "collections"),
    "l": ("museums", "coworking", "farming"),
}
RECOVERY = {
    "m": ("dance", "mills", "printing"),
    "n": ("boats", "laundry", "daycare"),
    "o": ("airports", "flowers", "cinemas"),
}
SERIES = {
    "first": (ROUNDS, "contextual"),
    "followup": (FOLLOWUP, "extended"),
    "verification": (VERIFICATION, "edits"),
    "alternative": (ALTERNATIVE, "disputes"),
    "recovery": (RECOVERY, "recovery"),
}


def normalized(text):
    return " ".join(text.casefold().split())


def fixtures(series="first"):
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
    for current, (rounds, _) in SERIES.items():
        cases = _read_rounds(current, rounds, prior)
        if current == series:
            return cases
    raise ValueError(f"Unknown series {series}")


def _read_rounds(series, rounds, prior):
    """Check all earlier series for overlap before exposing the selected one."""
    files = json.loads(manifest(series).read_text())
    if set(files) != {name for names in rounds.values() for name in names}:
        raise ValueError("Wrong set names in checksum file")
    all_cases = {}
    for names in rounds.values():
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


def manifest(series):
    return BASE / ("sha256.json" if series == "first" else f"{series}-sha256.json")


def archived_gains(name, report):
    """Match the first run's recovery-only record to its named collection."""
    lines = (BASE / "recovery-run.txt").read_text().splitlines()
    (i,) = [i for i, line in enumerate(lines) if line.split()[1:3] == [name, "exact"]]
    if i == 0 or not lines[i - 1].startswith("Recovered "):
        raise ValueError(f"Missing recovery details for {name}")
    extra = json.loads(lines[i - 1].removeprefix("Recovered "))
    validate_report(extra)
    for key in ("exact", "incorrect", "unsupported"):
        if not set(extra[key]).issubset(report[key]):
            raise ValueError(f"Unexpected recovery in {name}")
    return extra


def measure(cases, models, profile, *, gains=None):
    from local_intelligence_sdk.documents import ReviewedDocument
    from local_intelligence_sdk.extractive import ExtractiveIndex

    docs = {d: ReviewedDocument(tuple(pages)) for d, pages in cases["documents"].items()}
    if profile == "recovery":
        from recovery_reader import ask

        added = []

        def answer(questions):
            predictions, recovered = ask(models, docs, questions)
            added.extend(recovered)
            return predictions

        reports = evaluate(cases, answer)
        extra = evaluate(cases, lambda _: added)
        for key in ("exact", "incorrect", "unsupported"):
            if not set(extra[key]).issubset(reports[key]):
                raise ValueError("Unexpected fallback outcome")
        if gains is not None:
            gains.update(extra)
        print("Recovered", json.dumps(extra), file=sys.stderr, flush=True)
        return reports
    if profile == "disputes":
        from probe_reader import ask

        return evaluate(cases, lambda questions: ask(models, docs, questions))
    with ExtractiveIndex(models, docs, profile=profile) as index:
        return evaluate(cases, index.ask_many)


def fingerprint(series, models):
    """Identify the Python inference code and fixed model file digests."""
    import local_intelligence_sdk.extractive as sdk

    path = Path(sdk.__file__).parent
    files = [path / name for name in ("_contextual.py", "_reader.py", "extractive.py", "evidence.py")]
    if series in ("verification", "alternative", "recovery"):
        files.extend(
            [path / "_edits.py", path / "_comparison.py", models / "roberta-base-squad2" / "edits-v1.f64"]
        )
    if series in ("alternative", "recovery"):
        from probe import FILE

        files.extend(
            [models / FILE, Path(__file__).with_name("probe.py"), Path(__file__).with_name("probe_reader.py")]
        )
    if series == "recovery":
        files.append(Path(__file__).with_name("recovery_reader.py"))
    files.append(manifest(series))
    return {f.name: hashlib.sha256(f.read_bytes()).hexdigest() for f in files}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("models", type=Path, nargs="?")
    parser.add_argument("--series", choices=SERIES, default="first")
    parser.add_argument("--round", choices=(*ROUNDS, *FOLLOWUP, *VERIFICATION, *ALTERNATIVE, *RECOVERY))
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
    rounds, profile = SERIES[args.series]
    if args.round and args.round not in rounds:
        parser.error("Choose a round in this series")
    cases = fixtures(args.series)
    if not args.summary:
        frozen = fingerprint(args.series, args.models)
        if (
            (args.check or args.require_target)
            and args.series in ("verification", "alternative", "recovery")
            and frozen != json.loads((BASE / f"{args.series}-reader.json").read_text())
        ):
            raise ValueError("Reader, classifier or inputs differ from the frozen series")
        print("SHA256", json.dumps(frozen, sort_keys=True), file=sys.stderr, flush=True)
    results = {}
    for tag, names in rounds.items():
        if args.round and args.round != tag:
            continue
        path = BASE / f"{tag}.json"
        if args.summary:
            reports = json.loads(path.read_text())
        else:
            reports = {}
            for name in names:
                gains = {}
                reports[name] = measure(cases[name], args.models, profile, gains=gains)
                if args.check and profile == "recovery" and gains != archived_gains(name, reports[name]):
                    raise ValueError(f"Recovery replay differs for {name}")
                if frozen != fingerprint(args.series, args.models):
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
            if args.check:
                saved = json.loads(path.read_text())
                # Validate before comparison. Python otherwise treats False
                # and 0, or 2.0 and 2, as identical row IDs.
                round_totals(saved)
                if reports != saved:
                    raise ValueError(f"Replay differs from {path}")

        if set(reports) != set(names):
            raise ValueError(f"Wrong set names for {tag}")
        if args.summary and profile == "recovery":
            for name in names:
                archived_gains(name, reports[name])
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
