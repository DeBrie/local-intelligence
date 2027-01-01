import unittest
from itertools import combinations, product

from verification_bounds import DOMAINS, ceilings, development, limits


class VerificationBoundsTest(unittest.TestCase):
    def test_ties_and_shared_errors(self):
        positive = [(1, 0), (0, 1), (2, 0), (1, 0)]
        self.assertEqual(ceilings(positive, [(1, 0), (1, 1)], 2), [1, 2, 4])
        self.assertEqual(ceilings(positive, [], 0), [4])
        self.assertEqual(ceilings([], [(0, 0)], 1), [0, 0])
        with self.assertRaises(ValueError):
            ceilings(positive, [(1,)], 0)

    def test_against_every_increasing_rule_on_small_grid(self):
        points = list(product(range(3), repeat=2))
        positives = points[::2]
        negatives = points[1::2]
        expected = [0] * (len(negatives) + 1)
        for bits in product([0, 1], repeat=len(points)):
            chosen = dict(zip(points, bits))
            if any(chosen[x, y] > chosen[i, j] for x, y in points for i, j in points if x <= i and y <= j):
                continue
            for budget in range(sum(bits[1::2]), len(expected)):
                expected[budget] = max(expected[budget], sum(bits[::2]))
        self.assertEqual(ceilings(positives, negatives, len(negatives)), expected)

    def test_cached_ceiling_is_below_two_disjoint_rounds(self):
        rows = development()
        self.assertEqual(len(rows), 658)
        self.assertEqual(sum(scores is None for _, scores in rows.values()), 133)
        self.assertEqual(sum(not positive for positive, _ in rows.values()), 76)
        self.assertEqual(limits(rows, DOMAINS, 5), [400, 477, 505, 514, 522, 544])
        triples = {g: limits(rows, g, 2)[2] for g in combinations(DOMAINS, 3)}
        self.assertEqual(sum(v >= 270 for v in triples.values()), 9)
        self.assertEqual(max(v for g, v in triples.items() if "rental" in g), 267)
