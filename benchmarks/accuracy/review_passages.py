"""Measure optional local passage retrieval separately from answer support."""
import argparse
from collections import Counter
import json
import math
import os
from pathlib import Path
import tempfile

import evaluate
from holdout_review import CHALLENGES, HERE


def verify_review(hit, documents):
    source = hit["text"]
    page = hit["metadata"]["page"]
    pages = documents[hit["id"]]
    if not source or not 1 <= page <= len(pages) or source not in pages[page - 1]:
        raise ValueError("Search result is not a literal passage on the cited page")
    item = hit["review"]
    start, end = item["startIndex"], item["endIndex"]
    data = source.encode("utf-16-le")
    if not 0 <= start < end <= len(data) // 2 or not math.isfinite(item["score"]):
        raise ValueError("Invalid sentence review")
    if data[2*start:2*end].decode("utf-16-le") != item["quote"]:
        raise ValueError("Highlight is not verbatim")


def review(cases, call, models, highlights=False):
    results = Counter()
    with tempfile.TemporaryDirectory() as temp:
        db = str(Path(temp) / "review.sqlite")
        for doc, pages in cases["documents"].items():
            call(op="document.ingest", databasePath=db, id=doc, reviewedPages=pages,
                 hybrid={"modelPath": models["modelPath"]})
        for label, question, *gold in cases["questions"]:
            hits = call(op="rag.retrieve", databasePath=db, question=question,
                        limit=3, minSimilarity=0, hybrid=models,
                        **({"reviewSentences": True} if highlights else {}))
            if highlights:
                for hit in hits:
                    verify_review(hit, cases["documents"])
            if label != "positive":
                results["unanswerable"] += 1
                results["unanswerable_with_hit"] += int(bool(hits))
                results["unanswerable_nonnegative_top_logit"] += int(
                    bool(hits) and hits[0]["rerankScore"] >= 0)
                continue
            doc, page, quote = gold
            valid = [hit["id"] == doc and hit["metadata"]["page"] == page
                     and quote in hit["text"] for hit in hits]
            if highlights:
                exact = [ok and hit["review"]["quote"] == quote for ok, hit in zip(valid, hits)]
                results["first_highlight_matches_gold"] += int(any(exact[:1]))
                results["any_highlight_matches_gold"] += int(any(exact))
            results["answerable"] += 1
            results["top_one_contains_gold"] += int(any(valid[:1]))
            results["top_three_contain_gold"] += int(any(valid))
            results["correct_top_nonnegative_logit"] += int(
                any(valid[:1]) and hits[0]["rerankScore"] >= 0)
    return dict(results)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--suite", choices=["round-f", "round-g", *CHALLENGES], default="round-g")
    args = parser.parse_args()
    folder = HERE / args.suite
    groups = json.loads((folder / "documents.json").read_text(encoding="utf-8"))
    models = dict(modelPath=os.environ["LI_MINILM"], rerankerPath=os.environ["LI_RERANKER"])
    with evaluate.sdk(1) as call:
        if args.suite in CHALLENGES:
            results = {name: review(cases, call, models, highlights=True)
                       for name, cases in groups.items()}
        else:
            key = "paraphrase" if args.suite == "round-f" else "paraphrased"
            results = review(groups[key], call, models)
    print(json.dumps(results, indent=2, sort_keys=True))
    if args.check and results != json.loads((folder / "retrieval.json").read_text(encoding="utf-8")):
        raise SystemExit("Changed retrieval results in the paraphrase group.")


if __name__ == "__main__":
    main()
