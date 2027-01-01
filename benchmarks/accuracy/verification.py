"""Offline experiment on sentence retrieval, question entailment and extractive QA."""

import argparse
import json
import re
import tempfile
from pathlib import Path

from strict.strict_qa import score

ROOT = Path(__file__).parent / "holdout"
CALIBRATION = ("general", "natural", "x", "y", "p", "q", "t", "scope")
BLIND = ("services", "business", "operations")


class Extractor:
    """Experimental in-memory search over short, synthetic notes. No native index mutations."""

    def __init__(self, models, documents):
        import numpy as np

        self.models = models
        self.sources = [
            [doc, number, sentence]
            for doc, pages in documents.items()
            for number, page in enumerate(pages, 1)
            for sentence in re.split(r"(?<=[.!?])\s+", page.strip())
            if sentence
        ]
        self.vectors = np.stack([models.encoder.vector(s) for _, _, s in self.sources])

    def predict(self, question):
        return self.models.rank(question, self.sources, self.vectors)


def strict(cases):
    from local_intelligence_sdk import execute

    with tempfile.TemporaryDirectory() as folder:

        def call(op, **kwargs):
            return json.loads(
                execute(json.dumps(dict(op=op, databasePath=str(Path(folder) / "notes.db"), **kwargs)))
            )

        for doc, pages in cases["documents"].items():
            result = call("document.ingest", id=doc, reviewedPages=pages)
            if result.get("id") != doc or result.get("pages") != len(pages):
                raise ValueError(f"Failed to ingest {doc}")
        responses = [call("rag.answer", answerMode="strict", question=q) for _, q, *_ in cases["questions"]]
    score(cases["documents"], cases["questions"], responses)
    return responses


def evaluate(models, path):
    (cases,) = json.loads(path.read_text(encoding="utf-8")).values()
    engine = Extractor(models, cases["documents"])
    responses = strict(cases)
    rows = []
    for (label, question, *gold), result in zip(cases["questions"], responses, strict=True):
        predicted = engine.predict(question)
        quotes = [[h["id"], h["metadata"]["page"], h["text"]] for h in result["sources"]]
        rows.append(dict(question=question, gold=gold, strict=quotes, **predicted))
    return rows


def confidence(row, weight):
    return row["rank"] + weight * row["support"]


def calibrate(rows, weight):
    """Exclude the sixth highest unsupported score and all worse scores, including ties."""
    negatives = sorted((confidence(r, weight) for r in rows if not r["gold"]), reverse=True)
    if len(negatives) != 800 or len(rows) != 1600:
        raise ValueError("Incomplete calibration set")
    return negatives[5]


def summarize(rows, thresholds):
    report = {}
    for mode in ("strict", "reader", "verified", "coverage"):
        exact, wrong, unsupported = [], [], []
        for i, row in enumerate(rows):
            quotes = row["strict"]
            if not quotes and mode != "strict" and confidence(row, int(mode != "reader")) > thresholds[mode]:
                quotes = [row["source"]]
            if quotes:
                if not row["gold"]:
                    unsupported.append(i)
                elif quotes == [row["gold"]]:
                    exact.append(i)
                else:
                    wrong.append(i)
        report[mode] = {
            "exact": exact,
            "incorrect": wrong,
            "unsupported": unsupported,
            "indirect": sum(i % 4 == 2 for i in exact),
        }
    report["top3"] = sum(row["gold"] in row["top3"] for row in rows if row["gold"])
    return report


def thresholds_for(rows):
    # Diagnostic only. Where would a 60% coverage setting land on the risk curve?
    positive = sorted((confidence(r, 1) for r in rows if r["gold"] == r["source"]), reverse=True)
    return {"reader": calibrate(rows, 0), "verified": calibrate(rows, 1), "coverage": positive[480]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("models", type=Path)
    parser.add_argument("--calibrate", action="store_true")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    from local_intelligence_sdk.evidence import _EvidenceModels

    models = _EvidenceModels(args.models)
    base = ROOT / "verification"
    if args.calibrate:
        rows = [
            r for name in CALIBRATION for r in evaluate(models, ROOT / "semantics" / name / "documents.json")
        ]
        result = thresholds_for(rows)
        path = base / "thresholds.json"
    else:
        thresholds = json.loads((base / "thresholds.json").read_text())
        result = {
            name: summarize(evaluate(models, base / name / "documents.json"), thresholds) for name in BLIND
        }
        path = base / "results.json"
    if args.check:
        if result != json.loads(path.read_text()):
            raise ValueError(f"Replay differs from {path}")
    else:
        print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
