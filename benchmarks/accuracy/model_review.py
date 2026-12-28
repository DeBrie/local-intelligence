"""Evaluate local learned models on examples outside both training runs."""
import argparse
from collections import Counter
import hashlib
import json
import math
import os
from pathlib import Path
import tempfile

import evaluate
from holdout_review import HERE, masking
from review_passages import verify_review
from strict.strict_qa import measure

ROOT = HERE / "models"
PREVIOUS = ("independent", "transfer", "confirmation")
FRESH = ("fresh-one", "fresh-two", "fresh-three", "confirmation-blind")
SUITES = PREVIOUS + FRESH
QUESTIONS_ONLY = ("qa-control", "qa-blind")


def check_document(call, model, **options):
    """Exercise the same opt-in model on a UTF-16 text, a file and the stored passage."""
    text = "🌱 I work as a violin teacher. Classes start next week."
    opts = dict(modelRoot=str(evaluate.PII_ROOT), piiEntityModelPath=str(model),
                piiProtection="standard", **options)
    spans = call(op="pii", text=text, minConfidence=1.0, **opts)
    data = text.encode("utf-16-le")
    if not any(row["source"] == "model" and
               data[2*row["startIndex"]:2*row["endIndex"]].decode("utf-16-le") == "violin teacher"
               for row in spans):
        raise ValueError("Expected a private occupation at the original UTF-16 offsets")
    masked = call(op="pii.redact", text=text, **opts)["redactedText"]
    if "teacher" in masked or "Classes" not in masked:
        raise ValueError("Unexpected occupation mask")
    with tempfile.TemporaryDirectory() as temp:
        db = str(Path(temp) / "document.sqlite")
        note = Path(temp) / "note.txt"
        note.write_text(text, encoding="utf-8")
        source = dict(filePath=str(note), redactPII=True, **opts)
        if call(op="document.extract", **source)["pages"] != [masked]:
            raise ValueError("Text and document masking differ")
        call(op="document.ingest", databasePath=db, id="note", **source)
        hits = call(op="rag.retrieve", databasePath=db, question="Classes")
        if len(hits) != 1 or hits[0]["text"] != masked:
            raise ValueError("Stored passage differs from the masked page")


def privacy(folder, model):
    examples = json.loads((folder / "masking.json").read_text(encoding="utf-8"))
    with model.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    with evaluate.sdk(1) as call:
        check_document(call, model)

        def augmented(**request):
            return call(**request, piiEntityModelPath=str(model))

        def sensitive(**request):
            return augmented(**request, piiEntityMode="highRecall")

        report = dict(entity_model_sha256=digest, enhanced=masking(call, examples, "enhanced"))
        previous = report["enhanced"]
        variants = [("combined", augmented)]
        if folder.name in FRESH:
            check_document(call, model, piiEntityMode="highRecall")
            variants.append(("high_recall", sensitive))
        for mode, run in variants:
            results = report[mode] = masking(run, examples, "enhanced")
            for key, original in previous.items():
                updated = results[key]
                if (updated["fully_masked"] < original["fully_masked"]
                        or updated["exposed_units"] > original["exposed_units"]
                        or not set(updated["rows_with_misses"]) <= set(original["rows_with_misses"])):
                    raise ValueError("Learned protection lost baseline coverage")
            previous = results
    return report


def support_label(hits):
    if not hits:
        return False
    review = hits[0]["review"]
    if "supportScore" not in review and "recommended" not in review:
        return False
    if (type(review.get("recommended")) is not bool
            or type(review.get("supportScore")) not in (float, int)
            or not 0 <= review["supportScore"] <= 1
            or not math.isfinite(review["supportScore"])):
        raise ValueError("Invalid support estimate")
    return review["recommended"]


def questions(cases, call, models):
    strict = measure(evaluate.DRIVER, **cases)
    citations = strict["citations"]
    if (citations["total"] != citations["matches_gold"]
            or citations["total"] != citations["verbatim_at_source"]
            or any(row["error"] != "missed" for row in strict["errors"])):
        raise ValueError("Unexpected strict answer or invalid citation")
    missed = {item["question"] for item in strict["errors"] if item["error"] == "missed"}
    counts = Counter()
    with tempfile.TemporaryDirectory() as tmp:
        db = str(Path(tmp) / "docs.sqlite")
        for doc, pages in cases["documents"].items():
            call(op="document.ingest", databasePath=db, id=doc, reviewedPages=pages,
                 hybrid={"modelPath": models["modelPath"]})
        for label, question, *gold in cases["questions"]:
            hits = call(op="rag.retrieve", databasePath=db, question=question, limit=3,
                        minSimilarity=0, hybrid=models, reviewSentences=True)
            for hit in hits:
                verify_review(hit, cases["documents"])
            recommended = support_label(hits)
            if label != "positive":
                counts["unsupported"] += 1
                counts["unsupported_with_hit"] += int(bool(hits))
                counts["unsupported_recommended"] += int(recommended)
                continue
            doc, page, sentence = gold
            valid = [h["id"] == doc and h["metadata"]["page"] == page
                     and sentence in h["text"] for h in hits]
            exact = bool(hits and valid[0] and hits[0]["review"]["quote"] == sentence)
            counts["answerable"] += 1
            counts["exact_first_highlight"] += int(exact)
            counts["top_three_contain_gold"] += int(any(valid))
            counts["correct_recommendations"] += int(exact and recommended)
            counts["incorrect_recommendations"] += int(not exact and recommended)
            counts["correct_after_strict_abstention"] += int(
                exact and recommended and question in missed)
    return dict(strict=strict["groups"], search=counts)


def semantic(folder):
    examples = json.loads((folder / "documents.json").read_text(encoding="utf-8"))
    models = dict(modelPath=os.environ["LI_MINILM"], rerankerPath=os.environ["LI_RERANKER"])
    with evaluate.sdk(1) as call:
        return {name: questions(cases, call, models) for name, cases in examples.items()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("task", choices=("privacy", "semantic"))
    parser.add_argument("--suite", choices=SUITES + QUESTIONS_ONLY, required=True)
    parser.add_argument("--entity-model", type=Path, default=os.getenv("LI_ENTITY_MODEL"))
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    folder = ROOT / args.suite
    if args.task == "privacy":
        if args.suite in QUESTIONS_ONLY:
            parser.error("This set contains questions only")
        if args.entity_model is None:
            parser.error("Provide --entity-model or set LI_ENTITY_MODEL")
        for path, _, digest in evaluate.assets("pii"):
            if path.name != "pii.parquet":
                evaluate.verify(path, digest)
        report = privacy(folder, args.entity_model)
    else:
        for path, _, digest in evaluate.assets("retrieval"):
            if path.parent in evaluate.MODELS.values():
                evaluate.verify(path, digest)
        report = semantic(folder)
    print(json.dumps(report, indent=2, sort_keys=True))
    saved = folder / f"{args.task}.json"
    if args.check and report != json.loads(saved.read_text(encoding="utf-8")):
        raise SystemExit(f"Changed results for {args.suite} {args.task}")


if __name__ == "__main__":
    main()
