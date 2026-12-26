# Local Intelligence

Run AI models on device from React Native or a [standalone SDK](sdks/README.md). The shared Rust runtime supports chat, text embeddings, translation, OCR, image classification, object detection, speech synthesis and transcription. Once the models are installed, inference works offline.

- **React Native** — [Try a translation](#getting-started), [choose a feature package](#packages) or [run the Playground](#run-the-playground).
- **Standalone apps** — [Build from source](sdks/README.md) for Android (Kotlin or Java), iOS (Swift), Node.js (TypeScript), Python, Rust, C# or C++.
- **Runtime** — Explore the [architecture diagram](docs/architecture.md#implementation-today), [Rust request examples](rust/README.md#request-examples) and [cross-platform model tests](sdks/tests/README.md).

## Screenshots

The [Playground](apps/playground/src) has a demo for every React Native package. These Android screenshots show results from the built-in samples. [Run the app](#run-the-playground) on Android or iOS to try them. The web build shows screenshot previews of the eight new demos.

| Chat | Vision | OCR |
| :---: | :---: | :---: |
| <img src="assets/chat.png" width="260" alt="SmolLM2 answers a question about the capital of France." /> | <img src="assets/vision.png" width="260" alt="MobileNet identifies a golden retriever and YOLOX locates the dog." /> | <img src="assets/ocr.png" width="260" alt="PP-OCRv4 outlines and reads the lines on a sample train ticket." /> |

| Translation | Speech | Transcription |
| :---: | :---: | :---: |
| <img src="assets/translation.png" width="260" alt="OPUS-MT translates a question about the train station into Spanish." /> | <img src="assets/speech.png" width="260" alt="The speech demo reads a station announcement with a local English voice." /> | <img src="assets/transcription.png" width="260" alt="Wav2Vec2 transcribes a train announcement and timestamps each word." /> |

| Vector Store | RAG | Semantic search |
| :---: | :---: | :---: |
| <img src="assets/vector-store.png" width="260" alt="Cosine similarity ranks four outings by nature, art and food preferences." /> | <img src="assets/rag.png" width="260" alt="A question about bicycles returns an excerpt from the local rail guide with its source." /> | <img src="assets/semantic-search.png" width="260" alt="A query about building mobile apps ranks a React Native document first among eight samples." /> |

<details>
<summary>PII, sentiment, device capabilities and model management</summary>

| PII detection | PII redaction | Sentiment analysis |
| :---: | :---: | :---: |
| <img src="assets/PII-identifier.png" width="260" alt="The detector identifies a person and an address in a sample delivery instruction." /> | <img src="assets/PII-redactor.png" width="260" alt="The redactor masks a name, email address and phone number in a sample message." /> | <img src="assets/sentiment-analysis.png" width="260" alt="DistilBERT labels a product review positive and shows its confidence score." /> |

| Device capabilities | Model management |
| :---: | :---: |
| <img src="assets/core.png" width="260" alt="Core displays device capabilities and model cache size." /> | <img src="assets/model-management.png" width="260" alt="The model manager shows downloaded models and controls to initialize or delete them." /> |

</details>

## Getting started

Use React Native 0.76+ with the New Architecture enabled. The translation example uses the [core 0.3.0 API](libs/core/README.md#downloading-model-packages) in this checkout. If your npm release lacks `prepareDefaultModel`, follow the [source build instructions](rust/mobile/README.md#building-from-source).

```sh
npm install @local-intelligence/core
```

After installing core, run `pod install` in the iOS directory for iOS builds and rebuild the native app. The first call downloads and verifies the English-to-Spanish model (about 116 MB). Later calls reuse the cached files.

```ts
import { executeLocal, prepareDefaultModel } from '@local-intelligence/core';

export async function translateToSpanish(text: string) {
  const modelPath = await prepareDefaultModel('translate');
  return executeLocal({
    op: 'translate',
    source: 'en',
    target: 'es',
    text,
    modelPath,
  });
}
```

Call `await translateToSpanish('Open the door')` from an async handler. For other language pairs, see the [translation package](libs/translation/README.md).

## Packages

Install `@local-intelligence/core` once. Each React Native feature depends [only on core](docs/architecture.md#package-dependencies) within this workspace. The core npm package includes the Rust binaries, SQLite and sqlite-vec. For a source build, follow the [mobile build guide](rust/mobile/README.md).

| Package | Description | Model size |
| --- | --- | --- |
| [`@local-intelligence/core`](libs/core/README.md) | Model downloads, device capabilities and shared SDK requests | — |
| [`@local-intelligence/pii`](libs/pii/README.md) | PII detection and redaction with regex and BERT | ~114 MB |
| [`@local-intelligence/sentiment`](libs/sentiment/README.md) | Positive or negative sentiment with a configurable low-confidence fallback | ~268 MB |
| [`@local-intelligence/semantic-search`](libs/semantic-search/README.md) | Text embeddings and persistent search | System model on iOS, ~45 MB on Android |

### New React Native packages

The [demo screens](apps/playground/src/demos) use the default on-device models and installed speech voices. See each package guide for optional platform providers and their requirements.

| Package | Implementation |
| --- | --- |
| [`@local-intelligence/chat`](libs/chat/README.md) | Streaming SmolLM2 with cancellation |
| [`@local-intelligence/transcription`](libs/transcription/README.md) | English Wav2Vec2 transcription with word timestamps |
| [`@local-intelligence/ocr`](libs/ocr/README.md) | PP-OCRv4 text and line bounds from images or rasterized pages |
| [`@local-intelligence/vision`](libs/vision/README.md) | MobileNet classification and YOLOX object detection |
| [`@local-intelligence/translation`](libs/translation/README.md) | English to Spanish with OPUS-MT, platform packs for other pairs |
| [`@local-intelligence/vector-store`](libs/vector-store/README.md) | Persistent cosine search over precomputed vectors with optional sqlite-vec acceleration |
| [`@local-intelligence/rag`](libs/rag/README.md) | Local passage retrieval with sources and an optional streaming generator |
| [`@local-intelligence/speech`](libs/speech/README.md) | Interruptible text-to-speech using installed voices |

## Models

The [seven shared defaults](rust/sdk/src/defaults.json) cover chat, OCR, image classification, object detection, English transcription, English-to-Spanish translation and speech synthesis.

- **Standalone SDKs** — [Install the models](sdks/README.md#install-the-default-models) and pass their parent directory as `modelRoot`. For example, `python3 sdks/models/cdn.py --output ./models --only chat ocr` installs just chat and OCR.
- **React Native** — Core downloads models from `cdn.localintelligence.dev` and caches them for offline use. Chat, OCR, vision, transcription and translation automatically prepare supported defaults on first use. These packages also accept `provider: 'platform'` for device-specific engines.
- **Speech** — The [speech package](libs/speech/README.md) plays installed voices. For a WAV file, use [Kokoro through core or a standalone SDK](sdks/models/audio/README.md) with one of four US English voices. The separate MMS-TTS English fixture is **non-commercial evaluation only (CC BY-NC 4.0)** and requires explicit opt-in.

Model sizes include the external weights. The PII and sentiment graphs refer to distinct files that both have the name `model.onnx.data`. Keep each graph, its weights and its vocabulary together in a separate directory.

| Model | Use | Format | Size | Source |
| --- | --- | --- | --- | --- |
| `bert-small-pii` | PII | ONNX | 114 MB | [Gravitee BERT Small](https://huggingface.co/gravitee-io/bert-small-pii-detection) |
| `minilm-l6-v2` | Android semantic search | TFLite | 45 MB | [MiniLM](https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2) |
| `distilbert-sst2` | sentiment | ONNX | 268 MB | [DistilBERT SST-2](https://huggingface.co/distilbert/distilbert-base-uncased-finetuned-sst-2-english) |
| `smollm2-135m-instruct-int8` | chat | ONNX | 139.3 MB | [SmolLM2](sdks/models/chat/README.md) |
| `pp-ocrv4` | ocr | ONNX | 15.6 MB | [PaddleOCR via RapidOCR](sdks/models/vision/README.md) |
| `mobilenet-v2-12` | vision | ONNX | 14.0 MB | [MobileNet v2](sdks/models/vision/README.md) |
| `yolox` | vision | ONNX | 35.9 MB | [OpenCV Zoo YOLOX-S](sdks/models/vision/README.md) |
| `wav2vec2-base-960h-int8` | transcription | ONNX | 95.3 MB | [Wav2Vec2](sdks/models/audio/README.md) |
| `opus-mt-en-es-int8` | translation | ONNX | 116.1 MB | [OPUS-MT](sdks/models/language/README.md) |
| `kokoro-82m-v1-int8` | speech synthesis | ONNX | 94.5 MB | [Kokoro default](sdks/models/audio/README.md) |
| `kokoro-82m-v1-uint8` | speech synthesis | ONNX | 179.6 MB | [Kokoro alternative](sdks/models/audio/README.md) |

> **Embedding compatibility** — React Native semantic search uses 512-dimensional NLEmbedding vectors on iOS and 384-dimensional MiniLM vectors on Android. Rebuild the index from source text when switching between them. For the same model across platforms, use the shared SDK's `embed` operation with an explicit [ONNX MiniLM directory](sdks/models/language/README.md).

### Sentiment model repair

The published [sentiment weights](https://cdn.localintelligence.dev/models/distilbert-sst2/latest/model.onnx.data) belong alongside the 55,588-byte ONNX graph. To rebuild this specific export for a mirror or recovery, run `uv run --python 3.11 scripts/repair_sentiment.py`. The script checks the graph, vocabulary and upstream checkpoint hashes, then compares logits on five samples. It refuses to mix different exports.

The output is `dist/model-repair/distilbert-sst2/latest/model.onnx.data`. The script does not publish anything. Serve the file next to the exact graph and vocabulary on your model server. For local testing, initialize core with `cdnBaseUrl` pointing to a compatible server before initializing any feature.

### Model updates and memory

Version checks use the `version` field in hosted metadata. Without it, the API reports `unversioned` and cannot detect a newer copy automatically.

```ts
import { initialize, checkForModelUpdate, updateModel } from '@local-intelligence/core';

await initialize();
const id = 'bert-small-pii';
const { hasUpdate } = await checkForModelUpdate(id);
if (hasUpdate) {
  await updateModel(id);
}
```

PII, sentiment and semantic search can unload idle models under memory pressure. To release the semantic search model manually, call `await unloadModel()` from [semantic search](libs/semantic-search/README.md). To release idle shared SDK sessions, call `await executeLocal({ op: 'unload' })`.

## Run the Playground

Use Node.js 22.13+ and stable Rust with the [mobile targets](rust/mobile/README.md#building-from-source) for your platform. The Playground targets iOS 15.1+ and Android API 24+. Individual platform providers can require newer OS versions.

```sh
git clone https://github.com/DeBrie/local-intelligence.git
cd local-intelligence
npm ci
```

### Android

Set up [JDK 17, Android SDK 35 and the NDK](rust/mobile/README.md#android), start an emulator or connect a device, then run the following from the repository root.

```sh
npx nx run @local-intelligence/playground:run-android
```

### iOS

Install [Xcode and CocoaPods](rust/mobile/README.md#ios) on macOS. The first pod install downloads ONNX Runtime. Semantic search requires Apple's English sentence embedding, which some simulators lack.

```sh
(cd apps/playground/ios && pod install)
npx nx run @local-intelligence/playground:run-ios
```

### Try the samples

Choose a demo on the home screen and tap its action button. Allow network access for the first model download. Speech, Vector Store and RAG work without downloading weights.

- **Chat** — Edit the prompt or choose an example. Tap **Generate reply** to stream a response and **Stop** to interrupt it.
- **Translation** — Type an English phrase and translate it into Spanish.
- **OCR** and **Vision** — Read the sample ticket or classify the dog photo and see the detected regions.
- **Speech** and **Transcription** — Play or stop an announcement with an installed English voice, or transcribe a bundled WAV file and inspect word timings. The [sample files](apps/playground/SAMPLES.md) require no camera or microphone access.
- **Vector Store** — Enter three weights for nature, art and food. The demo writes four vectors to SQLite and ranks the trips by cosine similarity.
- **RAG** — Ask about tickets, bicycles or luggage. The demo returns quoted passages with sources from a small in-memory guide.

- **PII Redaction** or **Sentiment Analysis** — Download the model if needed and tap **Initialize**. Select a sample, then tap **Redact** or **Analyze Sentiment**.
- **Semantic Search** — Tap **Initialize**, **Index 8 Documents** and **Search**.

## Development

The Nx workspace contains the React Native packages, the demo app and the shared runtime.

```
local-intelligence/
├── libs/
│   ├── core/           # Native bridge and download manager
│   ├── pii/
│   ├── sentiment/
│   ├── semantic-search/
│   └── …               # Independent feature packages
├── rust/               # Tokenizer, runtime, retrieval and SDK bindings
├── sdks/               # Standalone mobile and host clients
├── apps/
│   └── playground/     # Interactive demos for all React Native packages
├── nx.json             # Nx configuration
└── package.json        # Root package.json
```

### Commands

```bash
# Build React Native packages
npm run build

# Run tests
npm run test

# Lint
npm run lint

# Run affected builds only
npm run affected:build

# Release (with conventional commits)
npm run release:dry  # Dry run
npm run release      # Actual release
```

### Verification

Run the [native regression checks](benchmarks/README.md) on a booted Android emulator with `npm run benchmark`. For a single suite, use `npm run benchmark:pii`, `npm run benchmark:sentiment` or `npm run benchmark:semantic`. The benchmark guide also covers iOS and model-free retrieval tests.

See the [performance measurements](benchmarks/perf/README.md), [Rust tests](rust/README.md#build-and-test) and [SDK parity suite](sdks/tests/README.md) for additional checks. The [contributing guide](CONTRIBUTING.md) covers commit conventions and pull requests.

## License

[MIT](LICENSE) © [Local Intelligence](https://github.com/DeBrie/local-intelligence)

All 11 packages on the [audited model CDN](sdks/models/CDN-LICENSES.md) use Apache 2.0 weights, which permit commercial use. When redistributing a model, include its `LICENSE.txt` and `NOTICE.txt` and identify any changes. Keep the BSD notice for MobileNet's class labels. Models from other sources have their own terms.
