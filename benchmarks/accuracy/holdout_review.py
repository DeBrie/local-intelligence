"""Evaluate frozen synthetic questions and masking labels via the offline SDK."""
import argparse
from collections import Counter
import json
from pathlib import Path

import evaluate
from strict.strict_qa import measure

HERE = Path(__file__).resolve().parent / "holdout"
SUITES = (
    "development", "evaluation", "independent",
    "round-a", "round-b", "round-c", "round-d", "round-e", "round-f", "round-g",
)
CHALLENGES = ("indirect", "conversational", "narrative", "qa-confirmation", "sealed")
PRIVACY_ONLY = ("confirmation", "check-notes")
POLICIES = ("standard", "enhanced", "contract", "business")


def units(text, values):
    """Resolve unique exact substrings to half-open UTF-16 unit ranges."""
    ranges = []
    for value in values:
        if not value or text.count(value) != 1:
            raise ValueError("Missing or ambiguous annotation")
        start = evaluate.units(text[:text.index(value)])
        span = set(range(start, start + evaluate.units(value)))
        if any(span & other for other in ranges):
            raise ValueError("Overlapping annotations")
        ranges.append(span)
    return ranges


def score(text, secrets, preserve, entities, output):
    private, public = units(text, secrets), units(text, preserve)
    sensitive = set().union(*private)
    if not sensitive.isdisjoint(set().union(*public)):
        raise ValueError("Conflicting labels")
    data = text.encode("utf-16-le")
    # The standard detector can emit overlapping spans for different types.
    # Redaction takes their union but preserves adjacent, separate spans.
    ranges = []
    for item in sorted(entities, key=lambda e: e["startIndex"]):
        start, end = item["startIndex"], item["endIndex"]
        if not 0 <= start < end <= len(data) // 2:
            raise ValueError("Invalid offsets")
        data[2*start:2*end].decode("utf-16-le")  # Check both surrogate boundaries.
        if ranges and ranges[-1][1] > start:
            ranges[-1] = (ranges[-1][0], max(end, ranges[-1][1]))
        else:
            ranges.append((start, end))
    cursor, masked, parts = 0, set(), []
    for start, end in ranges:
        parts.append(data[2*cursor:2*start].decode("utf-16-le"))
        parts.append("[REDACTED]")
        masked.update(range(start, end))
        cursor = end
    parts.append(data[2*cursor:].decode("utf-16-le"))
    if output != {"redactedText": "".join(parts), "redactions": len(ranges)}:
        raise ValueError("Returned redaction disagrees with detected spans")
    return Counter(records=1, values=len(private), fully_masked=sum(x <= masked for x in private),
                   sensitive_units=len(sensitive), exposed_units=len(sensitive - masked),
                   preserve_values=len(public), preserved=sum(x.isdisjoint(masked) for x in public),
                   unlabelled_units_masked=len(masked - sensitive),
                   controls=int(not private), altered_controls=int(not private and bool(masked)))


def masking(call, groups, policy):
    results = {}
    for group, rows in groups.items():
        counts = Counter()
        missed, overmasked = [], []
        for number, (text, secrets, preserve) in enumerate(rows, start=1):
            request = dict(text=text, modelRoot=str(evaluate.PII_ROOT), minConfidence=0.5,
                           piiProtection=policy)
            result = score(text, secrets, preserve, call(op="pii", **request),
                           call(op="pii.redact", **request))
            if result["exposed_units"]:
                missed.append(number)
            if result["preserve_values"] != result["preserved"]:
                overmasked.append(number)
            counts.update(result)
        results[group] = dict(counts, rows_with_misses=missed, rows_with_lost_values=overmasked)
    return results


def measure_suite(suite, documents_only=False):
    documents = {}
    if suite.name not in PRIVACY_ONLY:
        questions = json.loads((suite / "documents.json").read_text(encoding="utf-8"))
        documents = {group: measure(evaluate.DRIVER, **cases) for group, cases in questions.items()}
    if documents_only:
        return {"documents": documents}
    labels = json.loads((suite / "masking.json").read_text(encoding="utf-8"))
    with evaluate.sdk(1) as sdk:
        policies = {p: masking(sdk, labels, p) for p in POLICIES}
    return dict(documents=documents, masking=policies)


def verify_policy(report):
    """These failures should never be accepted by replacing a snapshot."""
    for group, result in report["documents"].items():
        citations = result["citations"]
        if (citations["total"] != citations["matches_gold"]
                or citations["total"] != citations["verbatim_at_source"]):
            raise ValueError(f"Unsupported answer in {group}")
        for label, counts in result["groups"].items():
            if label != "positive" and counts.get("abstained", 0) != counts["cases"]:
                raise ValueError(f"Expected abstention in {group}/{label}")
    if "masking" not in report:
        return
    for group, model in report["masking"]["standard"].items():
        extra = report["masking"]["enhanced"][group]
        if (extra["fully_masked"] < model["fully_masked"]
                or extra["exposed_units"] > model["exposed_units"]):
            raise ValueError(f"Enhanced masking lost model coverage in {group}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--suite", choices=(*SUITES, *CHALLENGES, *PRIVACY_ONLY, "all"), default="evaluation")
    parser.add_argument("--documents-only", action="store_true",
                        help="Exercise the full strict regression without any model files")
    args = parser.parse_args()
    if not args.documents_only:
        for path, _, expected in evaluate.assets("pii"):
            if path != evaluate.DATA / "pii.parquet":
                evaluate.verify(path, expected)
    if args.documents_only and args.suite in PRIVACY_ONLY:
        parser.error(f"The {args.suite} suite contains only privacy examples.")
    available = (*SUITES, *CHALLENGES)
    if not args.documents_only:
        available += PRIVACY_ONLY
    names = available if args.suite == "all" else (args.suite,)
    reports = {}
    for name in names:
        suite = HERE / name
        report = reports[name] = measure_suite(suite, args.documents_only)
        if args.check:
            verify_policy(report)
            checked = json.loads((suite / "results.json").read_text(encoding="utf-8"))
            if args.documents_only:
                checked = {"documents": checked["documents"]}
            if report != checked:
                raise SystemExit(f"Results changed in {name}. Inspect affected rows before updating.")
    print(json.dumps(reports if args.suite == "all" else reports[args.suite],
                     indent=2, ensure_ascii=False, sort_keys=True))


if __name__ == "__main__":
    main()
