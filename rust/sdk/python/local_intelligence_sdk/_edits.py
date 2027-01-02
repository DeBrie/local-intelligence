"""Experimental token-level checks for substitutions in questions about reviewed notes."""

import math

from ._contextual import _CUTOFF, _PREMISE, _PROMPT, _SUFFIX, ContextualIndex

_WIDTH = 4096
_COLUMNS = 4


def pack(weights, bias):
    """Store four token classifiers and their intercepts, without executable objects."""
    import numpy as np

    matrix = np.vstack([weights[:, :_COLUMNS], bias[:_COLUMNS]]).astype("<f8")
    if matrix.shape != (_WIDTH + 1, _COLUMNS) or not np.isfinite(matrix).all():
        raise ValueError("Invalid edit coefficients")
    return matrix.tobytes()


def _load(path):
    import numpy as np

    size = (_WIDTH + 1) * _COLUMNS * 8
    with path.open("rb") as stream:
        raw = stream.read(size + 1)
    if len(raw) != size:
        raise ValueError("Unexpected edit classifier size")
    matrix = np.frombuffer(raw, dtype="<f8").reshape(-1, _COLUMNS)
    if not np.isfinite(matrix).all():
        raise ValueError("Invalid edit coefficients")
    return matrix[:-1], matrix[-1]


def activations(verifier, pairs):
    """Read the actual question tokens after block 24 and vote after the final block."""
    import mlx.core as mx
    import numpy as np
    from mlx_lm.models.base import create_attention_mask, create_ssm_mask

    rows = [verifier.tokens(f" {s}\nQuestion: {q}" + _SUFFIX) for q, s in pairs]
    suffix = verifier.tokens(_SUFFIX)
    ids = [verifier.tokens(" " + q) for q, _ in pairs]
    positions = []
    for i, (row, group) in enumerate(zip(rows, ids)):
        end = len(row) - len(suffix)
        start = end - len(group)
        if not group or start < 0 or row[start:] != group + suffix:
            raise ValueError("Unexpected question token boundary")
        positions.extend((i, j) for j in range(start, end))

    inputs, cache = verifier._inputs(rows, _PROMPT)
    model = verifier.lm.model
    hidden = model.embed_tokens(inputs)
    if len(model.layers) != 32 or hidden.shape[-1] != _WIDTH:
        raise ValueError("Unexpected verifier architecture")
    attention = create_attention_mask(hidden, cache[model.fa_idx])
    recurrent = create_ssm_mask(hidden, cache[model.ssm_idx])
    for i, (layer, state) in enumerate(zip(model.layers, cache, strict=True)):
        hidden = layer(hidden, mask=recurrent if layer.is_linear else attention, cache=state)
        if i == 23:
            a, b = zip(*positions)
            tokens = hidden[mx.array(a), mx.array(b)].astype(mx.float16)
    last = model.norm(hidden[mx.arange(len(rows)), mx.array([len(row) - 1 for row in rows])])
    logits = verifier.lm.lm_head(last)[:, verifier.choices].astype(mx.float32)
    scores = logits[:, 0] - logits[:, 1]
    mx.eval(tokens, scores)
    return scores.tolist(), ids, np.split(np.array(tokens), np.cumsum(list(map(len, ids)))[:-1])


def _signals(states, classifier):
    import numpy as np

    weights, bias = classifier
    x = states.astype(np.float32)
    x /= np.sqrt(np.einsum("ij,ij->i", x, x)[:, None] / x.shape[1] + 1e-8)
    z = x @ weights + bias
    # The next two tokens may reveal a mismatch before it becomes obvious
    # in the whole prefix. Align the delayed predictions with their token.
    n = len(z)
    if n < 2:
        # A one-token question has no baseline for a relative edit score.
        return math.inf, math.inf
    i = np.arange(n)
    local = (z[:, 0] + z[np.minimum(i + 1, n - 1), 1] + z[np.minimum(i + 2, n - 1), 2]) / 3
    risk = float(local.max() + z[:, 3].max())
    peak = float(z[:, 0].max() - z[:, 0].mean())
    return risk, peak


def _decision(reader, support, premise, risk, peak):
    """Return a margin relative to the existing acceptance threshold."""
    if not all(map(math.isfinite, (reader, support, premise, risk, peak))):
        return -math.inf
    if support <= -2 or (premise < -1 and risk > 3.70):
        return -math.inf
    margin = _original(reader, support, premise)
    return max(margin, 2.86 - peak) if support > 0 and premise >= -4 else margin


def _original(reader, support, premise):
    margin = support + 0.6 * premise + 0.04 * reader - _CUTOFF
    if support > 0:
        margin = max(margin, ContextualIndex._extend(reader, support, premise) - _CUTOFF)
    return margin


def _review(margin, reader, support, premise, risk):
    if not math.isfinite(margin):
        return False
    if margin > 0:
        # Revisit a positive decision when the premise and token checks both object.
        return premise < -1 and risk > 0 and _original(reader, support, premise) > 0
    return risk <= 3.70 and premise >= -2 and (support > 0 or reader > 0)


class EditIndex(ContextualIndex):
    def __init__(self, path, sources):
        self.classifier = _load(path / "roberta-base-squad2" / "edits-v1.f64")
        super().__init__(path, sources)
        from ._comparison import Comparison

        self.comparison = Comparison(self.verifier)

    def _forward(self, pairs, prompt):
        scores, _, tokens = activations(self.verifier, pairs)
        return [(s, *_signals(h, self.classifier)) for s, h in zip(scores, tokens, strict=True)]

    def _scores(self, pairs, margins):
        forward = self._batches(pairs, self._forward, _PROMPT)
        results = [-math.inf] * len(pairs)
        disputed = []
        # Low-precision kernels can round differently when neighbouring rows
        # change shape. Recompute borderline votes alone, once.
        retry = set()
        for i, (support, risk, peak) in enumerate(forward):
            if not all(map(math.isfinite, (support, risk, peak))):
                continue
            if len(pairs) > 1 and (abs(support - 4.5) <= 0.125 or abs(support + 2) <= 0.125):
                retry.add(i)
            if support >= 4.5:
                results[i] = support
            elif support > -2:
                disputed.append(i)
        subset = [pairs[i] for i in disputed]
        reverse = self._batches(subset, self.verifier.score, _PREMISE)
        review = []
        for i, premise in zip(disputed, reverse, strict=True):
            support, risk, peak = forward[i]
            margin = _decision(margins[i], support, premise, risk, peak)
            results[i] = _CUTOFF + margin
            if (
                len(pairs) > 1
                and math.isfinite(premise)
                and (
                    abs(margin) < 0.20
                    or (abs(support) <= 0.125 and peak < 3)
                    or (risk > 3.60 and abs(premise + 1) <= 0.125)
                    or (premise < -1 and abs(risk - 3.70) < 0.10)
                )
            ):
                retry.add(i)
            if i not in retry and _review(margin, margins[i], support, premise, risk):
                review.append(i)
        for start in range(0, len(review), 8):
            group = review[start : start + 8]
            votes = self.comparison.score([pairs[i] for i in group])
            for i, vote in zip(group, votes, strict=True):
                # To keep a challenged approval the vote must also cover the
                # size of the suspected edit. A declined candidate needs a
                # positive comparison to qualify for a new answer.
                if not math.isfinite(vote):
                    results[i] = -math.inf
                elif results[i] > _CUTOFF:
                    if vote < forward[i][2]:
                        results[i] = -math.inf
                elif vote > 0:
                    results[i] = _CUTOFF + vote
        for i in sorted(retry):
            (results[i],) = self._scores([pairs[i]], [margins[i]])
        return results
