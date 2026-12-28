"""Measure optional local passage retrieval separately from answer support."""
import argparse
from collections import Counter
import json
import os
from pathlib import Path
import tempfile

import evaluate
from holdout_review import HERE


def review(cases, call, models):
    results = Counter()
    with tempfile.TemporaryDirectory() as temp:
        db = str(Path(temp) / "review.sqlite")
        for doc, pages in cases["documents"].items():
            call(op="document.ingest", databasePath=db, id=doc, reviewedPages=pages,
                 hybrid={"modelPath": models["modelPath"]})
        for label, question, *gold in cases["questions"]:
            hits = call(op="rag.retrieve", databasePath=db, question=question,
                        limit=3, minSimilarity=0, hybrid=models)
            if label != "positive":
                results["unanswerable"] += 1
                results["unanswerable_with_hit"] += int(bool(hits))
                results["unanswerable_nonnegative_top_logit"] += int(
                    bool(hits) and hits[0]["rerankScore"] >= 0)
                continue
            doc, page, quote = gold
            valid = [hit["id"] == doc and hit["metadata"]["page"] == page
                     and quote in hit["text"] for hit in hits]
            results["answerable"] += 1
            results["top_one_contains_gold"] += int(any(valid[:1]))
            results["top_three_contain_gold"] += int(any(valid))
            results["correct_top_nonnegative_logit"] += int(
                any(valid[:1]) and hits[0]["rerankScore"] >= 0)
    return dict(results)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--suite", choices=["round-f", "round-g"], default="round-g")
    args = parser.parse_args()
    folder = HERE / args.suite
    groups = json.loads((folder / "documents.json").read_text(encoding="utf-8"))
    cases = groups["paraphrase" if args.suite == "round-f" else "paraphrased"]
    models = dict(modelPath=os.environ["LI_MINILM"], rerankerPath=os.environ["LI_RERANKER"])
    with evaluate.sdk(1) as call:
        results = review(cases, call, models)
    print(json.dumps(results, indent=2, sort_keys=True))
    if args.check and results != json.loads((folder / "retrieval.json").read_text(encoding="utf-8")):
        raise SystemExit("Changed retrieval results in the paraphrase group.")


if __name__ == "__main__":
    main()
