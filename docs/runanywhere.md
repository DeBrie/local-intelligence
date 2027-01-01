# Move a RunAnywhere integration to Local Intelligence

Start with one operation behind your existing app interface. Record the current SDK version, model revision, backend, prompt template, sampling options, cancellation behaviour and memory use. Keep the existing path available until the replacement passes offline tests. Use synthetic fixtures for comparisons.

## Port a Python chat call

The [RunAnywhere Python quickstart](https://github.com/RunanywhereAI/runanywhere-sdks#readme) initialises the runtime and passes a model selection to `ra.llm.generate`. In Local Intelligence, prepare weights explicitly, then pass the model directory and prompt to the Rust runtime. This example changes the model to SmolLM2 135M. Expect different answers.

In a new virtual environment on Apple silicon macOS or Linux x64, run the following while connected.

```sh
python -m pip install 'local-intelligence-sdk[onnx]==0.2.1'
local-intelligence setup chat --root ./models
local-intelligence setup chat --root ./models --offline
```

Disconnect and replace the call returning the generated text with this adapter.

```python
import json
from pathlib import Path
from local_intelligence_sdk import execute

def generate(prompt):
    request = {
        "op": "chat",
        "modelPath": str(Path("models/smollm2-135m-instruct-int8").resolve()),
        "prompt": prompt,
        "maxTokens": 48,
    }
    return json.loads(execute(json.dumps(request)))

print(generate("What is the capital of France?"))
```

Here `chat` returns the decoded string directly. For multi-turn messages and usage counts, build from source and use [chat.completion](../examples/desktop/studio.py). Keep conversation history scoped to the current user.

## Map the remaining boundaries

| Existing app responsibility | Replacement | Check before switching |
| --- | --- | --- |
| Register an engine and select a model | Use [model setup](../sdks/MODELS.md) and, in source builds, `model.compatibility`. Use `model.load` for preloading and `model.unload` to free memory. | IDs and cache directories differ. Verify files, licence and memory budget. Check actual provider placement on the target device. |
| Stream or cancel a reply | Use [stream](../sdks/README.md#python) or React Native Core’s `streamLocal` with a delta callback. | Cancel mid-reply, discard late text and start another turn. |
| Transcribe, detect speech and play a reply | Use `transcribe` and `speech` for files or [VoiceSession](../sdks/models/audio/README.md#hands-free-conversation) from source for live turns. | Adapt PCM rates, request permission and flush host playback on interruption. |
| Classify images or ask a photo question | Use `vision.classify` for labels or the optional [vision.chat build](../sdks/VISUAL.md). | Supply trusted local paths and the required graph or matching projector. |
| Search an existing collection | Rebuild from reviewed source pages with [document.ingest](../sdks/DOCUMENTS.md#review-before-saving). Use `rag.answer` in strict mode for quotes. | Preserve page boundaries. Re-embed when changing encoders and retain the old store for rollback. Handle `no_match` explicitly. |
| Use an OpenAI client | Check the [local server endpoints and authentication](../sdks/SERVER.md). | Test each route and streaming format you use. Keep the service on loopback for same-device access. |

For other languages, choose a [binding](../GUIDE.md#install) and pass the same request object through its API. Review [backend differences](capabilities.md#comparison-with-runanywhere) before assuming equivalent hardware acceleration.

## Cut over

Compare cold and warm runs with the same device, prompts and output limit. Check answer quality separately. Test missing weights with networking disabled, microphone denial, interrupted downloads and an unsupported question. Verify that app telemetry and errors exclude user content and keys. Switch one capability at a time behind your app’s feature flag. Roll back by selecting the previous adapter and its untouched data directory.
