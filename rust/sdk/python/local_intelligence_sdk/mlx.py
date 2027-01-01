"""Apple silicon text inference with optional MLX-LM LoRA adapters."""
import json
import math
from pathlib import Path
import platform
import threading


def _config(root, filename):
    config = json.loads((root / filename).read_text(encoding="utf-8"))
    if not isinstance(config, dict):
        raise ValueError(f"Expected a JSON object in {filename}")
    return config


def _adapter(model, folder):
    """Check every LoRA tensor against the selected layers before loading it."""
    import mlx.core as mx
    from mlx.utils import tree_flatten
    from mlx_lm.tuner.utils import linear_to_lora_layers

    config = _config(folder, "adapter_config.json")
    layers = config.get("num_layers")
    params = config.get("lora_parameters")
    if (config.get("fine_tune_type", "lora") != "lora"
            or type(layers) is not int or not 1 <= layers <= len(model.layers)
            or not isinstance(params, dict) or type(params.get("rank")) is not int
            or not 1 <= params["rank"] <= 512
            or type(params.get("scale")) not in (int, float) or not math.isfinite(params["scale"])
            or type(params.get("dropout")) not in (int, float) or not 0 <= params["dropout"] < 1):
        raise ValueError("Invalid MLX-LM LoRA configuration")
    keys = params.get("keys")
    if keys is not None and (not isinstance(keys, list) or not keys
                             or not all(isinstance(k, str) and k for k in keys)):
        raise ValueError("Expected a list of LoRA layer names")
    linear_to_lora_layers(model, layers, params)
    expected = {name: tensor.shape for name, tensor in tree_flatten(model.parameters())
                if name.endswith((".lora_a", ".lora_b"))}
    weights = mx.load(str(folder / "adapters.safetensors"))
    if not expected or expected != {name: value.shape for name, value in weights.items()}:
        raise ValueError("LoRA tensors do not match the model and adapter configuration")
    model.load_weights(list(weights.items()), strict=False)
    model.eval()
    mx.eval(model.parameters())


