"""Revisit only the leading result when the span reader discarded every candidate."""

import math
import multiprocessing
from concurrent.futures import ProcessPoolExecutor

from local_intelligence_sdk._contextual import _PROMPT
from local_intelligence_sdk.extractive import _answer, _sentences, _usable

from probe_reader import DisputeIndex


def confident(support, probe, risk):
    if not all(map(math.isfinite, (support, probe, risk))):
        return False
    return support >= 4.5 or support + 2 * min(probe, 0.5) - max(risk, -1) >= 4.5


class RecoveryIndex(DisputeIndex):
    def _rerank(self, queries):
        # Keep the original ranking and batches intact. A candidate rejected
        # by verification must never get a second chance via the fallback.
        self.recovered = set()
        reached = set()
        for i, margin, source in super()._rerank(queries):
            reached.add(i)
            yield i, margin, source

        candidates = []
        for i, question in enumerate(queries):
            if i not in reached and _usable(question):
                hits = self._retrieve(question)
                if hits:
                    candidates.append((i, hits[0][0]))
        # Recheck the leading candidate to exclude nonfinite scores, skipped
        # contexts and overlong inputs even when the reader rejected every hit.
        for start in range(0, len(candidates), 32):
            group = candidates[start : start + 32]
            pairs = [(queries[i], source[2]) for i, source in group]
            for (i, source), margin in zip(group, self.reader.score(pairs), strict=True):
                if math.isfinite(margin) and margin < -10:
                    self.recovered.add(i)
                    yield i, margin, source

    def _scores(self, pairs, margins):
        # Only the trailing candidates appended above can have margin < -10.
        split = next((i for i, m in enumerate(margins) if m < -10), len(pairs))
        results = super()._scores(pairs[:split], margins[:split])
        for support, risk, peak, probe in self._batches(pairs[split:], self._forward, _PROMPT):
            valid = math.isfinite(peak) and confident(support, probe, risk)
            results.append(support if valid else -math.inf)
        return results


def _run(models, sources, questions):
    index = RecoveryIndex(models, sources)
    primary, added = [], []
    for start in range(0, len(questions), 64):
        batch = index.answer(questions[start : start + 64])
        primary.extend(batch)
        # Each recovery was the only candidate for its question. Record its
        # incremental contribution without another model run or changing scores.
        added.extend(a if i in index.recovered else _answer(None, 0) for i, a in enumerate(batch))
    return primary, added


def ask(models, documents, questions):
    with ProcessPoolExecutor(max_workers=1, mp_context=multiprocessing.get_context("spawn")) as pool:
        return pool.submit(_run, models, list(_sentences(documents)), questions).result()
