"""Fit a ridge classifier balanced within narrow verifier margin bands."""

import argparse
import hashlib
import json
from pathlib import Path

import numpy as np
from probe import _BINS, FILE, bins, encode, normalize, predict, states
from train_edits import _DOMAINS


def _slices(blocks):
    # Reuse one buffer instead of materializing all 61,440 columns in float32.
    _, positions, layers, width = blocks[0].shape
    rows = np.empty((sum(map(len, blocks)), width), np.float32)
    for position in range(positions):
        for layer in range(layers):
            offset = 0
            for block in blocks:
                rows[offset : offset + len(block)] = block[:, position, layer]
                offset += len(block)
            yield position, layer, normalize(rows)


def _kernel(blocks):
    n = sum(map(len, blocks))
    kernel = np.zeros((n, n), np.float32)
    for _, _, rows in _slices(blocks):
        # Subtract a common reference before centering to reduce cancellation.
        rows -= rows[0].copy()
        kernel += (rows @ rows.T) / np.prod(blocks[0].shape[1:]).item()
    return kernel


def _solve(kernel, margins, target, domains):
    """Fit on four groups at a time for scaling, then refit on all domains."""
    predicted = np.zeros(len(target), np.float32)
    groups = np.unique(domains, return_inverse=True)[1] % 5
    for fold in range(6):
        train = np.flatnonzero(groups != fold)
        test = np.flatnonzero(groups == fold)
        centered = kernel[np.ix_(train, train)]
        mean = centered.mean(0)
        centered -= mean
        centered -= mean[:, None]
        centered += mean.mean()
        scale = np.diag(centered).mean()
        if not scale > 0:
            raise ValueError("Degenerate training features")
        centered /= scale
        indicators = np.eye(len(_BINS) - 1, dtype=np.float32)[bins(margins[train])]
        labels = target[train]
        rates = (indicators.T @ labels) / np.maximum(indicators.sum(0), 1.0)
        # Give equal total mass to the two classes within each nonempty mixed band.
        weight = 1 - labels * (indicators @ rates)
        centered.flat[:: len(train) + 1] += 1.0 / np.maximum(weight, 0.001)
        solution = np.linalg.solve(centered, np.column_stack([labels, indicators]))
        bias = np.linalg.solve(
            indicators.T @ solution[:, 1:] + np.eye(indicators.shape[1]) * 10,
            indicators.T @ solution[:, 0],
        )
        alpha = solution[:, 0] - solution[:, 1:] @ bias
        alpha = (alpha - alpha.mean()) / scale
        if fold < 5:
            predicted[test] = (kernel[np.ix_(test, train)] - mean) @ alpha + bias[bins(margins[test])]
    return alpha, bias, predicted.std()


def fit(batches):
    blocks, margins, target, domains = [], [], [], []
    for domain, features, scores in batches:
        if scores.shape != (200,) or features.ndim != 4 or len(features) != len(scores):
            raise ValueError("Expected 100 pairs of questions per domain")
        if not np.isfinite(scores).all():
            raise ValueError("Invalid training scores")
        mask = (scores > -2) & (scores < 4.5)
        blocks.append(features[mask])
        margins.append(scores[mask])
        target.extend(np.tile([1, -1], 100)[mask])
        domains.extend([domain] * int(mask.sum()))
    if len(set(domains)) < 5 or len(set(target)) != 2:
        raise ValueError("Expected disputes of both classes across at least five domains")
    x = np.concatenate(margins)
    kernel = _kernel(blocks)
    alpha, bias, norm = _solve(kernel, x, np.array(target, dtype=np.float32), domains)
    if not norm > 0:
        raise ValueError("Degenerate score distribution")

    # Convert the dual fit to one affine projection for local inference.
    shape = blocks[0].shape[1:]
    weights = np.empty(shape, np.float32)
    for i, j, rows in _slices(blocks):
        weights[i, j] = alpha @ rows / (np.prod(shape).item() * norm)
    center = 0.0
    for i, j, rows in _slices(blocks):
        center += rows.mean(0, dtype=np.float64) @ weights[i, j]
    model = weights, (bias / norm - center).astype(np.float32)
    fitted = np.concatenate([predict(f, m, model) for f, m in zip(blocks, margins, strict=True)])
    expected = ((kernel - kernel.mean(0)) @ alpha + bias[bins(x)]) / norm
    if not np.allclose(fitted, expected, rtol=0, atol=1e-3):
        raise ValueError("Projection failed to reproduce the training fit")
    return model


def training(verifier):
    from local_intelligence_sdk._contextual import _SUFFIX

    for domain in _DOMAINS:
        path = Path(__file__).parent / "holdout" / domain / "documents.json"
        (cases,) = json.loads(path.read_text(encoding="utf-8")).values()
        rows = cases["questions"]
        if [row[0] for row in rows] != ["positive", "unsupported"] * 100:
            raise ValueError(f"Unexpected labels in {path}")
        pairs = [(row[1], rows[i - i % 2][4]) for i, row in enumerate(rows)]

        def length(i, pairs=pairs):
            q, s = pairs[i]
            return len(verifier.tokens(f" {s}\nQuestion: {q}" + _SUFFIX))

        order = sorted(range(len(pairs)), key=length)
        features, margins = [None] * len(pairs), [None] * len(pairs)
        for start in range(0, len(order), 12):
            indices = order[start : start + 12]
            data, votes, _ = states(verifier, [pairs[i] for i in indices])
            for i, feature, score in zip(indices, data, votes, strict=True):
                features[i] = feature
                margins[i] = score
        print(domain, flush=True)
        yield Path(domain).name, np.stack(features), np.array(margins)


def main():
    from local_intelligence_sdk._contextual import _Verifier

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("models", type=Path)
    models = parser.parse_args().models
    output = models / FILE
    if output.exists():
        parser.error(f"Refusing to overwrite {output}")
    model = fit(training(_Verifier(models / "Qwen3.5-9B-MLX-4bit")))
    data = encode(model)
    with output.open("xb") as file:
        file.write(data)
    print(hashlib.sha256(data).hexdigest(), output)


if __name__ == "__main__":
    main()
