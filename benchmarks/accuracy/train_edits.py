"""Fit independent token classifiers on paired questions from the training domains."""

from collections import deque
from difflib import SequenceMatcher
from tempfile import TemporaryFile

import numpy as np

HEADS = ("edit", "lag", "recent", "prefix")


def _targets(lengths, ids):
    """Align each supported question with its rewrite, only during training."""
    labels = np.zeros((len(ids), len(HEADS)), dtype=np.float32)
    weights = np.ones_like(labels)
    ends = lengths.cumsum()
    start = 0
    for mid, stop in ends.reshape(-1, 2):
        rewrite = labels[mid:stop]
        alignment = SequenceMatcher(None, ids[start:mid].tolist(), ids[mid:stop].tolist(), autojunk=False)
        for kind, _, _, i, j in alignment.get_opcodes():
            if kind == "equal":
                continue
            rewrite[i:, 3] = 1
            if kind == "delete":
                # Only the prefix changed. There is no new token to label.
                continue
            rewrite[i:j, 0] = 1
            rewrite[i + 1 : j + 1, 1] = 1
            rewrite[i : j + 2, 2] = 1
        # Long rewrites provide weaker evidence for any individual edited token.
        weights[mid:stop, :3] *= min(1.0, 3.0 / max(1, rewrite[:, 0].sum()))
        start = stop
    weights *= 1 + labels * np.array([4, 4, 2, 1])
    return labels, weights


def _prepare(batches):
    # Stream each domain to disk to avoid retaining the original states while
    # constructing the contiguous float32 matrix used by the optimizer.
    targets = []
    with TemporaryFile() as spool:
        for lengths, ids, tokens in batches:
            if (
                lengths.ndim != 1
                or not len(lengths)
                or len(lengths) % 2
                or (lengths <= 0).any()
                or ids.shape != (lengths.sum(),)
            ):
                raise ValueError("Expected pairs of nonempty questions matching the token IDs")
            if tokens.ndim != 2 or tokens.shape[0] != len(ids) or not np.isfinite(tokens).all():
                raise ValueError("Expected one finite hidden state per token")
            if not targets:
                width = tokens.shape[1]
                sums = np.zeros(width)
                squares = np.zeros(width)
            elif tokens.shape[1] != width:
                raise ValueError("Inconsistent hidden state width")
            targets.append(_targets(lengths, ids))
            rows = tokens.astype(np.float32)
            # Match the per-token RMS normalization used at inference.
            rows /= np.sqrt(np.einsum("ij,ij->i", rows, rows)[:, None] / width + 1e-8)
            sums += rows.sum(0, dtype=float)
            squares += np.einsum("ij,ij->j", rows, rows, dtype=float)
            rows.tofile(spool)
        if not targets:
            raise ValueError("No edit training batches")
        spool.seek(0)
        features = np.fromfile(spool, dtype=np.float32).reshape(-1, width)
    total = len(features)
    center = (sums / total).astype(np.float32)
    scale = np.sqrt(np.maximum(0.01, squares / total - center**2)).astype(np.float32)
    features -= center
    features /= scale
    labels, weights = map(np.concatenate, zip(*targets))
    return features, labels, weights, center, scale


def _dot(a, b):
    """One inner product per classifier."""
    return (a * b).sum(0)


def _direction(gradient, history):
    """Apply the L-BFGS two-loop recursion independently to each column."""
    direction = -gradient
    alphas = []
    for step, change, rho in reversed(history):
        alpha = rho * _dot(step, direction)
        alphas.append(alpha)
        direction -= change * alpha
    if history:
        step, change, _ = history[-1]
        direction *= np.maximum(1e-5, _dot(step, change) / np.maximum(1e-24, _dot(change, change)))
    for (step, change, rho), alpha in zip(history, reversed(alphas)):
        direction += step * (alpha - rho * _dot(change, direction))
    return direction


