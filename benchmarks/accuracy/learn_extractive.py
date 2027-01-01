"""Fit a lightweight answerability adapter on earlier, synthetic development sets only."""

import argparse
import json
import re
from pathlib import Path

import mlx.core as mx
import mlx.optimizers as optim
import numpy as np
from local_intelligence_sdk._reader import batch, encode, forward, load_reader


def params(first, rank=8):
    """Start with zero adapter output, then learn both low-rank factors."""
    p = {}
    for i in range(first, 12):
        for name in ("query", "value"):
            k = f"roberta.encoder.layer.{i}.attention.self.{name}"
            p[k + ".a"] = mx.random.normal((768, rank)) * 0.025
            p[k + ".b"] = mx.zeros((rank, 768))
    return p


def training_rows(models, tokenizer, rng):
    from local_intelligence_sdk.evidence import _Model
    from local_intelligence_sdk.extractive import _ENCODER

    encoder = _Model(models / _ENCODER)
    data = []
    for family, names in (
        ("paraphrases", list("abcdefghijklmn")),
        (
            "semantics",
            ["general", "methods", "mixed", "natural", "p", "q", "r", "s", "scope", "t", "u", "v", "w"],
        ),
    ):
        for name in names:
            path = Path(__file__).parent / "holdout" / family / name / "documents.json"
            (cases,) = json.loads(path.read_text(encoding="utf-8")).values()
            sources = [
                [doc, page, s]
                for doc, pages in cases["documents"].items()
                for page, text in enumerate(pages, 1)
                for s in re.split(r"(?<=[.!?])\s+", text.strip())
                if s
            ]
            mat = np.stack([encoder.vector(s) for _, _, s in sources])
            for _, q, *g in cases["questions"]:
                distractor = bool(g) and rng.random() < 0.08
                if not g or distractor:
                    similarity = mat @ encoder.vector(q)
                    nearest = next(
                        sources[i] for i in np.argsort(-similarity, kind="stable") if sources[i] != g
                    )
                data.append((encode(tokenizer, q, (g or nearest)[-1]), int(bool(g))))
                if distractor:
                    data.append((encode(tokenizer, q, nearest[-1]), 0))
    if len(data) != 5144:
        raise ValueError("Unexpected training size")
    return data


def train(models):
    mx.random.seed(123)
    rng = np.random.default_rng(123)
    path = models / "roberta-base-squad2"
    if (path / "adapter.safetensors").exists():
        raise FileExistsError("Use a fresh directory to train an adapter")
    t, w = load_reader(path)
    data = training_rows(models, t, rng)
    p = params(3)
    opt = optim.AdamW(learning_rate=3e-4)

    def loss(p, ids, ctx, y):
        logits = forward(w, p, ids, ctx, training=True) * 0.42
        return mx.mean(mx.logaddexp(logits, 0.0) - y * logits)

    grad = mx.value_and_grad(loss)
    B = 32
    for epoch in range(1, 5):
        rng.shuffle(data)
        for i in range(0, len(data) - B + 1, B):
            rows = data[i : i + B]
            inputs = batch([r[0] for r in rows])
            y = mx.array([r[1] for r in rows])
            opt.learning_rate = (
                0.00032 * min(1, (i / B + 1) / 15 if epoch == 1 else 1) * (1 - (epoch - 1) * 0.18)
            )
            value, gradients = grad(p, *inputs, y)
            p = opt.apply_gradients(gradients, p)
            mx.eval(p, opt.state, value)

        print("Finished epoch", epoch, flush=True)
    mx.save_safetensors(str(path / "adapter.safetensors"), p)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("models", type=Path)
    train(parser.parse_args().models)
