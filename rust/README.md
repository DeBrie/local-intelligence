# Local Intelligence in Rust

The [runtime](runtime/src/lib.rs) has no model or database dependency by default. Choose crates and Cargo features for the functions your app needs.

| Crate                                                | Capabilities                                                                                                                               |
| ---------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------ |
| [local-intelligence-tokenizer](tokenizer/README.md)  | WordPiece vocabulary loading, token IDs, attention masks, truncation checks and UTF-16 offsets.                                            |
| [local-intelligence](runtime/src/lib.rs)             | Host CPU information and session management. Enable `onnx` for DistilBERT sentiment and BERT PII spans, or `chat` for quantized GGUF chat. |
| [local-intelligence-retrieval](retrieval/src/lib.rs) | Persistent vector search, passage indexing, retrieval and cited answers. `Rag::answer_with` accepts a local generator.                     |
| [local-intelligence-sdk](sdk/src/lib.rs)             | Typed Rust APIs and shared requests for Python, Node.js, TypeScript, Swift, Kotlin, Java, C++ and C#.                                      |
| [local-intelligence-mobile](mobile/README.md)        | Default React Native integration for iOS and Android via UniFFI.                                                                           |

See the [standalone SDK guide](../sdks/README.md) for the Android library, Swift package, CMake target, .NET project, Node.js package and Cargo dependency.

## Build and test

Use Rust 1.92 or newer and a C toolchain for SQLite. Run from the repository root. Tests that require local weights are explicitly opt-in.

```sh
cargo test --locked --manifest-path rust/Cargo.toml --workspace
rust/sdk/build.sh node python
python3 rust/sdk/tests/smoke.py
```

The build script targets macOS and Linux hosts. Node loads `rust/target/debug/local_intelligence_sdk.node`. Python 3.9+ loads `local_intelligence_sdk.so` in the same folder. To build a Python wheel use `maturin build --manifest-path rust/sdk/Cargo.toml`. These are development builds. On macOS, add Swift and Kotlin to the host comparison with a JDK, the Kotlin compiler and the JNA JVM jar.

```sh
rust/sdk/build.sh node python mobile
JNA_JAR=/path/to/jna-5.17.0.jar rust/sdk/tests/mobile.sh
```

The `mobile` target generates Swift and Kotlin source in `rust/target/debug/bindings` and links against a host library. For standalone device builds, use the [Android and iOS packages](../sdks/README.md). React Native uses its own [mobile bridge](mobile/README.md).

## Offline models

