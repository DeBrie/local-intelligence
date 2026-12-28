"""Replay independent semantic questions and minimal contrasts through the local SDK."""
import argparse
import json
from pathlib import Path

import evaluate
from holdout_review import HERE, verify_policy
from reliability import read
from strict.strict_qa import measure

ROOT = HERE / "semantics"
SUITES = (*"pqrstuvwxyz", "methods", "mixed", "scope", "general", "natural")


def summarize(cases, result, check=True):
    if check:
        verify_policy({"documents": {"semantics": result}})
        if any(e["error"] != "missed" for e in result["errors"]):
            raise ValueError("Incorrect answer or citation")
    rows = cases["questions"]
    errors = {e["question"] for e in result["errors"]}
    answered = [q for kind, q, *_ in rows if kind == "positive" and q not in errors]
    if check and (len(answered) != result["citations"]["total"]
                  or len(rows) != result["questions"]):
        raise ValueError("Missing result or mismatched citation count")
    return {
        "correct": sorted(answered),
        "incorrect": sorted(e["question"] for e in result["errors"] if e["error"] != "missed"),
    }


def contrasts(driver, check=True):
    # Index each sentence alone so that similar passages cannot cause
    # accidental abstention through the conflict check.
    totals = {"correct": [], "incorrect": []}
    for sentence, positive, unsupported in read(ROOT / "contrast.json"):
        cases = {"documents": {"note": [sentence]}, "questions": [
            ["positive", positive, "note", 1, sentence], ["unsupported", unsupported]]}
        result = summarize(cases, measure(driver, **cases), check)
        for field in totals:
            totals[field].extend(result[field])
    return {field: sorted(values) for field, values in totals.items()}


def check_qualifiers(driver, results, baseline):
    """An otherwise matching sentence may be conditional, historical or speculative."""
    for name in SUITES:
        gains = set(results[name]["correct"]) - set(baseline[name]["correct"])
        cases, = read(ROOT / name / "documents.json").values()
        for _, q, *gold in cases["questions"]:
            if q not in gains:
                continue
            sentence = gold[-1]
            body = sentence[0].lower() + sentence[1:]
            for altered in (
                f"Suppose {body}", f"Experts doubt {body}", f"Previously {body}",
                f"Possibly {body}", f"{sentence.rstrip('.')} if approved.",
                f"{sentence.rstrip('.')} for trial members only.",
                f"{sentence.rstrip('.')} unless the supervisor intervenes.",
            ):
                row = measure(driver, {"note": [altered]}, [["unsupported", q]])
                if row["errors"]:
                    raise ValueError(f"Qualifier ignored for {q!r} in {altered!r}")


def verify(results, previous):
    for name in (*SUITES, "contrast"):
        if results[name]["incorrect"]:
            raise ValueError(f"Unsupported answer in {name}")
        lost = set(previous[name]["correct"]) - set(results[name]["correct"])
        if lost:
            raise ValueError(f"Lost correct answers in {name}: {sorted(lost)}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--driver", type=Path, default=evaluate.DRIVER)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    results = {}
    for name in SUITES:
        cases, = read(ROOT / name / "documents.json").values()
        results[name] = summarize(cases, measure(args.driver, **cases), args.check)
    results["contrast"] = contrasts(args.driver, args.check)
    print(json.dumps(results, indent=2, sort_keys=True, ensure_ascii=False))
    if args.check:
        check_qualifiers(args.driver, results, read(ROOT / "baseline.json"))
        for report in ("baseline", "first", "results"):
            verify(results, read(ROOT / f"{report}.json"))
        if results != read(ROOT / "results.json"):
            raise SystemExit("Results changed. Inspect differences before updating.")


if __name__ == "__main__":
    main()
