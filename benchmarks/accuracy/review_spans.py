"""Audit extractive hints independently of strict answers. Never credit a span as an answer."""
import argparse
from collections import Counter
import json
import math
from pathlib import Path
import tempfile

import evaluate
from model_review import FRESH, QUESTIONS_ONLY, ROOT
from review_passages import verify_review


def verify_span(hit):
    review = hit["review"]
    span = review["span"]
    start, end = span["startIndex"], span["endIndex"]
    if (review.get("recommended") is not True or not math.isfinite(span["margin"])
            or span["margin"] < 9 or not review["startIndex"] <= start < end <= review["endIndex"]):
        raise ValueError("Invalid span or missing recommendation")
    units = hit["text"].encode("utf-16-le")
    if units[2*start:2*end].decode("utf-16-le") != span["text"]:
        raise ValueError("Span is not verbatim")


def audit(cases, call, reader):
    models = dict(modelPath=str(evaluate.MODELS["minilm"]), rerankerPath=str(evaluate.MODELS["ms-marco"]))
    counts = Counter()
    with tempfile.TemporaryDirectory() as tmp:
        db = str(Path(tmp) / "notes.sqlite")
        for doc, pages in cases["documents"].items():
            call(op="document.ingest", databasePath=db, id=doc, reviewedPages=pages,
                 hybrid={"modelPath": models["modelPath"]})
        for label, question, *gold in cases["questions"]:
            hits = call(op="rag.retrieve", databasePath=db, question=question, limit=3,
                        minSimilarity=0, hybrid=models, reviewSentences=True, reviewModelPath=str(reader))
            counts[label] += 1
            for hit in hits:
                verify_review(hit, cases["documents"])
            if any("span" in hit["review"] for hit in hits[1:]):
                raise ValueError("Unexpected lower-ranked span")
            if not hits or "span" not in hits[0]["review"]:
                continue
            hit = hits[0]
            verify_span(hit)
            if label != "positive":
                counts["unsupported_span"] += 1
            elif [hit["id"], hit["metadata"]["page"], hit["review"]["quote"]] == gold:
                counts["span_in_gold_sentence"] += 1
            else:
                counts["span_in_wrong_sentence"] += 1
    return counts


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reader", type=Path)
    args = parser.parse_args()
    evaluate.verify(args.reader / "model_quantized.onnx",
                    "a59cc2b740b9ad10299e3280bc9e7ef325a3fa98b9e39f1d9a8ebfb9d2384083")
    evaluate.verify(args.reader / "vocab.txt",
                    "07eced375cec144d27c900241f3e339478dec958f92fddbc551f295c992038a3")
    results = {}
    with evaluate.sdk() as call:
        for name in FRESH + QUESTIONS_ONLY:
            cases, = json.loads((ROOT / name / "documents.json").read_text()).values()
            results[name] = audit(cases, call, args.reader)
    print(json.dumps(results, indent=2, sort_keys=True))
