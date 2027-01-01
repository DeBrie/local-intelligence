"""Optimistic accuracy limits from the six development collections, without inference."""

import csv
import json
import math
from itertools import combinations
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


def development():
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


if __name__ == "__main__":
    data = development()
    print("Maximum exact at 0 through 5 unsupported", limits(data, DOMAINS, 5))
    for triple in combinations(DOMAINS, 3):
        print(*triple, "maximum exact at ≤2 unsupported", limits(data, triple, 2)[-1])
