"""Experimental dispute handling for the benchmark, using the SDK's retrieval pipeline."""

import math
import multiprocessing
from concurrent.futures import ProcessPoolExecutor

from local_intelligence_sdk._contextual import _CUTOFF, _PREMISE, _PROMPT
from local_intelligence_sdk._edits import EditIndex, _decision, _review, _signals
from local_intelligence_sdk.extractive import _sentences
from probe import FILE, predict, read, states


def _route(reader, support, premise, risk, peak, probe):
    if not all(map(math.isfinite, (reader, support, premise, risk, peak, probe))):
        return -math.inf, None
    if support <= -2 or premise < -4:
        return -math.inf, None
    # A conspicuous token change needs corroboration from either the
    # premise check or the residual probe before any recovery is allowed.
    if premise < 2 and probe < 0.5 and peak > support + 2 * (1 + probe):
        return -math.inf, None
    margin = _decision(reader, support, premise, risk, peak)
    strong = support > 0 and probe > 1 and risk <= 3.70
    if _review(margin, reader, support, premise, risk):
        if margin > 0:
            return margin, "agree" if strong else "veto"
        if probe > 1:
            # Keep the ranking contribution of a recovery small.
            return min(probe - 1, 0.1), None
        return margin, "recover"
    if margin <= 0 and support > 0 and premise < -2 and risk <= 3.70:
        if strong:
            return margin, "recover"
        if peak <= 3.5:
            return margin, "confirm"
    return margin, None


def _resolve(margin, mode, vote, peak):
    if not math.isfinite(vote):
        return -math.inf
    if mode == "agree":
        return margin if vote > 0 else -math.inf
    if mode == "veto":
        return margin if vote >= peak else -math.inf
    if mode == "confirm":
        return min(vote - peak, 0.1)
    if mode == "recover":
        return min(vote, 0.1)
    raise ValueError("Unexpected comparison route")


class DisputeIndex(EditIndex):
    def __init__(self, models, sources):
        self.probe = read(models / FILE)
        super().__init__(models, sources)

    def _forward(self, pairs, prompt):
        features, support, tokens = states(self.verifier, pairs)
        projections = predict(features, support, self.probe)
        return [
            (float(s), *_signals(h, self.classifier), float(z))
            for s, h, z in zip(support, tokens, projections, strict=True)
        ]

    def _scores(self, pairs, margins):
        forward = self._batches(pairs, self._forward, _PROMPT)
        results = [-math.inf] * len(pairs)
        disputed = []
        retry = set()
        for i, (support, risk, peak, probe) in enumerate(forward):
            if not all(map(math.isfinite, (support, risk, peak, probe))):
                continue
            if len(pairs) > 1 and (abs(support - 4.5) <= 0.125 or abs(support + 2) <= 0.125):
                retry.add(i)
            elif support >= 4.5:
                results[i] = support
            elif support > -2:
                disputed.append(i)
        subset = [pairs[i] for i in disputed]
        reverse = self._batches(subset, self.verifier.score, _PREMISE)
        review = []
        for i, premise in zip(disputed, reverse, strict=True):
            support, risk, peak, probe = forward[i]
            margin, mode = _route(margins[i], support, premise, risk, peak, probe)
            results[i] = _CUTOFF + margin
            # Re-evaluate close calls alone, without changing the cutoffs.
            if (
                len(pairs) > 1
                and math.isfinite(premise)
                and (
                    (probe < 0.55 and abs(peak - support - 2 * (1 + probe)) < 0.15)
                    or (mode is None and abs(margin) < 0.10)
                    or (mode and abs(probe - 1) < 0.05)
                    or (risk > 3.60 and abs(premise + 1) <= 0.125)
                )
            ):
                retry.add(i)
            elif mode:
                review.append((i, margin, mode))
        for start in range(0, len(review), 8):
            group = review[start : start + 8]
            votes = self.comparison.score([pairs[i] for i, _, _ in group])
            for (i, margin, mode), vote in zip(group, votes, strict=True):
                results[i] = _CUTOFF + _resolve(margin, mode, vote, forward[i][2])
        for i in sorted(retry):
            (results[i],) = self._scores([pairs[i]], [margins[i]])
        return results


def _run(models, sources, questions):
    index = DisputeIndex(models, sources)
    return [
        answer
        for start in range(0, len(questions), 64)
        for answer in index.answer(questions[start : start + 64])
    ]


def ask(models, documents, questions):
    with ProcessPoolExecutor(max_workers=1, mp_context=multiprocessing.get_context("spawn")) as pool:
        return pool.submit(_run, models, list(_sentences(documents)), questions).result()
