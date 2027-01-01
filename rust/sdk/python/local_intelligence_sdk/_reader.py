"""MLX implementation of the pinned deepset RoBERTa SQuAD2 reader with local LoRA."""

import hashlib

import mlx.core as mx
from mlx import nn
from tokenizers import Tokenizer


def load_reader(path):
    for name, digest in [
        ("model.safetensors", "ac5db66fdcfecb400345d09787b71009d60805ef9883451071669cf951b5e2c7"),
        ("tokenizer.json", "2bb1a22cfbe25b8e5a232b7fc4d7fc5073923b45724a5f813b00811bb6620f66"),
    ]:
        if hashlib.sha256((path / name).read_bytes()).hexdigest() != digest:
            raise ValueError(f"Unexpected checkpoint {path / name}")
    t = Tokenizer.from_file(str(path / "tokenizer.json"))
    w = {k: v.astype(mx.float16) for k, v in mx.load(str(path / "model.safetensors")).items()}
    mx.eval(w)
    return t, w


def encode(t, q, s):
    seq = t.encode(q, s)
    return seq.ids, [int(i == 1) for i in seq.sequence_ids]


def batch(rows):
    L = max(len(x) for x, _ in rows)
    return mx.array([ids + [1] * (L - len(ids)) for ids, _ in rows]), mx.array(
        [ctx + [0] * (L - len(ctx)) for _, ctx in rows]
    )


def forward(w, p, ids, ctx, training=False):
    """Compute log mass on context starts and ends relative to no answer.

    The pinned RoBERTa reader uses 12 layers, 12 heads of width 64, and
    positions starting at 2. Only the added query and value projections train.
    """
    b, l = ids.shape

    def norm(x, k):
        return mx.fast.layer_norm(x, w[k + ".weight"], w[k + ".bias"], 1e-5)

    def dense(x, k):
        v = x @ w[k + ".weight"].T + w[k + ".bias"]
        if k + ".a" in p:
            a = p[k + ".a"].astype(x.dtype)
            z = p[k + ".b"].astype(x.dtype)
            if training:
                x = x * mx.random.bernoulli(0.94, x.shape).astype(x.dtype) / 0.94
            v = v + ((x @ a) @ z) * 2.0
        return v

    E = "roberta.embeddings."
    x = norm(
        w[E + "word_embeddings.weight"][ids]
        + w[E + "position_embeddings.weight"][None, 2 : 2 + l]
        + w[E + "token_type_embeddings.weight"][0],
        E + "LayerNorm",
    )
    mask = mx.where(ids[:, None, None, :] == 1, -10000.0, 0.0).astype(x.dtype)
    for i in range(12):
        k = f"roberta.encoder.layer.{i}."
        q, h, v = [
            dense(x, k + "attention.self." + n).reshape(b, l, 12, 64).transpose(0, 2, 1, 3)
            for n in ("query", "key", "value")
        ]
        a = (
            mx.fast.scaled_dot_product_attention(q, h, v, scale=0.125, mask=mask)
            .transpose(0, 2, 1, 3)
            .reshape(b, l, 768)
        )
        x = norm(x + dense(a, k + "attention.output.dense"), k + "attention.output.LayerNorm")
        x = norm(
            x + dense(nn.gelu(dense(x, k + "intermediate.dense")), k + "output.dense"), k + "output.LayerNorm"
        )
    z = dense(x, "qa_outputs").astype(mx.float32)
    return (mx.logsumexp(mx.where(ctx[:, :, None] > 0, z, -10000.0), axis=1) - z[:, 0, :]).sum(axis=1)


class Reader:
    def __init__(self, path):
        self.tokenizer, self.weights = load_reader(path)
        adapter = path / "adapter.safetensors"
        if hashlib.sha256(adapter.read_bytes()).hexdigest() != (
            "1c4f82302809db861dcadb4f25862e0c3998a1f0e97cefc84fd51b07b0443230"
        ):
            raise ValueError("Adapter differs from the evaluated reader")
        self.adapter = mx.load(str(adapter))

    def score(self, pairs):
        rows = [encode(self.tokenizer, q, s) for q, s in pairs]
        # Never truncate a long question or its evidence.
        valid = [i for i, (ids, ctx) in enumerate(rows) if len(ids) <= 512 and any(ctx)]
        out = [float("-inf")] * len(rows)
        if valid:
            scores = forward(self.weights, self.adapter, *batch([rows[i] for i in valid])).tolist()
            for i, v in zip(valid, scores):
                out[i] = v
        return out
