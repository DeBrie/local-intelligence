import unittest

from review_spans import verify_span


class ReviewSpanTests(unittest.TestCase):
    def test_exact_utf16_substring_in_recommended_quote(self):
        span = dict(startIndex=8, endIndex=12, text="blue", margin=10.)
        review = dict(quote="Blue blue.", startIndex=3, endIndex=13, recommended=True, span=span)
        hit = dict(text="🌱 Blue blue.", review=review)
        verify_span(hit)
        for patch in [dict(margin=float("nan")), dict(margin=8), dict(text="Blue"),
                      dict(startIndex=0, endIndex=2, text="🌱")]:
            with self.assertRaises(ValueError):
                verify_span(dict(hit, review=dict(review, span=dict(span, **patch))))
        with self.assertRaises(ValueError):
            verify_span(dict(hit, review=dict(review, recommended=False)))
