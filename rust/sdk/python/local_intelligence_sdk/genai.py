"""Optional, local Qwen2.5 0.5B INT4 chat with ONNX Runtime GenAI."""

import hashlib
import json
import threading
from pathlib import Path

# Ignaciorosales97/Qwen2.5-0.5B-Instruct-onnx-genai-int4-cpu
# revision 2511bfec6be335f3178c6f133a565230d0075735. The graph has 97
# com.microsoft MatMulNBits nodes with bits=4 and block_size=32. Pin the
# decoder, external tensors and runtime configuration as one CPU export.
_FILES = {
    "genai_config.json": (
        1599,
        "18f501d07029d5c4b6ada86a24d760b505636788a5b0d875251085123630b1bc",
    ),
    "model.onnx": (
        183296,
        "2b849a52a7b0e92101e06cc938666cd82d8f15e8e7ab69685cdd9d094e1e84da",
    ),
    "model.onnx.data": (
        317400576,
        "002a353e579e968274206c419d501b67c015b1bfc1c6b21c78e755962cd3d271",
    ),
    "tokenizer.json": (
        11421892,
        "3fd169731d2cbde95e10bf356d66d5997fd885dd8dbb6fb4684da3f23b2585d8",
    ),
    "tokenizer_config.json": (
        722,
        "0f878fe2af5851495fe7dca63ab5807dbbb13469e034d902667367b8c47f75ef",
    ),
    "chat_template.jinja": (
        2561,
        "8aa40ce145adb73cb3a75194dc0224702a95850ec5275cabb728496bbd749fc6",
    ),
}


def _verify(root):
    # Reject alternate tokenizer files and configs the native loader might discover.
    for entry in root.iterdir():
        if (
            entry.is_symlink()
            or not entry.is_file()
            or (entry.name not in _FILES and entry.name != ".li-hf.json")
        ):
            raise ValueError(f"Unexpected INT4 package entry: {entry.name}")
    for name, (size, expected) in _FILES.items():
        path = root / name
        if not path.is_file() or path.stat().st_size != size:
            raise ValueError(f"Missing or incomplete INT4 file: {name}")
        digest = hashlib.sha256()
        with path.open("rb") as stream:
            for chunk in iter(lambda: stream.read(1024 * 1024), b""):
                digest.update(chunk)
        if digest.hexdigest() != expected:
            raise ValueError(f"Unexpected INT4 file digest: {name}")


def _unique(pairs):
    obj = dict(pairs)
    if len(obj) != len(pairs):
        raise ValueError("Duplicate chat field")
    return obj


def _request(request):
    if not isinstance(request, str) or len(request) > 131072:
        raise ValueError("Expected a bounded JSON chat request")
    data = json.loads(request, object_pairs_hook=_unique)
    if (
        not isinstance(data, dict)
        or data.get("op") != "chat"
        or data.keys() - {"op", "prompt", "maxTokens"}
    ):
        raise ValueError("Expected a chat operation with prompt and optional maxTokens")
    prompt = data.get("prompt")
    if (
        not isinstance(prompt, str)
        or not prompt.strip()
        or len(prompt.encode()) > 8192
        or "<|" in prompt
    ):
        raise ValueError(
            "Expected a nonblank prompt up to 8192 bytes without Qwen control markers"
        )
    budget = data.get("maxTokens", 128)
    if type(budget) is not int or not 1 <= budget <= 2048:
        raise ValueError("Expected maxTokens in 1–2048")
    return prompt, budget


class Int4LanguageModel:
    """Load verified Qwen INT4 files once. Each call uses a fresh generation context."""

    def __init__(self, folder):
        root = Path(folder).resolve(strict=True)
        _verify(root)
        import onnxruntime_genai as og

        self._lock = threading.Lock()
        self._model = og.Model(str(root))
        if self._model.type != "qwen2" or self._model.device_type != "CPU":
            raise ValueError("Expected the Qwen2 CPU backend")
        self._tokenizer = og.Tokenizer(self._model)
        self._template = (root / "chat_template.jinja").read_text(encoding="utf-8")

    def execute(self, request: str, on_delta=None) -> str:
        """Return JSON text for one greedy chat turn. Return False from on_delta to cancel."""
        prompt, budget = _request(request)
        if on_delta is not None and not callable(on_delta):
            raise TypeError("Expected a callable on_delta")
        if not self._lock.acquire(blocking=False):
            raise RuntimeError("INT4 model is busy")
        try:
            if self._model is None:
                raise RuntimeError("INT4 model is closed")
            return self._generate(prompt, budget, on_delta)
        finally:
            self._lock.release()

    def _generate(self, prompt, budget, on_delta):
        import onnxruntime_genai as og

        tokenizer = self._tokenizer
        messages = json.dumps([{"role": "user", "content": prompt}], ensure_ascii=False)
        text = tokenizer.apply_chat_template(
            messages, template_str=self._template, add_generation_prompt=True
        )
        tokens = tokenizer.encode(text)
        length = len(tokens) + budget
        if length > 4096:
            raise ValueError("Prompt and output exceed 4096 tokens")
        params = og.GeneratorParams(self._model)
        params.set_search_options(max_length=length, do_sample=False)
        stream = tokenizer.create_stream()
        generator = og.Generator(self._model, params)
        parts = []
        try:
            generator.append_tokens(tokens)
            for _ in range(budget):
                if generator.is_done():
                    break
                generator.generate_next_token()
                token = int(generator.get_next_tokens()[0])
                if token in tokenizer.eos_token_ids:
                    break
                delta = stream.decode(token)
                if delta:
                    if on_delta is not None and on_delta(delta) is False:
                        raise ValueError("Generation cancelled")
                    parts.append(delta)
        finally:
            # Release the KV cache even if a callback exception retains its traceback.
            del generator
        return json.dumps("".join(parts), ensure_ascii=False)

    def close(self):
        """Release the idle model and tokenizer. Active calls must finish first."""
        if not self._lock.acquire(blocking=False):
            raise RuntimeError("INT4 model is busy")
        try:
            self._tokenizer = self._model = None
        finally:
            self._lock.release()
