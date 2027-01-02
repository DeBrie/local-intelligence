"""CPU checks for comparison scoring without MLX or model files."""

import sys
import unittest
from types import SimpleNamespace
from unittest.mock import Mock, patch

import numpy as np
from local_intelligence_sdk._comparison import _ASSISTANT, _PREFIX, Comparison


class ComparisonTest(unittest.TestCase):
    def setUp(self):
        mx = SimpleNamespace(
            array=np.array,
            arange=np.arange,
            argmax=np.argmax,
            stack=np.stack,
            float32=np.float32,
            eval=Mock(),
        )
        modules = patch.dict(sys.modules, {"mlx": SimpleNamespace(core=mx), "mlx.core": mx})
        modules.start()
        self.addCleanup(modules.stop)

        self.v = Mock()
        self.v.lm.make_cache.return_value = [Mock(), Mock()]
        self.ids = {_PREFIX: [1, 2], "\nAnswerable:": [3, 4], " Yes": [5], " No": [6]}
        self.v.tokenizer.encode.side_effect = lambda text, add_special_tokens: SimpleNamespace(
            ids=self.ids[text]
        )
        self.v.tokenizer.get_added_tokens_decoder.return_value = {11: object()}
        self.v.tokenizer.get_vocab_size.return_value = 12
        self.v.tokenizer.decode.side_effect = lambda ids, skip_special_tokens: {
            7: " comparison",
            8: ".\n",
            9: "\r",
            10: "",
        }[ids[0]]
        self.reader = Comparison(self.v)
        self.v.lm.model.reset_mock()

    def test_batch_size(self):
        self.assertEqual(self.reader.score([]), [])
        with self.assertRaisesRegex(ValueError, "eight"):
            self.reader.score([("q", "s")] * 9)
        self.v.lm.model.assert_not_called()

    def test_label_must_be_one_token(self):
        self.ids[" Yes"] = [5, 6]
        with self.assertRaisesRegex(ValueError, "single-token"):
            Comparison(self.v)

    def test_each_vote_uses_its_own_final_label_token(self):
        # Predict 7 until each stop point. Include control, invalid and empty
        # tokens and an overlong line, which must be clipped at 24 tokens.
        stop_at = [4, 0, 1, 3, 2, 23, 24, 50]
        stops = [8, 9, 10, 11, 12, 8, 8, 8]
        pairs = [(str(i), "sentence") for i in range(len(stops))]
        for i, (q, s) in enumerate(pairs):
            self.ids[f" {s}\nQuestion: {q}" + _ASSISTANT] = [1] * (i + 1) + [2]

        steps = []

        def model(ids, cache):
            self.assertEqual(cache, [layer.merge.return_value for layer in self.reader.prefix])
            if ids.shape[1] == 1:
                steps.append(ids[:, 0].tolist())
            # Each hidden state contains its last input token and decode step.
            return np.stack([ids, np.full_like(ids, len(steps))], axis=-1)

        def head(hidden):
            logits = np.zeros((len(hidden), 13))
            for i, (token, step) in enumerate(hidden):
                if step == 0:
                    self.assertEqual(token, 2)  # Last real input, before padding.
                if token == 4:
                    logits[i, 5:7] = [step * 0.5, 3]
                else:
                    logits[i, 7 if step < stop_at[i] else stops[i]] = 10
            return logits

        self.v.lm.model.side_effect = model
        self.v.lm.lm_head.side_effect = head
        scores = self.reader.score(pairs)
        self.assertEqual(scores, [(min(n, 24) + 2) * 0.5 - 3 for n in stop_at])
        self.assertEqual(len(steps), 26)
        for i, n in enumerate(stop_at):
            k = min(n, 24)
            self.assertEqual([row[i] for row in steps], [7] * k + [3, 4] + [0] * (24 - k))
        for layer in self.reader.prefix:
            layer.merge.assert_called_once_with([layer] * 8)
            batch = layer.merge.return_value
            batch.prepare.assert_called_once_with(
                lengths=list(range(2, 10)), right_padding=list(range(7, -1, -1))
            )
            batch.finalize.assert_called_once_with()

        # A fresh single-row call has no padding and ends as soon as the label is done.
        steps.clear()
        self.assertEqual(self.reader.score(pairs[:1]), [scores[0]])
        self.assertEqual(len(steps), 6)
        for layer in self.reader.prefix:
            layer.merge.assert_called_with([layer])
            self.assertEqual(layer.merge.return_value.prepare.call_count, 1)
            self.assertEqual(layer.merge.return_value.finalize.call_count, 1)
        self.v.lm.make_cache.assert_called_once_with()


if __name__ == "__main__":
    unittest.main()