Inference reads local files. Use the [model manager](../sdks/MODELS.md) for explicit catalog downloads or [Hugging Face file selection](../sdks/MODELS.md#download-from-hugging-face). For the `onnx` feature, set `ORT_DYLIB_PATH` to an ONNX Runtime shared library supporting API 20. The [benchmark runner](../benchmarks/README.md) caches assets in `dist/benchmarks`. Each model has its own `<model ID>/<revision>/` directory with `vocab.txt`, `model.onnx` and `model.onnx.data`. Use a new revision or unload after replacing files in place.

```sh
export ORT_DYLIB_PATH=/absolute/path/to/libonnxruntime.dylib
cargo test --manifest-path rust/Cargo.toml -p local-intelligence --features onnx -- --include-ignored
node --experimental-strip-types rust/sdk/tests/sentiment.mjs
```

The build scripts enable `full` for the [portable ONNX models](../sdks/README.md#what-runs-locally). Pass a model directory as `modelPath` for these operations. The [parity guide](../sdks/tests/README.md) explains how to prepare the fixtures. Use `local_intelligence_sdk::dispatch(request, callback)` to stream from Rust.

For GGUF inference, install CMake, Clang and a C++ compiler. Use a compatible local instruction model with an embedded chat template. For example, the smoke test can run with SmolLM2-135M-Instruct Q4_K_M. No weights are distributed here.

```sh
export LI_CHAT_MODEL=/absolute/path/to/instruct.gguf
LI_FEATURES=full,chat rust/sdk/build.sh node python
cargo test --manifest-path rust/Cargo.toml -p local-intelligence --features chat -- --include-ignored
python3 rust/sdk/tests/smoke.py
```

The `Chat::generate` Rust callback receives UTF-8 fragments and cancels decoding when it returns false. Use `execute(request)` for a completed response. Chat-enabled builds also expose `stream(request, callback)` for chat and generated RAG answers. In Node and Python the callback receives one fragment and must return true to continue or false to cancel. Swift and Kotlin implement the generated `DeltaListener` interface. Both calls run synchronously, so use a worker thread in UI applications. An overlapping request to an active engine returns a busy error. GGUF uses CPU by default and supports [Android Vulkan](mobile/README.md#vulkan-on-android) and [opt-in Metal](mobile/README.md#metal-on-apple-devices). It uses greedy decoding, with a context limit of 8,192 tokens or the model's training limit, whichever is smaller.

## Request examples

**Intra-op threading** applies to ONNX Runtime requests. Set `intraOpNumThreads` to an integer from 1 to 256 on `pii`, `sentiment`, `embed`, `translate`, `vision.classify`, `vision.detect`, `ocr`, `speech`, `transcribe`, and ONNX-backed `chat` and `rag.answer` generation. Omit it for automatic threading on iOS and Android or two threads on hosts. The setting is per request. A cached session is recreated when the requested count changes, and multi-stage operations use the same setting throughout.

In Python, run with `PYTHONPATH=rust/target/debug`.

```python
import json
from local_intelligence_sdk import execute

def call(op, **fields):
    return json.loads(execute(json.dumps(dict(op=op, **fields))))

print(call("device"))
db = "manual.sqlite"
call("rag.index", databasePath=db, id="guide", text="Press reset for four seconds.")
result = call("rag.answer", databasePath=db, question="How long should I press reset?")
print(result["answer"], result["sources"])
```

In Node.js, reopen the same database from the same directory.

```js
const sdk = require('./rust/target/debug/local_intelligence_sdk.node');
const result = JSON.parse(
  sdk.execute(
    JSON.stringify({
      op: 'rag.retrieve',
      databasePath: 'manual.sqlite',
      question: 'Where is reset?',
    }),
  ),
);
console.log(result);
```

Swift calls `try execute(request: json)` and Kotlin calls `uniffi.local_intelligence_sdk.execute(json)`. Supply paths from trusted app configuration. A request can write or clear an index, download a package or delete its files. Never forward a model response or untrusted document as a request.

For embeddings, chat, generated RAG answers, OCR, vision, speech, transcription and translation, pass `modelRoot` to select the [installed defaults](../sdks/README.md#install-the-default-models) or pass an explicit `modelPath`. All bindings use [the same package inventory](sdk/src/catalog.json). Supplying neither field for `rag.answer` keeps retrieval-only behaviour. The runtime never downloads files during inference.

| Operation                                                                                       | Inputs and behavior                                                                                                                                                                                                                                                                                                                                   |
| ----------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `device`, `unload`                                                                              | Read CPU details or release idle inference sessions. A busy session stays loaded.                                                                                                                                                                                                                                                                     |
| `tokenize`                                                                                      | `vocabPath`, `text`, optional `maxLength` (512).                                                                                                                                                                                                                                                                                                      |
| `sentiment`, `pii`                                                                              | `modelRoot`, `text`, optional `revision` (latest), `minConfidence` (0.5) and `intraOpNumThreads` (integer 1–256). PII returns UTF-16 spans, optionally augmented by `piiProtection: "enhanced"`. Use [`pii.redact`](../sdks/DOCUMENTS.md#protect-a-text-string) for masked text and a count. Both reject overlong input.                                                                                                                         |
| `chat` | `modelPath`, `prompt`, optional `maxTokens` (128). Use a [SmolLM2 directory](../sdks/models/chat/README.md) with `portable-chat` or a GGUF file with `chat`. |
| `chat.structured`, `chat.tools` | Supply chat options and an object `schema` or `tools` with optional `toolChoice`. See [constrained chat](../sdks/INFERENCE.md). |
| `gguf.probe` | Probe a GGUF file with `modelPath` and optional `ggufAcceleration` (`cpu`, `auto`, `metal`, `vulkan`). |
| `acceleration.benchmark` | [Compare warm ONNX latency and kernel placement](../sdks/INFERENCE.md#measure-an-onnx-graph) with `modelPath`, `workload` and `scratchPath`. |
| `acceleration.providers`, `acceleration.probe` | List available providers or test a specific ONNX file using its `modelPath` and an [acceleration policy](../sdks/INFERENCE.md#select-an-onnx-provider). |
| `document.extract`, `document.ingest` | Use `filePath` with an explicit `redactPII` choice. Ingestion also accepts reviewed page text. See [document import](../sdks/DOCUMENTS.md). |
| `embed` | `modelPath` and `text`. Returns a [normalized MiniLM vector](../sdks/models/language/README.md). |
| `translate` | `modelPath`, `text`, `source`, `target`, optional `maxTokens`. See [model requirements](../sdks/models/language/README.md#translation). |
| `ocr`, `vision.classify`, `vision.detect` | `modelPath`, `imagePath`, optional `minConfidence` and a `limit` for classification and detection. See [image formats and results](../sdks/models/vision/README.md). |
| `speech` | `modelPath`, `text`, new `outputPath`, optional `language` and `voice`. [Apache 2.0 Kokoro](../sdks/models/audio/README.md) saves 24 kHz WAV. MMS-TTS English is **non-commercial evaluation only (CC BY-NC 4.0)** and saves 16 kHz WAV. |
| `transcribe` | `modelPath`, `audioPath`, optional `language`. Returns [text and word times](../sdks/models/audio/README.md). |
| `vector.upsert`, `vector.search`, `vector.get`, `vector.remove`, `vector.clear`, `vector.stats` | Use `databasePath`, `modelId`, `embeddingDimensions`, optional `tableName`, `revision`, `preprocessing`. Supply `entries` with IDs and embeddings for upsert, `embedding` for search, `id` for get or remove.                                                                                                                                         |
| `rag.index`, `rag.remove`, `rag.retrieve`, `rag.answer`                                         | Use `databasePath` and optional `tableName`. Index accepts `id`, `text`, optional `metadata` and `chunkSize`. Remove uses `id`. Retrieval and answering take `question`, optional `limit`, `minSimilarity`, and `maxContextChars`. Answers quote matching passages by default. For generation supply `modelPath` as for `chat`. |

Use [hybrid search](retrieval/README.md#hybrid-search-with-the-sdk) by supplying the same `hybrid.modelPath` to document ingestion or indexing and to queries. SQLite persists document contents and metadata. The host controls file permissions and retention. Use the same model, preprocessing, revision and dimensions across clients. The [interoperability tests](sdk/tests/smoke.py) write through Python and reopen through other clients.
