"""Check that source fidelity and answer support are counted independently."""
import unittest

from strict_qa import score


class ScoringTests(unittest.TestCase):
    def setUp(self):
        self.documents = {"guide": ["Welcome.", "The annual pass is £15."]}
        self.positive = ["positive", "What is the annual pass?", "guide", 2, "The annual pass is £15."]
        self.answer = {
            "status": "ok",
            "grounding": {"reason": "supported"},
            "sources": [{"id": "guide", "metadata": {"page": 2},
                         "text": "The annual pass is £15.", "chunk": 1}],
            "answer": "[1] The annual pass is £15.",
        }

    def test_exact_quote_for_an_unanswerable_question_is_not_supported(self):
        report = score(self.documents, [["numerical", "How much is a day pass?"]], [self.answer])
        self.assertEqual(report["citations"], {"total": 1, "verbatim_at_source": 1, "matches_gold": 0})
        self.assertEqual(report["groups"]["numerical"]["unsupported_answers"], 1)

    def test_wrong_page_loses_fidelity_even_for_the_right_text(self):
        self.answer["sources"][0]["metadata"]["page"] = 1
        report = score(self.documents, [self.positive], [self.answer])
        self.assertEqual(report["citations"]["verbatim_at_source"], 0)
        self.assertEqual(report["citations"]["matches_gold"], 0)

    def test_abstention_must_not_include_an_answer_or_sources(self):
        self.answer.update(status="no_match", grounding={"reason": "insufficient_evidence"})
        with self.assertRaises(ValueError):
            score(self.documents, [self.positive], [self.answer])

    def test_every_answer_line_must_match_its_numbered_quote(self):
        self.answer["answer"] = "[2] The annual pass is £15."
        with self.assertRaises(ValueError):
            score(self.documents, [self.positive], [self.answer])
