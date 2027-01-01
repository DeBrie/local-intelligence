"""Exercise the MLX chat adapter without Apple hardware or native dependencies."""

import importlib.util
import json
import unittest
from pathlib import Path
from unittest.mock import Mock

source = Path(__file__).resolve().parents[1] / "python/local_intelligence_sdk/mlx.py"
spec = importlib.util.spec_from_file_location("mlx_adapter", source)
adapter = importlib.util.module_from_spec(spec)
spec.loader.exec_module(adapter)


class MLXExecuteTests(unittest.TestCase):
    def setUp(self):
        self.model = object.__new__(adapter.MLXLanguageModel)
        self.model.complete = Mock(return_value={"text": 'Voilà "Paris"\n', "usage": {}})
        self.chat = {"op": "chat", "prompt": "  Où est Paris ?  "}

    def test_chat_template_and_json_response(self):
        result = self.model.execute(json.dumps(self.chat))
        self.assertEqual(json.loads(result), 'Voilà "Paris"\n')
        self.model.complete.assert_called_once_with(
            messages=[{"role": "user", "content": self.chat["prompt"]}],
            max_tokens=128,
            on_delta=None,
        )

    def test_inclusive_limits_and_listener(self):
        prompt = "é" * 32768
        listener = Mock(return_value=True)
        for limit in (1, 2048):
            request = dict(self.chat, prompt=prompt, maxTokens=limit)
            self.model.execute(json.dumps(request), on_delta=listener)
            self.model.complete.assert_called_with(
                messages=[{"role": "user", "content": prompt}],
                max_tokens=limit,
                on_delta=listener,
            )

    def test_cancellation_reaches_caller(self):
        def generate(*, on_delta, **kwargs):
            if on_delta("Paris") is False:
                raise ValueError("Generation cancelled")
            return {"text": "Paris"}

        self.model.complete.side_effect = generate
        listener = Mock(return_value=False)
        with self.assertRaisesRegex(ValueError, "Generation cancelled"):
            self.model.execute(json.dumps(self.chat), listener)
        listener.assert_called_once_with("Paris")

    def test_rejects_malformed_and_ambiguous_requests(self):
        for raw in (
            "not JSON", "null", "[]", "true", "{}",
            '{"op":"chat","prompt":"one","prompt":"two"}',
            '{"op":"chat"}', '{"prompt":"Missing operation"}',
        ):
            with self.subTest(raw=raw), self.assertRaises(ValueError):
                self.model.execute(raw)
        for wrong_type in (self.chat, b"{}"):
            with self.assertRaises(TypeError):
                self.model.execute(wrong_type)
        with self.assertRaises(TypeError):
            self.model.execute(json.dumps(self.chat), on_delta=True)
        self.model.complete.assert_not_called()

    def test_rejects_invalid_values_and_model_overrides(self):
        invalid = [
            {"op": "model.load"}, {"op": "chat.completion"}, {"modelPath": "/path"},
            {"adapterPath": "/path"}, {"modelId": "other"}, {"extra": False},
            {"messages": []}, {"max_tokens": 1},
        ]
        invalid.extend({"prompt": p} for p in (False, None, [], {}, "", "  \t", "é" * 32768 + "a"))
        invalid.extend({"maxTokens": n} for n in (False, True, None, 1.0, "1", -1, 0, 2049))
        for override in invalid:
            with self.subTest(field=next(iter(override))), self.assertRaises(ValueError):
                self.model.execute(json.dumps(dict(self.chat, **override)))
        self.model.complete.assert_not_called()


if __name__ == "__main__":
    unittest.main()
