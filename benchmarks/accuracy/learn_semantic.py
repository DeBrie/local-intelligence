"""Fit the sentence support model on the fixed historical English examples.

Run offline with NumPy, rustc and the same PARITY, LI_MINILM, LI_RERANKER
and ORT_DYLIB_PATH as review_passages.py. The default prints Rust weights to
stdout. Use --check to compare against the repository without writing it.

The target is an exact match for the top hit's document, page and sentence.
All unsupported questions and all incorrect highlights are negatives. The
reviewer's existing score and recommendation are never training inputs.
Rows without a review, complete deletion probes or an English feature vector
do not train the model. A leave-one-suite-out sweep informs the review cutoff.
Those suites informed feature design, so this is a development metric.
"""
import argparse
import json
import os
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np

import evaluate

HERE = Path(__file__).resolve().parent
# Fixed prior examples, intentionally independent of future review fixtures.
TRAIN_SUITES = (
    "indirect", "conversational", "narrative", "qa-confirmation", "sealed",
    "round-f", "round-g", "round-e", "round-d", "round-c", "round-b",
    "round-a", "development", "independent", "evaluation", "strict",
)


def examples(suite):
    if suite == "strict":
        groups = {"strict": json.loads((HERE / "strict/cases.json").read_text())}
    else:
        groups = json.loads((HERE / "holdout" / suite / "documents.json").read_text())
    models = dict(modelPath=os.environ["LI_MINILM"], rerankerPath=os.environ["LI_RERANKER"])
    with evaluate.sdk(1) as call, tempfile.TemporaryDirectory() as tmp:
        for index, (name, cases) in enumerate(groups.items()):
            path = str(Path(tmp) / f"{index}.sqlite")
            for doc, pages in cases["documents"].items():
                call(op="document.ingest", databasePath=path, id=doc, reviewedPages=pages,
                     hybrid={"modelPath": models["modelPath"]})
            for _, question, *gold in cases["questions"]:
                hits = call(op="rag.retrieve", databasePath=path, question=question,
                            limit=3, minSimilarity=0, hybrid=models, reviewSentences=True)
                yield [suite, name, question, gold, hits]


def collect(directory):
    def run(suite):
        rows = list(examples(suite))
        (directory / (suite + ".json")).write_text(json.dumps(rows))
        print(suite, len(rows), file=sys.stderr, flush=True)

    with ThreadPoolExecutor(max_workers=2) as pool:
        list(pool.map(run, TRAIN_SUITES))


def contrasts(rows, probes, directory):
    """Score a deletion against the exact sentence with the same pair model."""
    models = dict(modelPath=os.environ["LI_MINILM"], rerankerPath=os.environ["LI_RERANKER"])

    def run(suite):
        output = {}
        with evaluate.sdk(1) as call, tempfile.TemporaryDirectory() as tmp:
            db = str(Path(tmp) / "sentence.sqlite")
            for (key, _, question, quote, _), variants in zip(rows, probes, strict=True):
                if key != suite:
                    continue
                call(op="rag.index", databasePath=db, id="one", text=quote,
                     hybrid={"modelPath": models["modelPath"]})
                scores = {}
                for probe in variants:
                    hits = call(op="rag.retrieve", databasePath=db, question=probe,
                                limit=1, minSimilarity=0, hybrid=models)
                    if hits:
                        if hits[0]["text"] != quote:
                            raise ValueError("Truncated sentence")
                        scores[probe] = hits[0]["rerankScore"]
                output[question] = scores
        return output

    with ThreadPoolExecutor(max_workers=2) as pool:
        outputs = dict(zip(TRAIN_SUITES, pool.map(run, TRAIN_SUITES), strict=True))
    for (suite, _, q, _, _), variants in zip(rows, probes, strict=True):
        values = outputs[suite][q]
        if not all(probe in values for probe in variants):
            yield None
        else:
            yield " ".join(str(values[probe]) for probe in variants)


