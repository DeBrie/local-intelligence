"""Replay the local extractive SDK and strict baseline on independently authored notes."""

import argparse
import json
import sys
from pathlib import Path

from verification import ROOT, strict

BASE = ROOT / "extractive"
ROUNDS = {
    "first": ("finance", "public", "rental"),
    "confirmation": ("makers", "media", "logistics"),
    "replication": ("culture", "environment", "events"),
    "transfer": ("catering", "offices", "transport"),
}


def summarize(cases, responses):
    report = {"exact": [], "incorrect": [], "unsupported": []}
    for i, ((kind, q, *gold), response) in enumerate(zip(cases["questions"], responses, strict=True)):
        if kind not in ("positive", "unsupported") or bool(gold) != (kind == "positive"):
            raise ValueError(f"Bad label at {i}")
        sources = response["sources"]
        if response["status"] == "no_match":
            if sources or response["answer"] is not None:
                raise ValueError("Nonempty abstention")
            continue
        if response["status"] != "ok" or not sources:
            raise ValueError("Unexpected response")
        quotes = [[s["id"], s["metadata"]["page"], s["text"]] for s in sources]
        for doc, page, sentence in quotes:
            pages = cases["documents"][doc]
            if (
                type(page) != int
                or not 1 <= page <= len(pages)
                or not sentence
                or sentence not in pages[page - 1]
            ):
                raise ValueError("Unfaithful citation")
        if response["answer"] != "\n".join(f"[{n}] {s}" for n, (_, _, s) in enumerate(quotes, 1)):
            raise ValueError("Answer differs from citation")
        outcome = "unsupported" if not gold else "exact" if quotes == [gold] else "incorrect"
        report[outcome].append(i)
    report["indirect"] = sum(i % 4 == 2 for i in report["exact"])
    return report


def evaluate(path, models, *, check_premise):
    from local_intelligence_sdk.documents import ReviewedDocument
    from local_intelligence_sdk.extractive import ExtractiveIndex

    (cases,) = json.loads(path.read_text(encoding="utf-8")).values()
    docs = {d: ReviewedDocument(tuple(pages)) for d, pages in cases["documents"].items()}
    baseline = summarize(cases, strict(cases))
    with ExtractiveIndex(models, docs, check_premise=check_premise) as index:
        responses = index.ask_many([q for _, q, *_ in cases["questions"]])
    return {"strict": baseline, "extractive": summarize(cases, responses)}


def totals(reports):
    """Count first-run outcomes. Each set has exactly 100 questions of each class."""
    n = 100 * len(reports)
    if not n:
        raise ValueError("No sets to score")
    counts = {key: 0 for key in ("exact", "incorrect", "unsupported", "indirect")}
    for result in reports.values():
        for key in counts:
            value = result["extractive"][key]
            counts[key] += value if key == "indirect" else len(value)
    return dict(
        per_class=n, **counts, target_met=5 * counts["exact"] >= 3 * n and 100 * counts["unsupported"] < n
    )


def recorded():
    # Keep the original algorithm separate. Combining rounds is valid only
    # when both the model and the decision rule were frozen throughout.
    pooled = {}
    for name, sets in ROUNDS.items():
        reports = json.loads((BASE / f"{name}.json").read_text())
        if set(reports) != set(sets) or pooled.keys() & reports.keys():
            raise ValueError(f"Unexpected or repeated set in {name}")
        print(name, totals(reports))
        if name != "first":
            pooled.update(reports)
    print("Pooled with premise check", totals(pooled))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("models", type=Path, nargs="?")
    parser.add_argument(
        "--summary", action="store_true", help="Summarize saved first runs without loading models"
    )
    parser.add_argument("--round", choices=ROUNDS)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    if args.summary:
        if args.round or args.models or args.check:
            parser.error("Use --summary alone")
        return recorded()
    if not args.models or not args.round:
        parser.error("Supply the local models directory and --round")
    reports = {}
    for name in ROUNDS[args.round]:
        reports[name] = evaluate(
            BASE / name / "documents.json", args.models, check_premise=args.round != "first"
        )
        for mode, report in reports[name].items():
            print(
                name,
                mode,
                {k: len(v) if isinstance(v, list) else v for k, v in report.items()},
                file=sys.stderr,
                flush=True,
            )
    print(totals(reports), file=sys.stderr)
    if args.check:
        if reports != json.loads((BASE / f"{args.round}.json").read_text()):
            raise ValueError("Replay differs from saved results")
    else:
        print(json.dumps(reports, indent=2))


if __name__ == "__main__":
    main()
