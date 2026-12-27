# Local Intelligence

Local Intelligence is a cross-platform SDK for running AI on phones, desktops and servers. A shared Rust runtime handles inference and retrieval. Once you install the models, your app can work offline and keep prompts, documents, images and audio on the device.

- **Text** — Stream chat responses, translate text, detect personal information and analyse sentiment.
- **Images and audio** — Read text in images, classify photos, locate objects, transcribe speech and synthesise voices.
- **Search and retrieval** — Generate embeddings, search vectors in SQLite and answer questions with citations from local documents.

[Choose an SDK](#choose-an-sdk) · [Try it locally](#getting-started) · [Explore models](#models) · [See the Playground](#screenshots) · [Read the API reference](rust/README.md#request-examples)

## Choose an SDK

Each language binding accepts the same [requests](rust/README.md#request-examples). Start with the [published packages](sdks/README.md#install-a-package), then follow the guide for your language.

| SDK guide | Language | Integration |
| --- | --- | --- |
| [Android](sdks/README.md#android) | Kotlin, Java | Gradle module or AAR for API 24+ |
| [iOS](sdks/README.md#ios) | Swift | Swift package with XCFrameworks for iOS 15+ |
| [Python](sdks/README.md#python) | Python 3.9+ | Native extension or wheel |
| [Node.js](sdks/README.md#typescript) | TypeScript, JavaScript | Native addon for macOS and Linux |
| [.NET](sdks/README.md#c-net) | C# | Project reference or NuGet package for .NET 10 |
| [C++](sdks/README.md#c-cmake) | C++17 | CMake target with a header wrapper over the C ABI |
| [Rust](sdks/README.md#rust) | Rust | Cargo dependency with optional engine features |
| [React Native](#react-native-packages) | TypeScript, JavaScript | Core bridge and optional feature packages for Android and iOS |

The [cross-platform tests](sdks/tests/README.md) run the same requests through each client and compare results. The [architecture diagram](docs/architecture.md#implementation-today) shows where the bindings, models and storage fit together.

## Getting started

### Index in Python and search in Node.js

Save a passage from a rail guide with Python, then open the same SQLite file from Node.js. This example retrieves a quote and its source without downloading a model or starting a server.

On macOS arm64 or Linux x64, start in an empty project with a Python virtual environment and Node.js 22+. Install the two published SDKs.

```sh
python3 -m pip install local-intelligence-sdk
npm install @local-intelligence/sdk

python3 - <<'PYTHON'
import json
from local_intelligence_sdk import execute

execute(json.dumps({
    "op": "rag.index",
    "databasePath": "rail-guide.sqlite",
    "id": "rail-guide",
    "text": "Bicycles travel free on weekend trains."
}))
PYTHON

node <<'JS'
const { execute } = require('@local-intelligence/sdk');
const result = execute({
  op: 'rag.answer',
  databasePath: 'rail-guide.sqlite',
  question: 'When do bicycles travel free?'
});
console.log(result.answer);
console.log(result.sources[0].id);
JS
```

```text
[1] Bicycles travel free on weekend trains.
rail-guide
```

The index stores document text and metadata in `rail-guide.sqlite`. To generate an answer from the retrieved passages, [install the chat model](sdks/README.md#install-the-default-models) and pass `modelRoot` to `rag.answer`.

## Models

The [shared model manager](sdks/MODELS.md) in this checkout can list, install and verify models, load them for use, release sessions and remove files. It is new since the initial published packages. The following installer also works with those packages.

### Translate a sentence offline

Stay in your quickstart project and point the command below to a checkout of this repository. Install just the English-to-Spanish model (about 116 MB) with Python and curl. The [installer](sdks/models/cdn.py) verifies the files against pinned SHA-256 checksums.

```sh
python3 /path/to/local-intelligence/sdks/models/cdn.py --output ./models --only translate
```

Android and iOS builds include ONNX Runtime. On macOS and Linux, set `ORT_DYLIB_PATH` to an ONNX Runtime shared library supporting API 20 before starting the process.

Send this request through any SDK. Set `modelRoot` to the directory containing the installed model folders. On mobile, copy those folders into app storage and use the local path.

```json
{
  "op": "translate",
  "modelRoot": "./models",
  "source": "en",
  "target": "es",
  "text": "Where is the train station?"
}
```

The default OPUS-MT model returns **¿Dónde está la estación de tren?**

<details>
<summary>Run the request with the Node.js package from the quickstart</summary>

```sh
node <<'JS'
const { execute } = require('@local-intelligence/sdk');
const request = {
  op: 'translate', modelRoot: './models', source: 'en', target: 'es',
  text: 'Where is the train station?'
};
console.log(execute(request));
JS
```

</details>

### Available models

Omit `--only translate` to install all [seven default models](rust/sdk/src/defaults.json) (about 511 MB). The runtime selects an ONNX model by operation. Pass `modelPath` to choose a specific model instead. For embeddings, supply a separate [ONNX MiniLM directory](sdks/models/language/README.md).

| Model | Use | Operation | Size | Source |
| --- | --- | --- | --- | --- |
| `smollm2-135m-instruct-int8` | chat | `chat` | 139.3 MB | [SmolLM2](sdks/models/chat/README.md) |
| `pp-ocrv4` | OCR | `ocr` | 15.6 MB | [PaddleOCR via RapidOCR](sdks/models/vision/README.md) |
| `mobilenet-v2-12` | image classification | `vision.classify` | 14.0 MB | [MobileNet v2](sdks/models/vision/README.md) |
| `yolox` | object detection | `vision.detect` | 35.9 MB | [OpenCV Zoo YOLOX-S](sdks/models/vision/README.md) |
| `wav2vec2-base-960h-int8` | transcription | `transcribe` | 95.3 MB | [Wav2Vec2](sdks/models/audio/README.md) |
| `opus-mt-en-es-int8` | translation | `translate` | 116.1 MB | [OPUS-MT](sdks/models/language/README.md) |
| `kokoro-82m-v1-int8` | speech synthesis | `speech` | 94.5 MB | [Kokoro default](sdks/models/audio/README.md) |

<details>
<summary>Additional models, compatibility and sentiment model repair</summary>

The Playground’s [Model Management](#device-and-model-settings) screen lists CDN packages for the current platform, including PII, sentiment and the seven defaults. Android also offers MiniLM for semantic search. For other clients, see the [SDK model guide](sdks/README.md#what-runs-locally).

| Model | Use | Format | Size | Source |
| --- | --- | --- | --- | --- |
| `bert-small-pii` | PII | ONNX | 114 MB | [Gravitee BERT Small](https://huggingface.co/gravitee-io/bert-small-pii-detection) |
| `minilm-onnx` | cross-platform embeddings | ONNX | 23.2 MB | [MiniLM ONNX](sdks/models/language/README.md) |
| `minilm-l6-v2` | Android semantic search | TFLite | 45 MB | [MiniLM](https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2) |
| `distilbert-sst2` | sentiment | ONNX | 268 MB | [DistilBERT SST-2](https://huggingface.co/distilbert/distilbert-base-uncased-finetuned-sst-2-english) |
| `kokoro-82m-v1-uint8` | speech synthesis | ONNX | 179.6 MB | [Kokoro alternative](sdks/models/audio/README.md) |

Kokoro supports four US English voices. The separate [MMS-TTS English evaluation fixture](sdks/models/audio/README.md) is **non-commercial evaluation only (CC BY-NC 4.0)** and requires explicit opt-in.

Model sizes include external weights. PII and sentiment use different files named `model.onnx.data`. Keep each graph, its weights and its vocabulary together in a separate `modelRoot/<id>/latest` directory.

> **Embedding compatibility** — React Native semantic search uses 512-dimensional NLEmbedding vectors on iOS and 384-dimensional MiniLM vectors on Android. Rebuild the index from source text when switching between them. For the same model across platforms, use the shared SDK's `embed` operation with an explicit [ONNX MiniLM directory](sdks/models/language/README.md).

### Sentiment model repair

The published [sentiment weights](https://cdn.localintelligence.dev/models/distilbert-sst2/latest/model.onnx.data) belong alongside the 55,588-byte ONNX graph. To rebuild this specific export for a mirror or recovery, run `uv run --python 3.11 scripts/repair_sentiment.py`. The script checks the graph, vocabulary and upstream checkpoint hashes, then compares logits on five samples. It refuses to mix different exports.

The output is `dist/model-repair/distilbert-sst2/latest/model.onnx.data`. The script does not publish anything. Serve the file next to the exact graph and vocabulary on your model server. For local testing, initialize core with `cdnBaseUrl` pointing to a compatible server before initializing any feature.

</details>

## Screenshots

In **Ask a ticket**, run OCR on the sample ticket, then ask which platform to use. The Playground indexes the recognized text in memory and shows a matching passage with its source. It discards the temporary index after each question.

[Run the Playground](#run-the-playground) on Android or iOS to try these examples. The screenshots show the earlier Android layout.

| Chat | Vision | OCR |
| :---: | :---: | :---: |
| <img src="assets/chat.png" width="260" alt="SmolLM2 answers a question about the capital of France." /> | <img src="assets/vision.png" width="260" alt="MobileNet identifies a golden retriever and YOLOX locates the dog." /> | <img src="assets/ocr.png" width="260" alt="PP-OCRv4 outlines and reads the lines on a sample train ticket." /> |

| Translation | Speech | Transcription |
| :---: | :---: | :---: |
| <img src="assets/translation.png" width="260" alt="OPUS-MT translates a question about the train station into Spanish." /> | <img src="assets/speech.png" width="260" alt="The speech demo reads a station announcement with a local English voice." /> | <img src="assets/transcription.png" width="260" alt="Wav2Vec2 transcribes a train announcement and timestamps each word." /> |

| Vector Store | RAG | Semantic search |
| :---: | :---: | :---: |
| <img src="assets/vector-store.png" width="260" alt="Cosine similarity ranks four outings by nature, art and food preferences." /> | <img src="assets/rag.png" width="260" alt="A question about bicycles returns an excerpt from the local rail guide with its source." /> | <img src="assets/semantic-search.png" width="260" alt="A query about building mobile apps ranks a React Native document first among eight samples." /> |

### PII and sentiment

Choose either demo under **Language**. Opening it checks local storage. The first action downloads any missing model and loads it automatically. Tap **Manage models** to verify, unload or remove the package.

- In **PII Redaction**, choose **Delivery** and tap **Detect** to find the name and address in a delivery instruction. Switch to **Contact** and tap **Redact** to mask the contact details.
- In **Sentiment Analysis**, choose a review and tap **Analyze sentiment** to see both scores. The demo displays neutral when neither score reaches 70%.

| PII detection | PII redaction | Sentiment analysis |
| :---: | :---: | :---: |
| <img src="assets/PII-identifier.png" width="260" alt="The detector identifies a person and an address in a sample delivery instruction." /> | <img src="assets/PII-redactor.png" width="260" alt="The redactor masks a name, email address and phone number in a sample message." /> | <img src="assets/sentiment-analysis.png" width="260" alt="DistilBERT labels a product review positive and shows its confidence score." /> |

### Device and model settings

- Open **Device capabilities** under **Utilities** to check device RAM, hardware support and the size of the model cache.
- Tap **Models** on the home screen to open **Model Management**. Download or verify a package, remove it from disk, or release idle SDK sessions while keeping downloads available offline.

| Device capabilities | Model management |
| :---: | :---: |
| <img src="assets/core.png" width="260" alt="Core displays device capabilities and model cache size." /> | <img src="assets/model-management.png" width="260" alt="The model manager shows downloaded models and controls to initialize or delete them." /> |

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

<details>
<summary>Sample prompts and controls</summary>

- **Chat** — Edit the prompt or choose an example. Tap **Generate reply** to stream a response and **Stop** to interrupt it.
- **Translation** — Type an English phrase and translate it into Spanish.
- **OCR** and **Vision** — Read the sample ticket or classify the dog photo and see the detected regions.
- **Speech** and **Transcription** — Play or stop an announcement with an installed English voice, or transcribe a bundled WAV file and inspect word timings. The [sample files](apps/playground/SAMPLES.md) require no camera or microphone access.
- **Vector Store** — Enter three weights for nature, art and food. The demo writes four vectors to SQLite and ranks the trips by cosine similarity.
- **RAG** — Ask about tickets, bicycles or luggage. The demo returns quoted passages with sources from a small in-memory guide.
- **PII Redaction** or **Sentiment Analysis** — Select a sample, then tap **Redact** or **Analyze sentiment**. The first run prepares the local model.
- **Semantic Search** — Tap **Initialize**, **Index 8 Documents** and **Search**.

</details>

<a id="packages"></a>

## React Native packages

The React Native integration uses [core](libs/core/README.md) for shared SDK requests, model downloads and device capabilities. Install only the feature packages your app uses. Each feature [depends only on core](docs/architecture.md#package-dependencies) within this workspace. Core ships the Rust binaries, SQLite and sqlite-vec.

<details>
<summary>React Native installation and translation example</summary>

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

</details>

<details>
<summary>React Native feature packages and providers</summary>

| Package | Features |
| --- | --- |
| [`@local-intelligence/core`](libs/core/README.md) | Model downloads, device capabilities and shared SDK requests |
| [`@local-intelligence/pii`](libs/pii/README.md) | PII detection and redaction with regex and BERT |
| [`@local-intelligence/sentiment`](libs/sentiment/README.md) | Positive or negative sentiment with a configurable low-confidence fallback |
| [`@local-intelligence/semantic-search`](libs/semantic-search/README.md) | Text embeddings and persistent search |
| [`@local-intelligence/chat`](libs/chat/README.md) | Streaming SmolLM2 with cancellation |
| [`@local-intelligence/transcription`](libs/transcription/README.md) | English Wav2Vec2 transcription with word timestamps |
| [`@local-intelligence/ocr`](libs/ocr/README.md) | PP-OCRv4 text and line bounds from images or rasterized pages |
| [`@local-intelligence/vision`](libs/vision/README.md) | MobileNet classification and YOLOX object detection |
| [`@local-intelligence/translation`](libs/translation/README.md) | English to Spanish with OPUS-MT, platform packs for other pairs |
| [`@local-intelligence/vector-store`](libs/vector-store/README.md) | Persistent cosine search over precomputed vectors with optional sqlite-vec acceleration |
| [`@local-intelligence/rag`](libs/rag/README.md) | Local passage retrieval with sources and an optional streaming generator |
| [`@local-intelligence/speech`](libs/speech/README.md) | Interruptible text-to-speech using installed voices |

Chat, OCR, vision, transcription and translation automatically prepare supported default models on first use. These packages also accept `provider: 'platform'` for device-specific engines. The speech package plays installed voices. For a WAV file, use [Kokoro](sdks/models/audio/README.md) through core.

</details>

<details>
<summary>React Native model updates and memory</summary>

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

PII, sentiment and semantic search can unload idle models under memory pressure. In this checkout, all three features expose `await unloadModel()` to release one session and keep its download. The [PII and sentiment guide](sdks/MODELS.md#pii-and-sentiment-in-react-native) covers first use and sharing SDK folders. Core’s `await executeLocal({ op: 'unload' })` releases shared SDK sessions and the two BERT feature sessions.

</details>

## Development

```text
local-intelligence/
├── rust/               # Runtime, tokenizer, retrieval, SDK and mobile bridge
├── sdks/               # Language bindings, model installers and parity tests
├── libs/               # React Native core and feature packages
├── apps/playground/    # Interactive Android and iOS demos
└── benchmarks/         # Model quality and performance checks
```

### Commands

Run the [Rust workspace tests](rust/README.md#build-and-test) from the repository root. The [SDK verification guide](sdks/README.md#verify) covers host clients, Android and iOS.

```sh
cargo test --locked --manifest-path rust/Cargo.toml --workspace
```

<details>
<summary>React Native workspace commands</summary>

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

</details>

### Verification

Run the [native regression checks](benchmarks/README.md) on a booted Android emulator with `npm run benchmark`. For a single suite, use `npm run benchmark:pii`, `npm run benchmark:sentiment` or `npm run benchmark:semantic`. The benchmark guide also covers iOS and model-free retrieval tests.

See the [performance measurements](benchmarks/perf/README.md), [Rust tests](rust/README.md#build-and-test) and [SDK parity suite](sdks/tests/README.md) for additional checks. The [contributing guide](CONTRIBUTING.md) covers commit conventions and pull requests.

## License

[MIT](LICENSE) © [Local Intelligence](https://github.com/DeBrie/local-intelligence)

All 11 packages on the [audited model CDN](sdks/models/CDN-LICENSES.md) use Apache 2.0 weights, which permit commercial use. When redistributing a model, include its `LICENSE.txt` and `NOTICE.txt` and identify any changes. Keep the BSD notice for MobileNet's class labels. Models from other sources have their own terms.
