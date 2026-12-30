# Local Intelligence

Local Intelligence is a cross-platform SDK for running AI on phones, desktops and servers. A shared Rust runtime handles inference and retrieval. Once you install the models, your app can work offline and keep prompts, documents, images and audio on the device.

- **Text** — Stream chat responses, translate text, [detect and redact personal information (PII)](#pii-and-sentiment) and analyse sentiment.
- **Images and audio** — Read text in images, classify photos, locate objects, transcribe speech and synthesise voices.
- **Search and retrieval** — [Find images by text or another photo](sdks/VISUAL.md#search-images-by-text-or-another-image), search vectors in SQLite and answer questions with citations from local documents.

[Interactive demo and guides](https://debrie.github.io/local-intelligence/) · [Install](#install) · [Try it locally](#getting-started) · [Explore models](#models) · [See the Playground](#screenshots) · [Read the API reference](rust/README.md#request-examples)

SDK 0.2.1 and React Native 0.4.0 add [scanned PDF import and redaction](sdks/DOCUMENTS.md), [enhanced PII masking](sdks/DOCUMENTS.md#protect-a-text-string), [hybrid search with optional evidence checks](rust/retrieval/README.md#require-evidence-before-generation), [structured replies and semantic tool selection](sdks/INFERENCE.md#semantic-tool-routing) and [ONNX hardware benchmarks](sdks/INFERENCE.md#measure-an-onnx-graph). Optional source builds enable [mobile GGUF chat with Android Vulkan or Apple Metal acceleration](rust/mobile/README.md#optional-gguf-chat).

Evaluate [retrieval and PII](benchmarks/accuracy/README.md) or [tool selection](benchmarks/accuracy/tools/README.md) on public datasets. Measure sustained performance, thermal state and battery use on [Android](sdks/tests/README.md#sustained-android-inference) and [Apple devices](benchmarks/energy/apple/README.md).

<a id="choose-an-sdk"></a>

## Additional capabilities in the source checkout

Use [encrypted indexes](rust/retrieval/README.md#encrypted-indexes), [field-level citations](sdks/DOCUMENTS.md#extract-labeled-fields-with-citations), [device-aware model setup](sdks/MODELS.md#choose-a-chat-model-for-the-device) and [streaming transcription](sdks/models/audio/README.md#incremental-transcription). Build the [Flutter mobile archive](sdks/flutter/README.md) or [browser package](sdks/web/README.md) for local inference. Check the installed native backends with [doctor](sdks/MODELS.md#check-compatibility-before-installing).

For optional services, see the [local OpenAI-compatible server](sdks/SERVER.md) and [self-hosted fleet manager](tools/fleet/README.md). See [vision and image generation](sdks/VISUAL.md) for native photo questions and Python image generation, and [LoRA](sdks/INFERENCE.md#apply-a-local-lora-adapter) for local adapters. See the [capability review](docs/capabilities.md) for measured results, platform limits and the RunAnywhere comparison.

## Install

The Node.js and React Native examples use [verified GitHub release downloads](sdks/RELEASE-DOWNLOADS.md). Installing unpinned React Native packages from npm can select an older Core to satisfy feature dependencies.

Choose your language and use **one** of the commands or setup options in its row. Follow the language link for platform requirements and a working example.

| Language or platform | Package manager | Install |
| --- | --- | --- |
| [Python](sdks/README.md#python) | pip · uv · Poetry | `python3 -m pip install local-intelligence-sdk`<br>`uv add local-intelligence-sdk`<br>`poetry add local-intelligence-sdk` |
| [JavaScript / TypeScript · Node.js](sdks/README.md#typescript) | npm · pnpm · Yarn · Bun | `npm install https://github.com/DeBrie/local-intelligence/releases/download/0.2.1/local-intelligence-sdk-0.2.1.tgz`<br>`pnpm add https://github.com/DeBrie/local-intelligence/releases/download/0.2.1/local-intelligence-sdk-0.2.1.tgz`<br>`yarn add https://github.com/DeBrie/local-intelligence/releases/download/0.2.1/local-intelligence-sdk-0.2.1.tgz`<br>`bun add https://github.com/DeBrie/local-intelligence/releases/download/0.2.1/local-intelligence-sdk-0.2.1.tgz` |
| [React Native](#react-native-packages) | npm · pnpm · Yarn · Bun | `npm install @local-intelligence/core@0.4.0`<br>`pnpm add @local-intelligence/core@0.4.0`<br>`yarn add @local-intelligence/core@0.4.0`<br>`bun add @local-intelligence/core@0.4.0` |
| [Kotlin / Java · Android](sdks/README.md#android) | Gradle · Maven Central | Add `implementation("dev.localintelligence:local-intelligence:0.2.1")` to your app’s dependencies. |
| [Swift · iOS](sdks/README.md#ios) | Swift Package Manager | Add `https://github.com/DeBrie/local-intelligence.git` at exact version `0.2.1` and link `LocalIntelligence`. |
| [C# · .NET](sdks/README.md#c-net) | NuGet | `dotnet add package LocalIntelligence` |
| [Rust](sdks/README.md#rust) | Cargo | `cargo add local-intelligence-sdk --features full` |
| [C++](sdks/README.md#c-cmake) | CMake | Extract the [archive for your platform](https://github.com/DeBrie/local-intelligence/releases/tag/0.2.1) and link `LocalIntelligence::SDK`. |

For React Native, add the [feature packages](#react-native-packages) you need, run `pod install` in the `ios` directory for iOS, then rebuild your app.

Model weights are separate. [Try local search](#getting-started) without a download, or [install a model](#models) for inference. All SDKs use the same [request format](rust/README.md#request-examples).

The [cross-platform tests](sdks/tests/README.md) run the same requests through each client and compare results. The [architecture diagram](docs/architecture.md#implementation-today) shows where the bindings, models and storage fit together.

## Getting started

The Node.js commands below use the verified SDK 0.2.1 download. Install matching Core and feature archives together.

### Ask a question with one command

On macOS or Linux with Node.js 22+, try a two-page agreement and get a quote from page 2. The temporary SQLite index is removed after the command finishes. No models or API keys are needed.

```sh
npx --yes https://github.com/DeBrie/local-intelligence/releases/download/0.2.1/local-intelligence-sdk-0.2.1.tgz demo
```

[Strict answers](rust/retrieval/README.md#strict-answers-with-verbatim-citations) use `answerMode: "strict"` to return a verbatim quote or `no_match`. Check the quote against the question. Matching terms alone cannot establish that a passage supports a conclusion.

To prepare OCR, PII masking and semantic search (153 MB), run either command below. Both verify the same files. See [model setup](sdks/MODELS.md) for offline checks and individual downloads.

```sh
npx --yes https://github.com/DeBrie/local-intelligence/releases/download/0.2.1/local-intelligence-sdk-0.2.1.tgz setup documents --root ./models
uvx --from 'local-intelligence-sdk[onnx]==0.2.1' local-intelligence setup documents --root ./models
```

### Index in Python and search in Node.js

Save a passage from a rail guide with Python, then open the same SQLite file from Node.js. This example retrieves a quote and its source without downloading a model or starting a server.

On macOS arm64 or Linux x64, start in an empty project with a Python virtual environment and Node.js 22+. Install the two published SDKs.

```sh
python3 -m pip install local-intelligence-sdk
npm install https://github.com/DeBrie/local-intelligence/releases/download/0.2.1/local-intelligence-sdk-0.2.1.tgz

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

The [shared model manager](sdks/MODELS.md) can list, install and verify models, load them for use, release sessions and remove files.

### Translate a sentence offline

Download just the English-to-Spanish model (about 116 MB).

```sh
npx --yes https://github.com/DeBrie/local-intelligence/releases/download/0.2.1/local-intelligence-sdk-0.2.1.tgz setup translate --root ./models
```

Mobile builds include ONNX Runtime. For Python, install `python3 -m pip install 'local-intelligence-sdk[onnx]'` to discover the runtime automatically. Other desktop clients use `ORT_DYLIB_PATH` pointing to an ONNX Runtime shared library supporting API 20.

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

Use `setup defaults` instead of `setup translate` to install all [seven default models](rust/sdk/src/defaults.json) (about 511 MB). The runtime selects an ONNX model by operation. Pass `modelPath` to choose a specific model instead. For text embeddings, supply a separate [ONNX MiniLM directory](sdks/models/language/README.md).

| Model | Use | Operation | Size | Source |
| --- | --- | --- | --- | --- |
| `smollm2-135m-instruct-int8` | chat | `chat` | 139.3 MB | [SmolLM2](sdks/models/chat/README.md) |
| `pp-ocrv4` | OCR | `ocr` | 15.6 MB | [PaddleOCR via RapidOCR](sdks/models/vision/README.md) |
| `mobilenet-v2-12` | image classification | `vision.classify` | 14.0 MB | [MobileNet v2](sdks/models/vision/README.md) |
| `yolox` | object detection | `vision.detect` | 35.9 MB | [OpenCV Zoo YOLOX-S](sdks/models/vision/README.md) |
| `wav2vec2-base-960h-int8` | transcription | `transcribe` | 95.3 MB | [Wav2Vec2](sdks/models/audio/README.md) |
| `opus-mt-en-es-int8` | translation | `translate` | 116.1 MB | [OPUS-MT](sdks/models/language/README.md) |
| `kokoro-82m-v1-int8` | speech synthesis | `speech` | 94.5 MB | [Kokoro default](sdks/models/audio/README.md) |

### Additional models

With a CLI built from this checkout, run `local-intelligence hf Xenova/all-MiniLM-L6-v2` to list files in a public Hugging Face repository. Add `onnx/model_quantized.onnx vocab.txt` to download the MiniLM embedding model. Pass the returned `modelPath` to `embed`. See [direct Hugging Face downloads](sdks/MODELS.md#download-from-hugging-face) for revision pinning and offline verification.

The Playground’s [Model Management](#device-and-model-settings) screen lists CDN packages for the current platform, including PII, sentiment and the seven defaults. Android also offers MiniLM for semantic search. For other clients, see the [SDK model guide](sdks/README.md#what-runs-locally).

| Model | Use | Format | Size | Source |
| --- | --- | --- | --- | --- |
| `bert-small-pii` | PII | ONNX | 114 MB | [Gravitee BERT Small](https://huggingface.co/gravitee-io/bert-small-pii-detection) |
| `distilbert-sst2` | sentiment | ONNX | 268 MB | [DistilBERT SST-2](https://huggingface.co/distilbert/distilbert-base-uncased-finetuned-sst-2-english) |
| `clip-vit-base-patch32-int8` | image and text search (source build) | ONNX | 155.8 MB | [CLIP ViT-B/32](sdks/VISUAL.md#search-images-by-text-or-another-image) |
| `minilm-onnx` | cross-platform text embeddings | ONNX | 23.2 MB | [MiniLM ONNX](sdks/models/language/README.md) |
| `minilm-l6-v2` | Android semantic search | TFLite | 45 MB | [MiniLM](https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2) |
| `kokoro-82m-v1-uint8` | speech synthesis | ONNX | 179.6 MB | [Kokoro alternative](sdks/models/audio/README.md) |

- **PII and sentiment** use separate files named `model.onnx.data`. Keep each graph, its weights and its vocabulary together in `modelRoot/<id>/latest`. The sizes above include the weights. See [sentiment model repair](#sentiment-model-repair) if the weights are missing from your mirror.
- **Semantic search** in React Native uses 512-dimensional NLEmbedding vectors on iOS and 384-dimensional MiniLM vectors on Android. Rebuild the index from source text when switching between them. To use the same model across platforms, call `embed` with an [ONNX MiniLM directory](sdks/models/language/README.md).
- **Speech synthesis** with Kokoro supports four US English voices. The separate [MMS-TTS English evaluation fixture](sdks/models/audio/README.md) is **non-commercial evaluation only (CC BY-NC 4.0)** and requires explicit opt-in.

## Screenshots

In **Ask a ticket**, run OCR on the sample ticket, then ask which platform to use. The Playground indexes the recognized text in memory and shows a matching passage with its source. It discards the temporary index after each question.

[Run the Playground](#run-the-playground) on Android or iOS to try these examples. The screenshots show the earlier Android layout. Follow the links above each image for API examples.

[PII and sentiment](#pii-and-sentiment) · [Chat and images](#chat-and-images) · [Translation and audio](#translation-and-audio) · [Search and retrieval](#search-and-retrieval) · [Device and model settings](#device-and-model-settings)

### PII and sentiment

Choose either demo under **Language**. Opening it checks local storage. The first action downloads any missing model and loads it automatically. Tap **Manage models** to verify, unload or remove the package.

- In **PII Redaction**, choose **Delivery** and tap **Detect** to find the name and address in a delivery instruction. Switch to **Contact** and tap **Redact** to mask the contact details.
- In **Sentiment Analysis**, choose a review and tap **Analyze sentiment** to see both scores. The demo displays neutral when neither score reaches 70%.

| [PII detection](libs/pii/README.md) | [PII redaction](libs/pii/README.md) | [Sentiment analysis](libs/sentiment/README.md) |
| :---: | :---: | :---: |
| <img src="assets/PII-identifier.png" width="260" alt="The detector identifies a person and an address in a sample delivery instruction." /> | <img src="assets/PII-redactor.png" width="260" alt="The redactor masks a name, email address and phone number in a sample message." /> | <img src="assets/sentiment-analysis.png" width="260" alt="DistilBERT labels a product review positive and shows its confidence score." /> |

### Chat and images

In **Chat**, tap **Generate reply** to watch the answer appear and **Stop** to interrupt it. Try **Vision** to locate the dog in a photo or **OCR** to read the lines on a train ticket.

In [**Image Search**](apps/playground/SAMPLES.md#image-search), try “a pet with fur” on six sample photos or choose up to 24 of your own. Tap a photo to search for similar images. CLIP downloads 156 MB on first use and runs locally.

| [Chat](libs/chat/README.md) | [Vision](libs/vision/README.md) | [OCR](libs/ocr/README.md) |
| :---: | :---: | :---: |
| <img src="assets/chat.png" width="260" alt="SmolLM2 answers a question about the capital of France." /> | <img src="assets/vision.png" width="260" alt="MobileNet identifies a golden retriever and YOLOX locates the dog." /> | <img src="assets/ocr.png" width="260" alt="PP-OCRv4 outlines and reads the lines on a sample train ticket." /> |

### Translation and audio

Translate a question into Spanish, play a station announcement with an installed voice or transcribe a WAV file and inspect the timing of each word. The [bundled samples](apps/playground/SAMPLES.md) need no camera or microphone access.

| [Translation](libs/translation/README.md) | [Speech](libs/speech/README.md) | [Transcription](libs/transcription/README.md) |
| :---: | :---: | :---: |
| <img src="assets/translation.png" width="260" alt="OPUS-MT translates a question about the train station into Spanish." /> | <img src="assets/speech.png" width="260" alt="The speech demo reads a station announcement with a local English voice." /> | <img src="assets/transcription.png" width="260" alt="Wav2Vec2 transcribes a train announcement and timestamps each word." /> |

### Search and retrieval

- In **Vector Store**, select **Nature** and tap **Search vectors**. Try **Food** to see how the same four trips rank with a different preference.
- **RAG** answers “When can bicycles travel free?” with a quote and its source from the local rail guide.
- In **Semantic Search**, tap **Initialize**, **Index 8 Documents** and **Search** to find documents by meaning.

| [Vector Store](libs/vector-store/README.md) | [RAG](libs/rag/README.md) | [Semantic Search](libs/semantic-search/README.md) |
| :---: | :---: | :---: |
| <img src="assets/vector-store.png" width="260" alt="Cosine similarity ranks four outings by nature, art and food preferences." /> | <img src="assets/rag.png" width="260" alt="A question about bicycles returns an excerpt from the local rail guide with its source." /> | <img src="assets/semantic-search.png" width="260" alt="A query about building mobile apps ranks a React Native document first among eight samples." /> |

### Device and model settings

- Open **Device capabilities** under **Utilities** to check device RAM, hardware support and the size of the model cache.
- Tap **Models** on the home screen to open **Model Management**. Download or verify a package, remove it from disk, or release idle SDK sessions while keeping downloads available offline.

| [Device capabilities](libs/core/README.md#usage) | [Model management](#model-updates-and-memory) |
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

Choose a [demo](#screenshots) on the home screen. For a first run without a model download, try **Vector Store**, **RAG** or **Speech** with an installed voice. Other demos may need network access to download a model before they can run offline.

The web build shows previews of chat, vision, image search, OCR, translation, speech, transcription, vector search and RAG. Use the [mobile app](apps/playground/src) to run those demos on device.

<a id="packages"></a>

## React Native packages

The React Native integration uses [core](libs/core/README.md) for shared SDK requests, model downloads and device capabilities. Install only the feature packages your app uses. Each feature [depends only on core](docs/architecture.md#package-dependencies) within this workspace. Core ships the Rust binaries, SQLite and sqlite-vec.

Use React Native 0.76+ with the New Architecture enabled. To add PII redaction and sentiment analysis, set the release URL and choose one command.

```sh
base=https://github.com/DeBrie/local-intelligence/releases/download/v0.4.0
```

```sh
npm install "$base/local-intelligence-core-0.4.0.tgz" "$base/local-intelligence-pii-0.4.0.tgz" "$base/local-intelligence-sentiment-0.4.0.tgz"
```

```sh
pnpm add "$base/local-intelligence-core-0.4.0.tgz" "$base/local-intelligence-pii-0.4.0.tgz" "$base/local-intelligence-sentiment-0.4.0.tgz"
```

```sh
yarn add "$base/local-intelligence-core-0.4.0.tgz" "$base/local-intelligence-pii-0.4.0.tgz" "$base/local-intelligence-sentiment-0.4.0.tgz"
```

```sh
bun add "$base/local-intelligence-core-0.4.0.tgz" "$base/local-intelligence-pii-0.4.0.tgz" "$base/local-intelligence-sentiment-0.4.0.tgz"
```

For iOS, run `pod install` from the `ios` directory. Rebuild the native app after adding packages. See the [PII](libs/pii/README.md#usage) and [sentiment](libs/sentiment/README.md#usage) examples for first use.

<details>
<summary>Translate with React Native core</summary>

The translation example uses the [core 0.4.0 API](libs/core/README.md#downloading-model-packages). The first call downloads and verifies the English-to-Spanish model (about 116 MB). Later calls reuse the cached files.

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
| [`@local-intelligence/vision`](libs/vision/README.md) | CLIP image embeddings in source builds, MobileNet classification and YOLOX object detection |
| [`@local-intelligence/translation`](libs/translation/README.md) | English to Spanish with OPUS-MT, platform packs for other pairs |
| [`@local-intelligence/vector-store`](libs/vector-store/README.md) | Persistent cosine search over precomputed vectors with optional sqlite-vec acceleration |
| [`@local-intelligence/rag`](libs/rag/README.md) | Local passage retrieval with sources and an optional streaming generator |
| [`@local-intelligence/speech`](libs/speech/README.md) | Interruptible text-to-speech using installed voices |

Chat, OCR, vision, transcription and translation automatically prepare supported default models on first use. These packages also accept `provider: 'platform'` for device-specific engines. The speech package plays installed voices. For a WAV file, use [Kokoro](sdks/models/audio/README.md) through core.

</details>

### Model updates and memory

To manage downloads in the Playground, open [Device and model settings](#device-and-model-settings). In your own app, use the [Core API](libs/core/README.md#downloading-model-packages).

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

### Sentiment model repair

The published [sentiment weights](https://cdn.localintelligence.dev/models/distilbert-sst2/latest/model.onnx.data) belong alongside the 55,588-byte ONNX graph. To rebuild this specific export for a mirror or recovery, run `uv run --python 3.11 scripts/repair_sentiment.py`. The script checks the graph, vocabulary and upstream checkpoint hashes, then compares logits on five samples. It refuses to mix different exports.

The output is `dist/model-repair/distilbert-sst2/latest/model.onnx.data`. The script does not publish anything. Serve the file next to the exact graph and vocabulary on your model server. For local testing, initialize core with `cdnBaseUrl` pointing to a compatible server before initializing any feature.

## Contributors

Thank you to everyone who helps improve Local Intelligence, whether through code, tests, documentation, reviews or issue reports.

- [Repository contributors](https://github.com/DeBrie/local-intelligence/graphs/contributors): GitHub's live contribution history.
- [Merged pull requests](https://github.com/DeBrie/local-intelligence/pulls?q=is%3Apr+is%3Amerged): the people behind accepted changes.
- [Release notes](https://github.com/DeBrie/local-intelligence/releases): automatically credit merged pull request authors and recognise first-time contributors when GitHub generates the notes.

Want to contribute? See the [contributing guide](CONTRIBUTING.md).

## License

[MIT](LICENSE) © [Local Intelligence](https://github.com/DeBrie/local-intelligence)

All 11 packages on the [audited model CDN](sdks/models/CDN-LICENSES.md) use Apache 2.0 weights, which permit commercial use. When redistributing a model, include its `LICENSE.txt` and `NOTICE.txt` and identify any changes. Keep the BSD notice for MobileNet's class labels. Models from other sources have their own terms.