def _solve(features, labels, weights):
    """Fit L2 logistic regressions with separate backtracking line searches."""
    mass = weights.sum(0)
    if (mass <= 0).any():
        raise ValueError("An edit classifier has no training examples")
    weights = weights / mass
    rate = (weights * labels).sum(0)
    if ((rate <= 0) | (rate >= 1)).any():
        raise ValueError("Each edit classifier needs positive and negative examples")

    # The last coefficient is the unpenalized intercept, rescaled for convergence.
    bias_scale = 3.0
    coef = np.zeros((features.shape[1] + 1, labels.shape[1]))
    coef[-1] = np.log(rate / (1 - rate))
    logits = np.broadcast_to(coef[-1].copy(), labels.shape)
    coef[-1] /= bias_scale
    penalty = np.full((len(coef), 1), 0.05)
    penalty[-1] = 0

    def objective(z, c):
        return _dot(np.logaddexp(0.0, z) - labels * z, weights) + 0.5 * _dot(c * penalty, c)

    value = objective(logits, coef)
    history = deque(maxlen=10)
    previous = None
    for _ in range(40):
        probability = 1 / (1 + np.exp(-np.clip(logits, -50, 50)))
        residual = (probability - labels) * weights
        gradient = np.vstack((features.T @ residual.astype(np.float32), residual.sum(0) * bias_scale))
        gradient += penalty * coef
        if previous is not None:
            old_coef, old_gradient = previous
            step = coef - old_coef
            change = gradient - old_gradient
            history.append((step, change, 1 / np.maximum(1e-24, _dot(step, change))))
        previous = coef, gradient

        direction = _direction(gradient, history)
        delta = features @ direction[:-1].astype(np.float32) + direction[-1] * bias_scale
        eta = np.ones(labels.shape[1])
        slope = _dot(direction, gradient)
        for _ in range(25):
            trial = objective(logits + delta * eta, coef + direction * eta)
            rejected = trial > value + 0.0001 * eta * slope + 1e-12
            if not rejected.any():
                break
            eta[rejected] *= 0.5
        coef = coef + direction * eta
        logits = logits + delta * eta
        value = objective(logits, coef)
    coef[-1] *= bias_scale
    return coef


def fit(batches):
    """Return weights and bias in HEADS order for RMS-normalized token states.

    Each domain supplies question lengths, concatenated token IDs and their float16
    hidden states in matching order. Each supported question precedes its rewrite.
    """
    features, labels, weights, center, scale = _prepare(batches)
    coef = _solve(features, labels, weights)
    # Fold training-set standardization into the affine transform.
    weights = coef[:-1] / scale[:, None]
    return weights, coef[-1] - center @ weights


# Retired domains in the training order. Never discover new holdouts at runtime.
_DOMAINS = (
    "verification/services",
    "extractive/transport",
    "consistent/forestry",
    "consistent/hospitality",
    "extractive/offices",
    "consistent/garden",
    "consistent/conservation",
    "consistent/arts",
    "consistent/housing",
    "consistent/clinic",
    "consistent/markets",
    "consistent/sports",
    "extractive/media",
    "extractive/events",
    "consistent/campus",
    "consistent/workshops",
    "extractive/culture",
    "consistent/archives",
    "consistent/rail",
    "consistent/harbor",
    "consistent/library",
    "extractive/catering",
    "consistent/utilities",
    "extractive/logistics",
    "extractive/environment",
    "consistent/theatre",
    "consistent/insurance",
)


def _training_batches(verifier, holdout):
    import json

    from local_intelligence_sdk._contextual import _SUFFIX
    from local_intelligence_sdk._edits import activations

    def prompt_length(pair):
        question, evidence = pair
        return len(verifier.tokens(f" {evidence}\nQuestion: {question}" + _SUFFIX))

    for domain in _DOMAINS:
        path = holdout / domain / "documents.json"
        (cases,) = json.loads(path.read_text(encoding="utf-8")).values()
        rows = cases["questions"]
        if [row[0] for row in rows] != ["positive", "unsupported"] * 100:
            raise ValueError(f"Expected 100 paired questions in {path}")
        # Both questions see the positive example's evidence.
        pairs = [(row[1], rows[i - i % 2][4]) for i, row in enumerate(rows)]
        order = sorted(range(len(pairs)), key=lambda i: prompt_length(pairs[i]))
        ids, states = [None] * len(pairs), [None] * len(pairs)
        for start in range(0, len(order), 12):
            indices = order[start : start + 12]
            _, tokens, hidden = activations(verifier, [pairs[i] for i in indices])
            # Restore adjacent positive/unsupported rows before aligning edits.
            for j, i in enumerate(indices):
                ids[i], states[i] = tokens[j], hidden[j]
        print(domain, flush=True)
        lengths = np.array(list(map(len, ids)), dtype=np.int32)
        yield lengths, np.concatenate(ids, dtype=np.int32), np.concatenate(states)


def main():
    import argparse
    import hashlib
    from pathlib import Path

    from local_intelligence_sdk._contextual import _Verifier
    from local_intelligence_sdk._edits import pack

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("models", type=Path)
    models = parser.parse_args().models
    output = models / "roberta-base-squad2" / "edits-v1.f64"
    if output.exists():
        parser.error(f"Refusing to overwrite {output}")
    batches = _training_batches(_Verifier(models / "Qwen3.5-9B-MLX-4bit"), Path(__file__).parent / "holdout")
    weights, bias = fit(batches)
    data = pack(weights, bias)
    output.parent.mkdir(exist_ok=True)
    with output.open("xb") as file:
        file.write(data)
    print(hashlib.sha256(data).hexdigest(), output)


if __name__ == "__main__":
    main()
