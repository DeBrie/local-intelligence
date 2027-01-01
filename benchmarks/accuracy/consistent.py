"""Score three fresh extractive rounds separately, without changing historical targets."""

import hashlib
import re

from extractive import summarize


def _text(value):
    return isinstance(value, str) and bool(value.strip())


def validate_cases(cases):
    """Require 50 two-fact notes and 100 supported/unsupported question pairs."""
    if not isinstance(cases, dict) or not {"documents", "questions"} <= cases.keys():
        raise ValueError("Expected a set of cases")
    docs, rows = cases["documents"], cases["questions"]
    if not isinstance(docs, dict) or len(docs) != 50 or not isinstance(rows, list) or len(rows) != 200:
        raise ValueError("Expected 50 documents and 200 questions")
    questions, sentences, ids = set(), set(), set()
    for i, row in enumerate(rows):
        label, size = ("unsupported", 2) if i % 2 else ("positive", 5)
        if not isinstance(row, list) or len(row) != size or row[0] != label or not _text(row[1]):
            raise ValueError(f"Invalid {label} row at {i}")
        question = " ".join(row[1].casefold().split())
        if question in questions:
            raise ValueError(f"Repeated question at {i}")
        questions.add(question)
        if label == "unsupported":
            continue
        doc, page, quote = row[2:]
        if not _text(doc) or type(page) is not int or page != 1 or not _text(quote):
            raise ValueError(f"Invalid gold citation at {i}")
        if (
            quote != quote.strip()
            or not quote.endswith((".", "!", "?"))
            or re.search(r"[.!?]\s", quote)
            or quote in sentences
        ):
            raise ValueError(f"Expected a distinct complete sentence at {i}")
        sentences.add(quote)
        if i % 4 == 2:
            light = rows[i - 2]
            if doc in ids or light[2] != doc or docs.get(doc) != [light[4] + " " + quote]:
                raise ValueError(f"Gold sentences do not match a unique document at {i}")
            ids.add(doc)


def evaluate(cases, ask_many):
    """Shuffle by question text alone and restore fixture order for scoring."""
    validate_cases(cases)
    questions = [row[1] for row in cases["questions"]]
    order = sorted(range(len(questions)), key=lambda i: hashlib.sha256(questions[i].encode()).digest())
    predictions = ask_many([questions[i] for i in order])
    responses = [None] * len(questions)
    try:
        for i, response in zip(order, predictions, strict=True):
            if not isinstance(response["sources"], list):
                raise TypeError(f"Expected a source list at {i}")
            responses[i] = response
        # The original scorer checks citation text, page, numbered answer and empty
        # abstentions. Only a singleton citation equal to the full gold earns credit.
        return summarize(cases, responses)
    except (KeyError, TypeError) as error:
        raise ValueError("Malformed response or unknown source") from error


def _validate_report(report):
    if not isinstance(report, dict) or set(report) != {"exact", "incorrect", "unsupported", "indirect"}:
        raise ValueError("Expected an extractive report")
    seen = set()
    for key in ("exact", "incorrect", "unsupported"):
        if not isinstance(report[key], list) or len(report[key]) > 100:
            raise ValueError(f"Expected a list of {key} indices")
        for i in report[key]:
            if type(i) is not int or not 0 <= i < 200 or i % 2 != int(key == "unsupported") or i in seen:
                raise ValueError(f"Invalid or duplicate {key} index")
            seen.add(i)
    indirect = sum(i % 4 == 2 for i in report["exact"])
    if type(report["indirect"]) is not int or report["indirect"] != indirect:
        raise ValueError("Inconsistent indirect count")


def round_totals(reports):
    """Count three named set reports and enforce both observed rates on this round."""
    if not isinstance(reports, dict) or len(reports) != 3 or not all(map(_text, reports)):
        raise ValueError("Expected three named sets")
    counts = {"exact": 0, "incorrect": 0, "unsupported": 0, "indirect": 0}
    for report in reports.values():
        _validate_report(report)
        for key in ("exact", "incorrect", "unsupported"):
            counts[key] += len(report[key])
        counts["indirect"] += report["indirect"]
    return dict(per_class=300, **counts, target_met=counts["exact"] >= 270 and counts["unsupported"] < 3)


def consistency(rounds):
    """Require all three rounds to pass, validating even rounds after a failure."""
    if not isinstance(rounds, dict) or len(rounds) != 3 or not all(map(_text, rounds)):
        raise ValueError("Expected three named rounds")
    results = [round_totals(reports) for reports in rounds.values()]
    if len({name for reports in rounds.values() for name in reports}) != 9:
        raise ValueError("Repeated set across rounds")
    return all(result["target_met"] for result in results)
