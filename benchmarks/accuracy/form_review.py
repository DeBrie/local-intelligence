"""Compare automatic masking and configured fields on independently written forms."""
import argparse
from collections import Counter
import json
from pathlib import Path

import evaluate
from holdout_review import score

ROOT = Path(__file__).resolve().parent / "holdout"


def extract(call, text, public):
    # Request only public labels, even on the unmasked local reference page.
    result = call(op="document.fields", reviewedPages=["", text], fields=list(public))
    found = 0
    if [field["label"] for field in result["fields"]] != list(public):
        raise ValueError("Unexpected field list")
    for field in result["fields"]:
        if field["status"] in ("redacted", "missing"):
            if field["citations"] or field["value"] is not None:
                raise ValueError("Withheld field returned data")
            continue
        if field["status"] != "found" or field["value"] != public[field["label"]]:
            raise ValueError("Unexpected value in extracted field")
        citation, = field["citations"]
        start, end = citation["startIndex"], citation["endIndex"]
        data = text.encode("utf-16-le")
        if not 0 <= start < end <= len(data) // 2:
            raise ValueError("Invalid field offsets")
        quote = data[2*start:2*end].decode("utf-16-le")
        if (citation["page"] != 2 or citation["quote"] != quote
                or field["value"] not in quote or quote not in [s.strip() for s in text.splitlines()]):
            raise ValueError("Unexpected field citation")
        found += 1
    return found


def measure(rows, call):
    counts = {"automatic": Counter(), "configured": Counter()}
    for row in rows:
        text, private, public = row["text"], row["private"], row["public"]
        if extract(call, text, public) != len(public):
            raise ValueError("Missing public field on the reference page")
        request = dict(modelRoot=str(evaluate.PII_ROOT), text=text,
                       piiProtection="enhanced", minConfidence=0.5)
        for mode, total in counts.items():
            if mode == "configured":
                request["redactFields"] = list(private)
            entities = call(op="pii", **request)
            output = call(op="pii.redact", **request)
            result = score(text, private.values(), public.values(), entities, output)
            total.update(result)
            total["public_fields_cited"] += extract(call, output["redactedText"], public)
    return counts


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--suite", choices=["forms", "forms-check"], default="forms-check")
    args = parser.parse_args()
    folder = ROOT / args.suite
    for path, _, expected in evaluate.assets("pii"):
        if path != evaluate.DATA / "pii.parquet":
            evaluate.verify(path, expected)
    with evaluate.sdk(1) as call:
        result = measure(json.loads((folder / "forms.json").read_text(encoding="utf-8")), call)
    print(json.dumps(result, sort_keys=True, indent=2))
    if args.check and (result["configured"]["exposed_units"] or
                       result != json.loads((folder / "results.json").read_text(encoding="utf-8"))):
        raise SystemExit("Review configured masks, disclosure counts and citations.")


if __name__ == "__main__":
    main()
