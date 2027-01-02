"""Model-free tests for the page-aware extractive profile."""

import math
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

import numpy as np
from local_intelligence_sdk._contextual import _PREMISE, _PROMPT, ContextualIndex
from local_intelligence_sdk.documents import ReviewedDocument
from local_intelligence_sdk.evidence import _TooLong
from local_intelligence_sdk.extractive import ExtractiveIndex, _ask, _init, _sentences


class ContextualTest(unittest.TestCase):
    def setUp(self):
        self.index = object.__new__(ContextualIndex)
        self.index.extended = False
        self.index.reader = Mock()
        self.index.verifier = Mock()

    def test_public_index_routes_to_one_worker_and_preserves_input_order(self):
        for profile in ("contextual", "extended", "edits"):
            with (
                self.subTest(profile=profile),
                patch("local_intelligence_sdk.extractive.ProcessPoolExecutor") as pool,
            ):
                tasks = pool.return_value.submit
                tasks.side_effect = lambda fn, *args: Mock(
                    result=Mock(return_value=args[0] if fn is _ask else None)
                )
                questions = [f"Q{i}?" for i in range(129)]
                with ExtractiveIndex(
                    Path("."), {"x": ReviewedDocument(("First.",))}, profile=profile
                ) as index:
                    self.assertEqual(index.ask_many(questions), questions)
                    self.assertEqual(index.ask("One?"), "One?")
                    self.assertEqual(index.ask_many([]), [])
                    with self.assertRaises(TypeError):
                        index.ask_many("text")
                    with self.assertRaises(TypeError):
                        index.ask_many([None])
                tasks.assert_any_call(_init, Path.cwd(), [("x", 1, "First.")], True, profile)
                self.assertEqual(
                    [len(c.args[1]) for c in tasks.call_args_list if c.args[0] is _ask], [64, 64, 1, 1]
                )
                pool.return_value.shutdown.assert_called_once_with()

    def test_requires_valid_profile_and_approved_sources(self):
        for kwargs in (
            {"profile": "unknown"},
            {"profile": "contextual", "check_premise": False},
            {"profile": "extended", "check_premise": False},
            {"profile": "edits", "check_premise": False},
        ):
            with self.assertRaisesRegex(ValueError, "profile"):
                ExtractiveIndex(Path("."), {"x": ReviewedDocument(("First.",))}, **kwargs)
        with self.assertRaises(TypeError):
            ExtractiveIndex(Path("."), {"x": "Private sentence."}, profile="contextual")

    def test_page_context_excludes_masks_and_unencodable_sentences(self):
        encoder = Mock()
        encoder.vector.side_effect = [
            np.array([1.0, 0.0]),
            _TooLong(),
            np.array([0.0, 1.0]),
            np.array([1.0, 0.0]),
            _TooLong(),
            np.array([1.0, 0.0]),
        ]
        docs = {"x": ReviewedDocument(("First. [MASK]. Long. Second.", "Third."))}
        self.index._index(encoder, list(_sentences(docs)))
        self.assertEqual(
            [x.args[0] for x in encoder.vector.call_args_list],
            ["First.", "Long.", "Second.", "Third.", "First. Second.", "Third."],
        )
        np.testing.assert_array_equal(self.index.vectors, self.index.pages)
        self.assertEqual(self.index.words, [{"first", "second"}, {"first", "second"}, {"third"}])

    def test_rank_with_page_context_and_normalized_word_overlap(self):
        self.index.encoder = Mock()
        self.index.encoder.vector.side_effect = [np.array([1.0, 0.0]), _TooLong()]
        self.index.sources = [("a", 1, "A."), ("b", 2, "B.")]
        self.index.vectors = np.array([[1.0, 0.0], [0.8, 0.6]])
        self.index.pages = np.array([[0.0, 1.0], [1.0, 0.0]])
        self.index.words = [{"a"}, {"b"}]
        self.assertEqual(self.index._retrieve("B?"), [(("b", 2, "B."), 37.0), (("a", 1, "A."), 30.0)])
        self.assertEqual(self.index._retrieve("long"), [])

    def test_reader_rejects_nonfinite_and_distant_evidence(self):
        index = self.index
        index._retrieve = Mock(return_value=[(("doc", 1, c + "."), 10) for c in "ABCDE"])
        index.reader.score.return_value = [math.inf, 5, math.nan, -4, -12]
        self.assertEqual(list(index._rerank(["[MASK]", "Q?", ""])), [(1, 5, ("doc", 1, "B."))])
        index._retrieve.assert_called_once_with("Q?")

    def test_ineligible_sentences_do_not_crowd_out_valid_one(self):
        index = self.index
        index._retrieve = Mock(
            return_value=[(("doc", 1, c + "."), prior) for c, prior in zip("ABC", [43, 42, 30])]
        )
        index.reader.score.return_value = [-11, -11, 0]
        self.assertEqual(list(index._rerank(["Q?"])), [(0, 0, ("doc", 1, "C."))])

    def test_truncated_output_cannot_shift_votes(self):
        index = self.index
        index._retrieve = Mock(return_value=[(("doc", 1, "A."), 20)])
        index.reader.score.return_value = []
        with self.assertRaisesRegex(ValueError, "reader"):
            index.answer(["Q?"])
        index.reader.score.return_value = [12]
        index.verifier.score.return_value = []
        with self.assertRaisesRegex(ValueError, "verifier"):
            index.answer(["Q?"])

    def test_verifier_can_prefer_second_candidate_and_abstain(self):
        index = self.index
        index._rerank = Mock(
            return_value=[
                (0, 8, ("a", 1, "Near.")),
                (0, 6, ("a", 2, "Correct.")),
                (1, 10, ("b", 2, "Wrong.")),
                (2, 8, ("c", 1, "Other.")),
            ]
        )
        by_text = {"Near.": 0.5, "Correct.": 6.0, "Wrong.": -6.0, "Other.": math.inf}
        index.verifier.score.side_effect = lambda pairs, prompt: [
            by_text[s] if prompt == _PROMPT else -7 for q, s in pairs
        ]
        results = index.answer(["Where?", "When?", "Why?"])
        self.assertEqual(results[0]["answer"], "[1] Correct.")
        self.assertEqual(results[0]["sources"][0]["metadata"]["page"], 2)
        self.assertEqual([r["status"] for r in results[1:]], ["no_match"] * 2)
        index.verifier.score.assert_called_with([("Where?", "Near.")], _PREMISE)

    def test_verifier_batch_order(self):
        questions = [("Q" * n, str(i)) for i, n in enumerate([8, 1, 7, 3, 10, 5, 4, 12, 2, 9])]

        def echo(pairs, prompt):
            self.assertLessEqual(len(pairs), 8)
            return [int(s) for q, s in pairs]

        self.assertEqual(self.index._batches(questions, echo, _PROMPT), list(range(10)))

    def test_uncertain_votes_are_checked_and_nonfinite_votes_abstain(self):
        index = self.index
        index.verifier.score.side_effect = [[2.0, 2.0, -2.0, 4.5], [math.nan, -math.inf]]
        results = index._scores([("Q?", "A.")] * 4, [10] * 4)
        self.assertFalse(any(math.isfinite(x) for x in results[:3]))
        self.assertTrue(math.isfinite(results[3]))
        self.assertEqual(len(index.verifier.score.call_args.args[0]), 2)

    def test_extended_limit_only_applies_to_the_additional_rule(self):
        self.index.extended = True
        self.index.verifier.score.side_effect = [[4.4], [-5.0]]
        (score,) = self.index._scores([("Q?", "A.")], [8])
        self.assertAlmostEqual(score, 1.72)

    def test_extended_review_penalizes_objections_and_skips_nonfinite_scores(self):
        index = self.index
        pairs = [("Q?", "A.")] * 5
        margins = [8] * 5

        def score(extended):
            index.extended = extended
            index.verifier.score.side_effect = [
                [1.25, 1.25, 1.25, 1.25, 0.25],
                [-1.5, -4, math.nan, 1.0, -1.0],
            ]
            return [x > 1.07 for x in index._scores(pairs, margins)]

        self.assertEqual(score(False), [False, False, False, True, False])
        self.assertEqual(score(True), [True, False, False, True, False])

    def test_empty_shortlist_never_invokes_large_model(self):
        index = self.index
        index._rerank = Mock(return_value=[])
        self.assertEqual(index.answer([""])[0]["status"], "no_match")
        index.verifier.score.assert_not_called()


if __name__ == "__main__":
    unittest.main()