class MLXLanguageModel:
    """Keep a local MLX-LM model and its optional adapter on one inference thread."""

    def __init__(self, folder, *, adapter=None):
        if platform.system() != "Darwin" or platform.machine() != "arm64":
            raise RuntimeError("The MLX backend requires Apple silicon")
        self._owner = threading.current_thread()
        self._busy = False
        self._root = Path(folder).resolve(strict=True)
        if not (self._root / "tokenizer.json").is_file() or not any(
            self._root.glob("model*.safetensors")
        ):
            raise ValueError("Expected a local MLX-LM model and tokenizer")
        config = _config(self._root, "config.json")
        self._context = min(32768, int(config.get("max_position_embeddings", 8192)))
        self.set_adapter(adapter)

    def _check_thread(self):
        if threading.current_thread() is not self._owner or self._busy:
            raise RuntimeError("Use the model on its original thread, between requests")

    def set_adapter(self, folder=None):
        """Replace the adapter or revert to base weights. Keep the old model on failure."""
        self._check_thread()
        from mlx_lm import load

        path = Path(folder).resolve(strict=True) if folder is not None else None
        if path is not None and not (path / "adapters.safetensors").is_file():
            raise ValueError("Expected a local MLX-LM adapter")
        model, tokenizer = load(
            str(self._root), tokenizer_config={"trust_remote_code": False, "local_files_only": True}
        )
        if path is not None:
            _adapter(model, path)
        self._model, self._tokenizer = model, tokenizer
        self.adapter = path

    def execute(self, request: str, on_delta=None) -> str:
        """Run one JSON chat request against this model and return a JSON string."""
        def unique_fields(pairs):
            obj = dict(pairs)
            if len(obj) != len(pairs):
                raise ValueError("Duplicate MLX chat field")
            return obj

        if not isinstance(request, str):
            raise TypeError("Expected a JSON string")
        data = json.loads(request, object_pairs_hook=unique_fields)
        if (not isinstance(data, dict) or data.get("op") != "chat"
                or data.keys() - {"op", "prompt", "maxTokens"}):
            raise ValueError("Expected a chat operation with prompt and optional maxTokens")
        prompt = data.get("prompt")
        if not isinstance(prompt, str) or not prompt.strip() or len(prompt.encode("utf-8")) > 65536:
            raise ValueError("Expected a nonblank prompt up to 65536 UTF-8 bytes")
        budget = data.get("maxTokens", 128)
        if type(budget) is not int or not 1 <= budget <= 2048:
            raise ValueError("Expected maxTokens in 1–2048")
        if on_delta is not None and not callable(on_delta):
            raise TypeError("Expected a callable on_delta")
        reply = self.complete(
            messages=[{"role": "user", "content": prompt}],
            max_tokens=budget,
            on_delta=on_delta,
        )
        return json.dumps(reply["text"], ensure_ascii=False)

    def complete(self, *, prompt=None, messages=None, max_tokens=128, on_delta=None):
        """Generate one greedy continuation or chat reply. Return False in on_delta to stop."""
        self._check_thread()
        import mlx.core as mx
        from mlx_lm.models.cache import make_prompt_cache

        if type(max_tokens) is not int or not 1 <= max_tokens <= 4096:
            raise ValueError("Invalid generation budget")
        if messages is None:
            if not isinstance(prompt, str) or not prompt.strip() or len(prompt.encode()) > 65536:
                raise ValueError("Expected a single prompt")
            tokens = self._tokenizer.encode(prompt)
        else:
            if prompt is not None or not isinstance(messages, list) or not 1 <= len(messages) <= 128:
                raise ValueError("Expected a single conversation")
            turns = []
            for i, row in enumerate(messages):
                if (not isinstance(row, dict) or set(row) != {"role", "content"}
                        or row["role"] not in ("system", "developer", "assistant", "user")
                        or (i and row["role"] in ("system", "developer"))
                        or not isinstance(row["content"], str) or not row["content"].strip()
                        or any(t in row["content"] for t in self._tokenizer.all_special_tokens)):
                    raise ValueError("Invalid chat message")
                turns.append(dict(row, role="system") if row["role"] == "developer" else row)
            if turns[-1]["role"] != "user" or sum(len(t["content"].encode()) for t in turns) > 65536:
                raise ValueError("Invalid conversation")
            tokens = self._tokenizer.apply_chat_template(turns, tokenize=True, add_generation_prompt=True)
        if not tokens or len(tokens) + max_tokens > self._context:
            raise ValueError("Invalid prompt or context limit exceeded")
        self._busy = True
        try:
            # MLX-LM 0.29 creates its generation stream on the importing thread.
            # Use this worker's default stream and keep all KV state request-local.
            cache = make_prompt_cache(self._model)
            decoder = self._tokenizer.detokenizer
            parts = []

            def flush():
                text = decoder.last_segment
                if text:
                    if on_delta is not None and on_delta(text) is False:
                        raise ValueError("Generation cancelled")
                    parts.append(text)

            for start in range(0, len(tokens), 512):
                batch = mx.array(tokens[start:start + 512], dtype=mx.uint32)
                logits = self._model(batch[None], cache=cache)
                mx.eval([layer.state for layer in cache])
            reason, generated = "length", 0
            for i in range(max_tokens):
                token = mx.argmax(logits[0, -1]).item()
                if token in self._tokenizer.eos_token_ids:
                    reason = "stop"
                    break
                generated += 1
                decoder.add_token(token)
                flush()
                if i + 1 < max_tokens:
                    logits = self._model(mx.array([[token]], dtype=mx.uint32), cache=cache)
            decoder.finalize()
            flush()
            return {"text": "".join(parts), "finishReason": reason,
                    "usage": {"prompt_tokens": len(tokens), "completion_tokens": generated,
                              "total_tokens": len(tokens) + generated}}
        finally:
            self._busy = False
