"""Optimistic accuracy limits from the six development collections, without inference."""

import csv
import json
import math
from collections import Counter
from fractions import Fraction
from itertools import combinations, combinations_with_replacement
from pathlib import Path

ROOT = Path(__file__).parent / "holdout"
DOMAINS = ("business", "finance", "makers", "operations", "public", "rental")


def ceilings(positive, negative, budget):
    """Most positives an increasing decision rule could accept at each error budget.

    Each accepted positive forces acceptance of every unsupported point with
    at least as much support on every axis. Enumerate unions of these forced
    sets, pruning over-budget unions. For each feasible union we can accept
    all positives whose forced sets are contained in it. The upward closure
    of those positives realizes that count, including ties.
    """
    if budget < 0:
        raise ValueError("Negative error budget")
    masks = []
    for p in positive:
        mask = 0
        for i, n in enumerate(negative):
            if all(a <= b for a, b in zip(p, n, strict=True)):
                mask |= 1 << i
        masks.append(mask)
    unions = {0}
    for mask in sorted(set(masks)):
        if mask.bit_count() <= budget:
            unions.update({u | mask for u in unions if (u | mask).bit_count() <= budget})
    counts = [0] * (budget + 1)
    for u in unions:
        hits = sum(m & ~u == 0 for m in masks)
        for limit in range(u.bit_count(), budget + 1):
            counts[limit] = max(counts[limit], hits)
    return counts


def development(*, additional=False):
    """Recover labels from the original fixtures using zero-based question indices."""
    questions = {}
    for domain in DOMAINS:
        family = "verification" if domain in ("business", "operations") else "extractive"
        path = ROOT / family / domain / "documents.json"
        questions[domain] = json.loads(path.read_text())["natural"]["questions"]
    rows = {}
    with (ROOT / "consistent" / "development.csv").open(newline="") as stream:
        for record in csv.DictReader(stream):
            domain = record["domain"]
            i = int(record["question"])
            if not 0 <= i < len(questions[domain]) or (domain, i) in rows:
                raise ValueError("Invalid or repeated question")
            label = questions[domain][i][0]
            accepted = label == "positive"
            support = float(record["support"])
            reader = float(record["reader"])
            if not math.isfinite(reader) or not math.isfinite(support) or support <= -2:
                raise ValueError("Invalid first-stage scores")
            if support >= 4.5:
                if not accepted or record["premise"]:
                    raise ValueError("Unexpected automatic decision")
                scores = None
            else:
                premise = float(record["premise"])
                if not math.isfinite(premise):
                    raise ValueError("Invalid premise margin")
                scores = (reader, support, premise)
                if additional:
                    scores += (
                        -float(record["risk"]),
                        -float(record["peak"]),
                        float(record["probe"]),
                        float(record["comparison"]),
                    )
                    if not all(map(math.isfinite, scores)):
                        raise ValueError("Invalid additional verification scores")
            rows[domain, i] = (accepted, scores)
    return rows


def limits(rows, domains, budget):
    positives, negatives = [], []
    automatic = 0
    for (domain, _), (positive, scores) in rows.items():
        if domain not in domains:
            continue
        if scores is None:
            automatic += 1
        else:
            (positives if positive else negatives).append(scores)
    return [automatic + n for n in ceilings(positives, negatives, budget)]


def _dominates(a, b, point):
    """Does b + t*(a-b) >= point hold on every axis for some 0 <= t <= 1?"""
    lower, ld, upper, ud = 0, 1, 1, 1  # interval [lower/ld, upper/ud]
    for x, y, z in zip(a, b, point, strict=True):
        if z > x and z > y:
            return False
        if z > y and (z - y) * ld > lower * (x - y):
            lower, ld = z - y, x - y
        if z > x and (y - z) * ud < upper * (y - x):
            upper, ud = y - z, y - x
    return lower * ud <= upper * ld


def affine_bound(rows, domains):
    """Upper bound for monotone affine thresholds at two unsupported answers.

    If an average of two rejected negatives dominates an average of two
    positives, at least one of the positives must be rejected. Coincident
    endpoints allow a single example to witness a necessary rejection.
    All arithmetic after reading the stored binary64 values is exact.
    """
    data = [row for (domain, _), row in rows.items() if domain in domains]
    total = sum(positive for positive, _ in data)
    points = [(positive, tuple(map(Fraction, p))) for positive, p in data if p is not None]
    scale = math.lcm(*(v.denominator for _, p in points for v in p))
    classes = [[], []]
    for positive, p in points:
        classes[int(not positive)].append(tuple(int(scale * v) for v in p))

    # Restrict the search for witnesses. All omitted positives count as successes.
    def rank(p):
        return sum(x * w for x, w in zip(p, (6, 20, 20, 15, 30, 30, 6), strict=True))

    pos = sorted(classes[0], key=rank)[:55]
    neg = sorted(classes[1], key=rank)[-6:]
    if len(neg) <= 2:
        return total
    neg = [tuple(8 * v for v in p) for p in neg]
    edges = {}
    for i, j in combinations_with_replacement(range(len(pos)), 2):
        mixes = [tuple(k * x + (8 - k) * y for x, y in zip(pos[i], pos[j], strict=True)) for k in range(1, 8)]
        for a, b in combinations_with_replacement(range(len(neg)), 2):
            if any(_dominates(neg[a], neg[b], p) for p in mixes):
                edges.setdefault((i, j), []).append((a, b))

    # At most two selected negatives can pass. Cover smaller sets by adding extras.
    best = 0
    for allowed in combinations(range(len(neg)), 2):
        valid = [
            (i, j)
            for (i, j), witnesses in edges.items()
            if any(a not in allowed and b not in allowed for a, b in witnesses)
        ]
        used = {i for i, j in valid if i == j}
        pairs = [(i, j) for i, j in valid if i not in used and j not in used]
        degree = Counter(i for pair in pairs for i in pair)
        misses = len(used)
        for i, j in sorted(pairs, key=lambda pair: degree[pair[0]] + degree[pair[1]]):
            if i not in used and j not in used:
                used.update((i, j))
                misses += 1
        best = max(best, total - misses)
    return best


if __name__ == "__main__":
    data = development()
    print("Maximum exact at 0 through 5 unsupported", limits(data, DOMAINS, 5))
    extended = development(additional=True)
    print("Maximum exact with all seven signals", limits(extended, DOMAINS, 5))
    for triple in combinations(DOMAINS, 3):
        print(*triple, "maximum exact at ≤2 unsupported", limits(data, triple, 2)[-1])
    for third in ("makers", "operations"):
        domains = ("finance", third, "rental")
        print(*domains, "seven-signal affine bound at ≤2 unsupported", affine_bound(extended, domains))
