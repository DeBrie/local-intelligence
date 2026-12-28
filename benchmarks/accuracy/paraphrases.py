"""Replay the independent paraphrase suites with the offline strict QA driver."""
import argparse
import json
from pathlib import Path

import evaluate
from holdout_review import HERE, verify_policy
from reliability import read
from strict.strict_qa import measure

ROOT = HERE / "paraphrases"
SIZES = {**dict.fromkeys("abcd", 30), **dict.fromkeys("efg", 40), **dict.fromkeys("hijklmn", 50)}
SUITES = tuple(SIZES)


def verify(results, baseline):
    if results.keys() != set(SUITES) or baseline.keys() != set(SUITES):
        raise ValueError("Unexpected paraphrase suites")
    for name in SUITES:
        verify_policy({"documents": results[name]})
        current = results[name]["natural"]
        before = baseline[name]["natural"]
        positive = current["groups"]["positive"]
        correct = positive.get("correct_answers", 0)
        if (any(group.get("unsupported_answers", 0) for group in current["groups"].values())
                or any(error["error"] != "missed" for error in current["errors"])
                or current["citations"]["total"] != correct):
            raise ValueError(f"Invalid strict answer in {name}")
        # A gain on one question must not conceal a loss on another.
        earlier = {error["question"] for error in before["errors"]}
        missed = {error["question"] for error in current["errors"]}
        if (not missed <= earlier
                or correct < before["groups"]["positive"].get("correct_answers", 0)):
            raise ValueError(f"Lost correct answers in {name}: {sorted(missed - earlier)}")


def check_counts(driver):
    cases = read(ROOT / "counts.json")
    if len(cases) != 32:
        raise ValueError("Missing count pairs")
    for text, positive, unsupported in cases:
        questions = [["positive", positive, "note", 1, text], ["unsupported", unsupported]]
        result = measure(driver, {"note": [text]}, questions)
        verify_policy({"documents": {"counts": result}})
        if result["errors"] or result["citations"]["total"] != 1:
            raise ValueError(f"Count pair failed for {text!r}: {result['errors']}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--driver", type=Path, default=evaluate.DRIVER)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    results = {}
    for name in SUITES:
        cases = read(ROOT / name / "documents.json")["natural"]
        results[name] = {"natural": measure(args.driver, **cases)}
    print(json.dumps(results, indent=2, sort_keys=True, ensure_ascii=False))
    if args.check:
        check_counts(args.driver)
        verify(results, read(ROOT / "baseline.json"))
        verify(results, read(ROOT / "first.json"))
        if results != read(ROOT / "results.json"):
            raise SystemExit("Paraphrase results changed. Inspect differences before updating.")


if __name__ == "__main__":
    main()
