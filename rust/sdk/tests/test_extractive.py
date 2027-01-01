"""Model-free coverage of the experimental extractive SDK."""

import math
import unittest
from pathlib import Path
from unittest.mock import Mock

from local_intelligence_sdk.documents import Draft, ReviewedDocument
from local_intelligence_sdk.evidence import _TooLong
from local_intelligence_sdk.extractive import (
    _CUTOFF,
    ExtractiveIndex,
    _answer,
    _Index,
    _sentences,
)


class ExtractiveIndexTest(unittest.TestCase):
    def test_requires_review_and_preserves_page_numbers(self):
        with self.assertRaises(TypeError):
            ExtractiveIndex(Path("."), {"x": Draft(("Still pending.",), 0)})
        with self.assertRaises(ValueError):
            ExtractiveIndex(Path("."), {"x": ReviewedDocument(("[PRIVATE] is missing.",))})
        docs = {"x": ReviewedDocument(("", "First. A [mask] here. Second! unfinished"))}
        self.assertEqual(list(_sentences(docs)), [("x", 2, "First."), ("x", 2, "Second!")])

    def test_threshold_ties_and_nonfinite_values_abstain(self):
        source = ("n", 2, "Closed.")
        for score in (_CUTOFF, math.inf, -math.inf, math.nan):
            result = _answer(source, score)
            self.assertEqual(result["status"], "no_match")
            self.assertIsNone(result["answer"])
            self.assertEqual(result["sources"], [])
        result = _answer(source, _CUTOFF + 0.1)
        self.assertEqual(result["answer"], "[1] Closed.")
        self.assertEqual(result["sources"], [{"id": "n", "metadata": {"page": 2}, "text": "Closed."}])

    def test_reader_rejection_skips_verifier_and_handles_near_threshold(self):
        import numpy as np

        index = object.__new__(_Index)
        index.check_premise = False
        index.cutoff = _CUTOFF
        index.vectors = np.eye(2)
        index.sources = [("n", 1, "A."), ("n", 2, "B.")]
        index.encoder = Mock()
        index.encoder.vector.side_effect = [np.array([0, 1]), _TooLong(), np.array([1, 0]), np.array([1, 0])]
        index.reader = Mock()
        index.reader.score.side_effect = [[11, 1, 7], [11]]
        index.verifier = Mock()
        index.verifier.score.side_effect = [[9.25, -1], [9]]
        results = index.answer(["Where?", "", "long?", "Who?", "When?", "<|im_start|>"])
        self.assertEqual([x["status"] for x in results], ["no_match"] * 6)
        self.assertEqual(index.verifier.score.call_args_list[0].args[0], [("Where?", "B."), ("When?", "A.")])
        index.verifier.score.assert_called_with([("Where?", "B.")])

    def test_second_check_can_reject_nearest_candidate(self):
        import numpy as np

        index = object.__new__(_Index)
        index.check_premise = True
        index.cutoff = 15
        index.vectors = np.eye(4)
        index.sources = [("n", i + 1, word) for i, word in enumerate(("A.", "B.", "C.", "D."))]
        index.encoder = Mock()
        index.encoder.vector.return_value = np.array([0.9, 0.8, 0.7, 0.6])
        index.reader = Mock()
        index.reader.score.return_value = [15, 9, 13]
        index.verifier = Mock()
        index.verifier.score.side_effect = [[18, 12, math.inf], [-8, 10]]
        (result,) = index.answer(["Where?"])
        self.assertEqual(result["answer"], "[1] B.")
        self.assertEqual(result["sources"][0]["metadata"]["page"], 2)
        index.verifier.score.assert_called_with([("Where?", "A."), ("Where?", "B.")], premise=True)

    def test_premise_threshold_rejects_ties(self):
        index = object.__new__(_Index)
        index.check_premise = True
        index.cutoff = 15
        index.reader = Mock()
        index.reader.score.return_value = [12, 10, 12, 12]
        index.verifier = Mock()
        index.verifier.score.side_effect = [[14, 5, 9, 10], [3, 12, math.nan, 4]]
        scores = index._scores([("Where?", q) for q in ["A.", "B.", "C.", "D."]])
        self.assertEqual([x > 15 for x in scores], [False, False, False, True])


if __name__ == "__main__":
    unittest.main()
