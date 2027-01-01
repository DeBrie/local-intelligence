# Qwen2.5 INT4 on a Python CPU

This optional backend runs one local [Qwen2.5 0.5B Instruct](https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct) conversion through [ONNX Runtime GenAI](https://onnxruntime.ai/docs/genai/api/python.html). It leaves the SDK defaults unchanged. The six-file [community export](https://huggingface.co/Ignaciorosales97/Qwen2.5-0.5B-Instruct-onnx-genai-int4-cpu/tree/2511bfec6be335f3178c6f133a565230d0075735) identifies Qwen as its base and lists Apache 2.0. Review the model terms and attribution before redistribution.

The graph contains 97 Microsoft `MatMulNBits` operators with four bits and block size 32. The adapter checks every file against pinned sizes and SHA-256 digests before loading the decoder, external tensors and tokenizer. Other conversions and altered configurations fail validation. The download is 329,010,646 bytes. Allow additional memory for runtime allocations, prompts and the key/value cache. Measure peak usage on the intended device.

## Prepare a local model

Use a virtual environment with Python 3.11 or newer on a platform with an ONNX Runtime GenAI 0.20.0 CPU wheel. Install from this checkout with Rust available. Only the explicit setup steps use the network.

```sh
python -m pip install './rust/sdk[genai]'
local-intelligence hf Ignaciorosales97/Qwen2.5-0.5B-Instruct-onnx-genai-int4-cpu \
  genai_config.json model.onnx model.onnx.data tokenizer.json tokenizer_config.json chat_template.jinja \
  --revision 2511bfec6be335f3178c6f133a565230d0075735 \
  --max-bytes 329010646 --root ./models > qwen-receipt.json
export LI_GENAI_INT4="$(python -c 'import json; print(json.load(open("qwen-receipt.json"))["modelPath"])')"
```

Keep the returned directory private to the application. Leave the six files and optional SDK receipt alone while the model is open. Avoid symlinks or extra files. Use the same command with `--offline` to recheck the [local receipt](MODELS.md#download-from-hugging-face).

## Stream an answer offline

```python
import json
import os
from local_intelligence_sdk.genai import Int4LanguageModel

model = Int4LanguageModel(os.environ["LI_GENAI_INT4"])
try:
    request = json.dumps({
        "op": "chat",
        "prompt": "What is the capital of France?",
        "maxTokens": 24,
    })
    reply = model.execute(request, on_delta=lambda text: print(text, end="", flush=True))
    answer = json.loads(reply)
finally:
    model.close()
```

Use a worker thread. Requests run synchronously, one at a time, with greedy decoding and fresh context. The prompt must be nonblank, at most 8,192 UTF-8 bytes and free of the Qwen control prefix `<|`. The output limit defaults to 128 tokens and accepts 1–2,048. The adapter caps the templated prompt plus output at 4,096 tokens. Streaming deltas are text fragments. Returning `False` stops generation and raises `ValueError("Generation cancelled")`. Subsequent calls can reuse the loaded model.

Run `python rust/sdk/tests/test_genai.py` with `LI_GENAI_INT4` set to exercise streaming, cancellation, re-entry and retry. Without the variable it runs the inventory and request checks only. The real-model smoke test passed on an Apple silicon Mac with Python 3.11, ONNX Runtime 1.32.0 and GenAI 0.20.0. It establishes no phone memory limit, comparative speed or task accuracy.
