"""Offline regression check of strict lexical QA using the Rust SDK JSONL driver."""
import argparse
import collections
import json
from pathlib import Path
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
DRIVER = HERE.parents[2] / "rust/target/debug/examples/parity"


def measure(driver, documents, questions):
    with tempfile.TemporaryDirectory() as temp:
        path = str(Path(temp) / "notes.sqlite")
        requests = [
            dict(op="document.ingest", databasePath=path, id=doc, reviewedPages=pages)
            for doc, pages in documents.items()
        ]
        requests.extend(
            dict(op="rag.answer", answerMode="strict", question=question, databasePath=path)
            for _, question, *_ in questions
        )
        output = subprocess.run(
            [driver], input="".join(json.dumps(r) + "\n" for r in requests),
            text=True, encoding="utf-8", stdout=subprocess.PIPE, check=True,
        ).stdout
    rows = [json.loads(line) for line in output.splitlines()]
    if len(rows) != len(requests):
        raise ValueError("Missing or unexpected SDK responses")
    for result, (doc, pages) in zip(rows, documents.items()):
        if result != {"id": doc, "pages": len(pages), "chunks": len(pages), "redactions": 0}:
            raise ValueError(f"Unexpected ingestion result for {doc}")
    return score(documents, questions, rows[len(documents):])


def score(documents, questions, responses):
    outcomes = collections.defaultdict(collections.Counter)
    reasons = collections.Counter()
    errors = []
    cited = faithful = supported = 0
    for (group, question, *gold), result in zip(questions, responses, strict=True):
        if (group == "positive") != bool(gold):
            raise ValueError(f"Missing or unexpected gold evidence for {question}")
        if gold:
            doc, page, quote = gold
            if page < 1 or quote not in documents[doc][page-1]:
                raise ValueError(f"Bad gold evidence for {question}")
        sources = result["sources"]
        reason = result["grounding"]["reason"]
        reasons[reason] += 1
        counts = outcomes[group]
        counts["cases"] += 1
        if result["status"] == "no_match":
            if sources or result["answer"] is not None or reason == "supported":
                raise ValueError("Inconsistent abstention")
            counts["abstained"] += 1
            if gold:
                errors.append({"question": question, "error": "missed", "reason": reason})
            continue
        if result["status"] != "ok" or reason != "supported" or not sources:
            raise ValueError("Inconsistent strict answer")
        lines = []
        correct = True
        for n, source in enumerate(sources, 1):
            doc, page, quote = source["id"], source["metadata"]["page"], source["text"]
            cited += 1
            pages = documents.get(doc, [])
            exact = (1 <= page <= len(pages) and source["chunk"] == page-1
                     and bool(quote) and quote in pages[page-1])
            faithful += int(exact)
            valid = exact and [doc, page, quote] == gold
            supported += int(valid)
            correct &= valid
            lines.append(f"[{n}] {quote}")
        if result["answer"] != "\n".join(lines):
            raise ValueError("Numbered answer does not match the cited text")
        if correct:
            counts["correct_answers"] += 1
        else:
            counts["unsupported_answers"] += 1
            errors.append({"question": question, "error": "unsupported", "quotes": lines})
    return {
        "documents": len(documents), "questions": len(questions), "groups": dict(outcomes),
        "citations": {"total": cited, "verbatim_at_source": faithful, "matches_gold": supported},
        "reasons": dict(reasons), "errors": errors,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--driver", type=Path, default=DRIVER)
    parser.add_argument("--check", action="store_true", help="Compare against the checked report")
    args = parser.parse_args()
    cases = json.loads((HERE / "cases.json").read_text(encoding="utf-8"))
    report = measure(args.driver, **cases)
    print(json.dumps(report, indent=2, sort_keys=True))
    if args.check and report != json.loads((HERE / "results.json").read_text(encoding="utf-8")):
        raise SystemExit("Results changed. Inspect the new evidence decisions before updating the report.")
