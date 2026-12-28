# Local OpenAI-compatible server

Run a Python server with preinstalled ONNX, MLX or vision-language models. The server binds to 127.0.0.1 by default, requires a bearer token, rejects browser origins and accepts one inference request at a time. Clients cannot supply filenames, load models or initiate downloads. The Python SDK's server extra includes ONNX Runtime and aiohttp.

From this checkout with Rust and Python 3.11+ in a virtual environment, build and prepare models. The setup commands are the only steps that need network access after installation.

```sh
python -m pip install './rust/sdk[server]' openai
local-intelligence setup chat --root ./models
local-intelligence setup embed --root ./models
export LI_SERVER_KEY="$(python -c 'import secrets; print(secrets.token_hex(32))')"
local-intelligence-serve --chat ./models/smollm2-135m-instruct-int8 --embed ./models/minilm-onnx
```

With the same environment variable available in the client process, use the [Chat Completions](https://developers.openai.com/api/reference/resources/chat/subresources/completions/methods/create) or [Embeddings](https://developers.openai.com/api/reference/resources/embeddings/methods/create) client. Keep the local token separate from any cloud API key.

```python
import os
from openai import OpenAI

client = OpenAI(base_url="http://127.0.0.1:8080/v1", api_key=os.environ["LI_SERVER_KEY"])
for chunk in client.chat.completions.create(
    model="local-chat", messages=[{"role": "user", "content": "What is the capital of France?"}],
    stream=True, max_completion_tokens=32,
):
    print(chunk.choices[0].delta.content or "", end="", flush=True)
print(len(client.embeddings.create(model="local-embed", input="train").data[0].embedding))
```

* GET /v1/models lists configured aliases. Omit a model argument to disable the associated endpoint.
* POST /v1/chat/completions supports an optional leading system or developer message followed by user and assistant text, ending with a user message. The portable engine uses ChatML, greedy decoding, one choice and up to 4,096 generated tokens. Use max_tokens or max_completion_tokens. Streamed responses use SSE and support stream_options.include_usage. Token counts are computed by the model tokenizer.
* POST /v1/completions accepts one raw string prompt with model `local-chat` or `local-mlx`, without chat formatting. Use `max_tokens` and optional streaming. The response uses `choices[0].text`. Prompt arrays, logprobs, suffixes and echo are unsupported.
* POST /v1/embeddings accepts 1–32 strings and returns 384-dimensional MiniLM vectors in float or base64 form. Embedding usage is omitted.
* After `local-intelligence setup voice --root ./models`, pass `--voice-root ./models` to enable two additional endpoints. [Speech](https://developers.openai.com/api/reference/resources/audio/subresources/speech/methods/create) uses POST /v1/audio/speech with model `local-speech`, a Kokoro voice such as `af_heart`, and explicit `response_format="wav"`. [Transcription](https://developers.openai.com/api/reference/resources/audio/subresources/transcriptions/methods/create) uses POST /v1/audio/transcriptions with model `local-asr` and an English mono PCM16 WAV file at 16 or 24 kHz. Choose JSON or text. Temporary files are removed after the request.
* Send Content-Length. Keep text JSON below 256 KiB and image chat or multipart uploads below 8 MiB. Unsupported generation parameters, tools and other endpoints are outside this subset. A busy server returns HTTP 429. This service has no multi-tenant isolation or persistence.

Run `python sdks/tests/server.py` with the installed package, official Python client and [parity fixtures](tests/README.md) prepared with `--defaults` to check both embedding formats, conversation history, authentication, token counts, errors and incremental output.

## Apple silicon and LoRA

Install `python -m pip install './rust/sdk[server,mlx]'` on Apple silicon. Put a trusted local MLX-LM safetensors model with its tokenizer, chat template and configuration in a directory. The test fixture uses [SmolLM2 135M Instruct 8-bit](https://huggingface.co/mlx-community/SmolLM2-135M-Instruct-8bit/tree/0f0d9b8218915bc34d401e1a340b8c049d300d5e) (Apache 2.0, 147 MB). MLX checkpoints use a different format from ONNX and GGUF.

```sh
local-intelligence-serve --mlx ./models/mlx-smollm --adapter ./adapters/notes
```

Omit `--adapter` for base weights. Use model `local-mlx` with either completions endpoint. The server fixes the model and adapter at startup. A client cannot change them. The Python API can replace the active adapter between requests.

```python
from local_intelligence_sdk.mlx import MLXLanguageModel

model = MLXLanguageModel("./models/mlx-smollm")
model.set_adapter("./adapters/notes")
reply = model.complete(
    messages=[{"role": "user", "content": "Summarize the agenda."}],
    max_tokens=80,
    on_delta=lambda text: print(text, end="", flush=True),
)
print(reply["usage"])
model.set_adapter(None)
print(model.complete(prompt="The capital of France is", max_tokens=8)["text"])
```

Use [MLX-LM LoRA](https://github.com/ml-explore/mlx-lm/blob/main/mlx_lm/LORA.md) adapters trained against the exact base checkpoint. Each directory needs `adapter_config.json` and `adapters.safetensors`. The SDK checks target tensor names and dimensions. Those checks cannot confirm training provenance. Adapter replacement reloads the base model before swapping it in, so allow memory for two copies. Failure leaves the existing model active. Use the instance on its creating thread. Return `False` in the callback to cancel generation. The greedy decoder caps the context at the smaller of 32,768 tokens and the model limit.

## Image chat

Install `python -m pip install './rust/sdk[server,vlm]'`, prepare the [local SmolVLM checkpoint](VISUAL.md) and pass `--vlm ./models/smolvlm`. Use a single user message with one text question and one inline JPEG, PNG or WebP image. Network URLs and file paths are rejected. The server keeps the upload in memory. Use up to 512 generated tokens. Streaming and token usage are supported.

```python
import base64
from pathlib import Path

image = base64.b64encode(Path("photo.jpg").read_bytes()).decode("ascii")
result = client.chat.completions.create(
    model="local-vlm", max_tokens=64,
    messages=[{"role": "user", "content": [
        {"type": "text", "text": "Describe the scene."},
        {"type": "image_url", "image_url": {"url": f"data:image/jpeg;base64,{image}"}},
    ]}],
)
print(result.choices[0].message.content)
```

## Opt in to a trusted LAN

Keep the default loopback binding for single-device use. To share with a trusted private subnet, supply the machine's actual private IPv4 address and subnet prefix, a certificate valid for that IP address and its private key. The listener binds that address only and checks the peer address against the subnet. Public addresses, wildcards and plain HTTP on the LAN are refused. All requests still require the bearer token.

```sh
python -m pip install './rust/sdk[server,discovery]'
local-intelligence-serve --chat ./models/smollm2-135m-instruct-int8 \
  --lan 192.168.1.8/24 --port 9443 --tls-cert ./server.pem --tls-key ./server.key --discover
```

Discovery remains off unless `--discover` is present. On the chosen interface it publishes a random service name, port, address and the TXT entries `tls=1` and `path=/v1` under `_local-ai._tcp.local.`. The record contains no token or model paths. On macOS, browse with `dns-sd -B _local-ai._tcp local.`. Treat advertisements as untrusted hints. Verify the address and TLS certificate against your trusted CA before sending credentials. Distribute the CA and local token separately through trusted channels. Do not share the private key.

```python
import httpx
import ssl

with httpx.Client(verify=ssl.create_default_context(cafile="./trusted-ca.pem")) as transport:
    client = OpenAI(base_url="https://192.168.1.8:9443/v1",
                    api_key=os.environ["LI_SERVER_KEY"], http_client=transport)
    print(client.models.list())
```

## Optional integration tests

Install the `server`, `discovery`, `mlx` and `vlm` extras with `openai` and `trustme`. Run the following with the model directories described above and the [dog fixture](models/vision/README.md). Omit a model variable to skip its checks.

```sh
HF_HUB_OFFLINE=1 LI_MLX_MODEL=./models/mlx-smollm LI_VLM_MODEL=./models/smolvlm \
  python sdks/tests/optional_server.py -v
```

The tests use a temporary TLS certificate and loopback sockets. They mock the discovery transport to avoid LAN broadcasts. The LoRA test creates a rank-one fixture for the 135M checkpoint to check loading, replacement, rejection of incompatible tensors, cancellation and restoration of base weights. It does not evaluate a fine-tuned model's quality.
