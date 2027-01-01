"""Experimental second opinion for candidates in the verifier's middle range."""

from pathlib import Path

import numpy as np

_LAYERS = (17, 21, 25, 28, 31)
_WIDTH = 4096
_SHAPE = (3, len(_LAYERS), _WIDTH)
_BINS = np.arange(-2, 4.6, 0.5)
FILE = Path("roberta-base-squad2") / "disputes-v1.f32"


def bins(x):
    return np.searchsorted(_BINS, x, side="right").clip(1, len(_BINS) - 1) - 1


def normalize(rows):
    norms = np.sqrt(np.einsum("ij,ij->i", rows, rows)[:, None] / rows.shape[1])
    if not np.isfinite(norms).all() or (norms == 0).any():
        raise ValueError("Invalid probe inputs")
    rows /= norms
    return rows


def encode(model):
    weights, bias = model
    if weights.shape != _SHAPE or bias.shape != (len(_BINS) - 1,):
        raise ValueError("Invalid probe shape")
    data = np.concatenate((weights.ravel(), bias)).astype("<f4")
    if not np.isfinite(data).all():
        raise ValueError("Invalid probe weights")
    return data.tobytes()


def read(path):
    size = int(np.prod(_SHAPE))
    length = (size + len(_BINS) - 1) * 4
    with path.open("rb") as stream:
        raw = stream.read(length + 1)
    if len(raw) != length:
        raise ValueError("Invalid probe length")
    data = np.frombuffer(raw, dtype="<f4")
    if not np.isfinite(data).all():
        raise ValueError("Invalid probe weights")
    return data[:size].reshape(_SHAPE), data[size:]


def predict(features, margin, model):
    weights, bias = model
    x = features.astype(np.float32, order="C")
    if x.shape != (len(margin), *weights.shape) or not np.isfinite(margin).all():
        raise ValueError("Invalid probe batch")
    normalize(x.reshape(-1, x.shape[-1]))
    return np.einsum("nijk,ijk->n", x, weights) + bias[bins(margin)]


def states(verifier, pairs):
    """Sample three suffix positions per layer, plus the token states used by edits."""
    import mlx.core as mx
    from local_intelligence_sdk._contextual import _PROMPT, _SUFFIX
    from mlx_lm.models.base import create_attention_mask, create_ssm_mask

    rows = [verifier.tokens(f" {s}\nQuestion: {q}" + _SUFFIX) for q, s in pairs]
    suffix = verifier.tokens(_SUFFIX)
    offsets = (0, suffix.index(verifier.tokenizer.token_to_id("<think>")), len(suffix) - 1)
    indices = mx.array([[len(row) - len(suffix) + off for off in offsets] for row in rows])
    lengths = []
    position = []
    for i, (row, (q, _)) in enumerate(zip(rows, pairs, strict=True)):
        ids = verifier.tokens(" " + q)
        end = len(row) - len(suffix)
        start = end - len(ids)
        if not ids or start < 0 or row[start:] != ids + suffix:
            raise ValueError("Unexpected question token boundary")
        lengths.append(len(ids))
        position.extend((i, j) for j in range(start, end))

    inputs, cache = verifier._inputs(rows, _PROMPT)
    model = verifier.lm.model
    hidden = model.embed_tokens(inputs)
    if len(model.layers) != _LAYERS[-1] + 1 or hidden.shape[-1] != _WIDTH:
        raise ValueError("Unexpected verifier architecture")
    attention = create_attention_mask(hidden, cache[model.fa_idx])
    recurrent = create_ssm_mask(hidden, cache[model.ssm_idx])
    features = []
    for i, (layer, state) in enumerate(zip(model.layers, cache, strict=True)):
        hidden = layer(hidden, mask=recurrent if layer.is_linear else attention, cache=state)
        if i == 23:
            a, b = zip(*position)
            tokens = hidden[mx.array(a), mx.array(b)].astype(mx.float16)
        if i in _LAYERS:
            features.append(hidden[mx.arange(len(rows))[:, None], indices])
    last = model.norm(features[-1][:, -1, :])
    logits = verifier.lm.lm_head(last)[:, verifier.choices].astype(mx.float32)
    scores = logits[:, 0] - logits[:, 1]
    stacked = mx.stack(features, axis=2).astype(mx.float16)
    mx.eval(stacked, scores, tokens)
    return np.array(stacked), np.array(scores), np.split(np.array(tokens), np.cumsum(lengths)[:-1])
