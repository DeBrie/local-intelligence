"""Reproduce the original PII benchmark and check a second disjoint set of texts."""

import argparse
import json
import os
from pathlib import Path

import evaluate


def measure(db, call, mode):
    def checked(**fields):
        entities = call(**fields, piiProtection=mode)
        if mode == "enhanced" and any(
            e.get("source") not in {"model", "rule", "mixed"} for e in entities
        ):
            raise ValueError("Missing enhanced PII provenance. Rebuild the SDK driver.")
        return entities

    return {
        label: evaluate.pii(db, checked, offset=offset)
        for label, offset in (("original", 0), ("second", 1000))
    }


def main():
    import duckdb

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--mode", choices=["standard", "enhanced", "both"], default="both"
    )
    args = parser.parse_args()
    modes = ["standard", "enhanced"] if args.mode == "both" else [args.mode]
    evaluate.DATA = Path(os.environ.get("PII_DATA", evaluate.DATA))
    evaluate.prepare("pii", False)
    with duckdb.connect(config={"threads": 1}) as db, evaluate.sdk(1) as call:
        reports = {mode: measure(db, call, mode) for mode in modes}
    print(json.dumps(reports, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
