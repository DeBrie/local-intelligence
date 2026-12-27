"""Measure over-masking and missed personal dates on synthetic English forms."""

import itertools
import json

import evaluate


BUSINESS = [
    ("The service agreement expires on ", "30 June 2027"),
    ("Lease is effective from ", "2027-01-15"),
    ("Contract renewal date: ", "July 15, 2029"),
    ("This agreement ends on ", "21 Oct 2028"),
    ("Contract starts on ", "2026-03-05"),
    ("Contract expiration date: ", "November 3, 2028"),
]
PERSONAL = [
    ("Date of birth: ", "1991-04-15"),
    ("DOB: ", "12/05/1990"),
    ("Born on ", "7 May 1989"),
    ("Birth date: ", "August 5, 1993"),
]


def measure(call, policy):
    preserved = protected = both = total = 0
    for (label, date), (field, birth) in itertools.product(BUSINESS, PERSONAL):
        prefix = f"{label}{date}. {field}"
        text = f"{prefix}{birth}."
        spans = call(
            op="pii", text=text, modelRoot=str(evaluate.PII_ROOT), piiProtection=policy
        )
        # Templates are ASCII. Character offsets equal UTF-16 offsets here.
        masked = set()
        for span in spans:
            start, end = span["startIndex"], span["endIndex"]
            if not 0 <= start < end <= len(text) or "source" not in span:
                raise ValueError("Expected valid rule-augmented PII spans")
            masked.update(range(start, end))
        visible = masked.isdisjoint(range(len(label), len(label) + len(date)))
        hidden = masked.issuperset(range(len(prefix), len(prefix) + len(birth)))
        preserved += visible
        protected += hidden
        both += visible and hidden
        total += 1
    return dict(
        records=total, businessDateKept=preserved, birthDateMasked=protected, both=both
    )


if __name__ == "__main__":
    with evaluate.sdk(1) as sdk:
        runs = {mode: measure(sdk, mode) for mode in ("enhanced", "contract")}
        print(json.dumps(runs, indent=2))