def load(directory):
    rows = []
    for suite in TRAIN_SUITES:
        for _, _, q, gold, hits in json.loads((directory / (suite + ".json")).read_text()):
            if not hits:
                continue
            top = hits[0]
            quote = top["review"]["quote"]
            ok = [top["id"], top["metadata"]["page"], quote] == gold
            scores = [str(v) for hit in hits[:3] for v in
                      (hit["rerankScore"], hit["review"]["score"], hit["similarity"])]
            # WordPiece tokenization and feature extraction both split on whitespace.
            spaces = {9: " ", 13: " ", 10: " "}
            rows.append((suite, ok, q.translate(spaces), quote.translate(spaces), scores))
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "features"
        subprocess.run(["rustc", "--edition=2021", str(HERE / "learn_semantic_features.rs"),
                        "-o", str(path)], check=True)
        raw = "".join(f"{q}\t{a}\n" for _, _, q, a, _ in rows)
        result = subprocess.run([str(path), "--probes"], input=raw, text=True,
                                capture_output=True, check=True)
        probes = [line.split("\t") if line else [] for line in result.stdout.splitlines()]
        active = [(row, z) for row, z in zip(rows, contrasts(rows, probes, directory), strict=True)
                  if z is not None]
        data = "".join("\t".join((q, a, z, *s)) + "\n" for (_, _, q, a, s), z in active)
        result = subprocess.run([str(path)], input=data, text=True, capture_output=True, check=True)
    for (row, _), line in zip(active, result.stdout.splitlines(), strict=True):
        values = json.loads(line)
        if values is not None:
            allowed, features = values
            yield (row[0], row[1], allowed, features)


def fit(x, y, penalty=0.2):
    """L2 logistic regression with Newton updates and regularized intercept."""
    w = np.zeros(x.shape[1])
    for _ in range(25):
        p = 1 / (1 + np.exp(-x @ w))
        gradient = x.T @ (p - y) + penalty * w
        if max(abs(gradient)) < 1e-8:
            return w
        curvature = x.T @ (x * (p * (1 - p))[:, None])
        w -= np.linalg.solve(curvature + np.eye(len(w)) * penalty, gradient)
    raise ValueError("Fit failed to converge")


def learn(directory):
    rows = list(load(directory))
    x = np.asarray([[1, *r[3]] for r in rows])
    y = np.asarray([float(r[1]) for r in rows])
    suites = np.asarray([r[0] for r in rows])
    allowed = np.asarray([r[2] for r in rows])
    held_out = np.zeros(len(rows))
    for suite in TRAIN_SUITES:
        train = suites != suite
        w = fit(x[train], y[train])
        held_out[~train] = 1 / (1 + np.exp(-x[~train] @ w))
    print(f"Training rows: {len(rows)}", file=sys.stderr)
    for cutoff in [0.8, 0.85, 0.875, 0.9, 0.925, 0.95]:
        selected = allowed & (held_out >= cutoff)
        print(f"held out by suite, cutoff {cutoff}, "
              f"correct {int(y[selected].sum())}/{selected.sum()}", file=sys.stderr)
    w = fit(x, y)
    lines = [
        "// Generated by benchmarks/accuracy/learn_semantic.py. Local review ranking only.",
        f"pub(super) const BIAS: f64 = {w[0]:.8f};",
        "pub(super) const WEIGHTS: [f64; super::features::WIDTH] = [",
        *(f"    {v:.8f}," for v in w[1:]),
        "];",
        "pub(super) const CUTOFF: f64 = 0.9;",
    ]
    return "\n".join(lines) + "\n"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true",
                        help="Compare the fitted coefficients with the checked-in model")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as temp:
        collect(Path(temp))
        weights = learn(Path(temp))
    if args.check:
        path = HERE.parents[1] / "rust/sdk/src/hybrid/semantic/weights.rs"
        if weights != path.read_text():
            raise SystemExit("Weights changed. Verify model files, data and runtime versions.")
    else:
        sys.stdout.write(weights)
