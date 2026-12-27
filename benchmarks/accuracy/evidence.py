"""Measure the optional reranker evidence cutoff on both SciFact index sizes."""

import collections
import json
import math
import sys
import tempfile
from pathlib import Path

import evaluate

# The sign boundary of the raw binary relevance logit. Fixed before testing.
MIN_SCORE = 0.0


def check_response(answer):
    sources = answer["sources"]
    evidence = answer["evidence"]
    best = evidence["bestRerankScore"]
    if evidence["minRerankScore"] != MIN_SCORE or (
        best is not None and not math.isfinite(best)
    ):
        raise ValueError("Invalid evidence diagnostics")
    # At limit=5 the default context budget fits five complete 240-character chunks.
    if best is None:
        reason = "no_candidates"
    elif best < MIN_SCORE:
        reason = "below_threshold"
    else:
        reason = "accepted"
    if evidence["reason"] != reason or bool(sources) != (reason == "accepted"):
        raise ValueError("Unexpected evidence decision")
    if not sources:
        if answer["status"] != "no_match" or answer["answer"] is not None:
            raise ValueError("Unexpected answer without evidence")
    else:
        logits = [s["rerankScore"] for s in sources]
        if (
            len(logits) > 5
            or any(not math.isfinite(x) or x < MIN_SCORE for x in logits)
            or logits != sorted(logits, reverse=True)
            or not math.isclose(best, logits[0], rel_tol=1e-6)
            or answer["status"] != "ok"
            or not answer["answer"]
        ):
            raise ValueError("Unexpected gated sources")
    return reason


def measure(db, call, database, size):
    ids = {
        doc
        for (doc,) in db.execute(
            "SELECT _id FROM read_parquet(?) ORDER BY _id LIMIT ?",
            [str(evaluate.DATA / "corpus.parquet"), size],
        ).fetchall()
    }
    model = {
        "modelPath": str(evaluate.MODELS["minilm"]),
        "rerankerPath": str(evaluate.MODELS["ms-marco"]),
        "minRerankScore": MIN_SCORE,
    }
    counts = collections.Counter()
    reasons = collections.Counter()
    for i, (question, labels) in enumerate(evaluate.relevance(db), 1):
        answer = call(
            op="rag.answer",
            question=question,
            limit=5,
            databasePath=str(database),
            hybrid=model,
        )
        reasons[check_response(answer)] += 1
        hits = [s["id"] for s in answer["sources"]]
        if not set(hits) <= ids:
            raise ValueError("Unexpected document ID")
        counts.update(evaluate.score(hits, labels & ids))
        if i % 25 == 0:
            print(f"{size} papers, {i} / 300 claims", file=sys.stderr)
    if counts["present"] != {1024: 91, 5183: 300}[size]:
        raise ValueError("Unexpected count of queries with indexed labels")
    return {
        "documents": len(ids),
        "queries": 300,
        "minRerankScore": MIN_SCORE,
        "decisions": dict(reasons),
        "cross_encoder": evaluate.summarize(counts),
    }


def main():
    import duckdb

    evaluate.prepare("retrieval", False)
    results = {}
    with (
        duckdb.connect(config={"threads": 1}) as db,
        tempfile.TemporaryDirectory(dir=evaluate.DATA) as temp,
        evaluate.sdk(2) as call,
    ):
        database = Path(temp) / "scifact.sqlite"
        for size in evaluate.index(db, call, database, False):
            with evaluate.sdk(1 if size == 1024 else 2) as query:
                results[f"scifact_{size}"] = measure(db, query, database, size)
    print(json.dumps(results, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
