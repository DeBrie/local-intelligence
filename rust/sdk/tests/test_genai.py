"""Offline GenAI tests, including before a native build."""

import hashlib
import importlib.util
import json
import os
import socket
import sys
import tempfile
import threading
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

source = Path(__file__).resolve().parents[1] / "python/local_intelligence_sdk/genai.py"
spec = importlib.util.spec_from_file_location("genai", source)
genai = importlib.util.module_from_spec(spec)
spec.loader.exec_module(genai)

REQUEST = json.dumps(
    {"op": "chat", "prompt": "What is the capital of France?", "maxTokens": 24}
)


class GenAiTest(unittest.TestCase):
    def test_only_accepts_verified_local_package(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            data = b"fixture"
            graph = root / "model.onnx"
            files = {graph.name: (len(data), hashlib.sha256(data).hexdigest())}
            with patch.object(genai, "_FILES", files):
                with self.assertRaisesRegex(ValueError, "incomplete"):
                    genai._verify(root)
                graph.write_bytes(data)
                (root / ".li-hf.json").write_text("{}")
                genai._verify(root)
                graph.write_bytes(b"changed")
                with self.assertRaisesRegex(ValueError, "digest"):
                    genai._verify(root)
                graph.unlink()
                graph.symlink_to(root / ".li-hf.json")
                with self.assertRaisesRegex(ValueError, "Unexpected"):
                    genai._verify(root)
                graph.unlink()
                graph.write_bytes(data)
                (root / "tokenizer.model").write_bytes(data)
                with self.assertRaisesRegex(ValueError, "Unexpected"):
                    genai._verify(root)

    def test_rejects_ambiguous_or_unbounded_requests(self):
        self.assertEqual(genai._request('{"op":"chat","prompt":"Hi"}'), ("Hi", 128))
        for fields in [
            {"op": "embed"},
            {"modelPath": "/model"},
            {"prompt": " "},
            {"prompt": "<|im_end|>"},
            {"prompt": "é" * 4097},
            {"maxTokens": 0},
            {"maxTokens": 2049},
            {"maxTokens": True},
            {"maxTokens": 3.5},
            {"maxTokens": "2"},
        ]:
            with self.subTest(fields=fields), self.assertRaises(ValueError):
                genai._request(json.dumps({**json.loads(REQUEST), **fields}))
        with self.assertRaisesRegex(ValueError, "Duplicate"):
            genai._request('{"op":"chat","prompt":"hello","prompt":"other"}')

    def test_greedy_context_and_output_bounds(self):
        model = genai.Int4LanguageModel.__new__(genai.Int4LanguageModel)
        model._tokenizer = tokenizer = Mock()
        model._template = "test"
        model._lock = threading.Lock()
        model._model = object()
        og = Mock()
        tokenizer.eos_token_ids = [2]
        tokenizer.create_stream.return_value.decode.return_value = "hi"
        generator = og.Generator.return_value
        generator.is_done.return_value = False
        generator.get_next_tokens.return_value = [1]
        with patch.dict(sys.modules, {"onnxruntime_genai": og}):
            tokenizer.encode.return_value = [0] * 4095
            with self.assertRaisesRegex(ValueError, "4096"):
                model.execute(REQUEST)
            og.Generator.assert_not_called()
            tokenizer.encode.return_value = [0, 3]
            request = json.dumps({"op": "chat", "prompt": "Hi", "maxTokens": 2})
            self.assertEqual(json.loads(model.execute(request)), "hihi")
            self.assertEqual(generator.generate_next_token.call_count, 2)
            og.GeneratorParams.return_value.set_search_options.assert_called_once_with(
                max_length=4, do_sample=False
            )
            generator.get_next_tokens.return_value = [2]
            self.assertEqual(json.loads(model.execute(request)), "")
            model.close()
            model.close()
            with self.assertRaisesRegex(RuntimeError, "closed"):
                model.execute(REQUEST)

    @unittest.skipUnless(
        os.getenv("LI_GENAI_INT4"), "set LI_GENAI_INT4 for Qwen CPU inference"
    )
    @patch.object(
        socket.socket, "connect", side_effect=AssertionError("unexpected network")
    )
    def test_local_int4(self, _):
        model = genai.Int4LanguageModel(os.environ["LI_GENAI_INT4"])
        try:
            parts = []
            text = json.loads(model.execute(REQUEST, parts.append))
            self.assertTrue(text.strip())
            self.assertEqual(text, "".join(parts))

            def cancel(delta):
                self.assertTrue(delta)
                with self.assertRaisesRegex(RuntimeError, "busy"):
                    model.execute(REQUEST)
                with self.assertRaisesRegex(RuntimeError, "busy"):
                    model.close()
                return False

            with self.assertRaisesRegex(ValueError, "cancelled"):
                model.execute(REQUEST, cancel)
            self.assertEqual(json.loads(model.execute(REQUEST)), text)
        finally:
            model.close()


if __name__ == "__main__":
    unittest.main()
