# @local-intelligence/core

Local Intelligence runs AI on phones, desktops and servers using a shared Rust runtime. This package connects React Native apps on iOS and Android to that runtime. Use it to download models, check device capabilities and run tasks such as chat, translation and document search offline.

For Node.js, install [`@local-intelligence/sdk`](https://www.npmjs.com/package/@local-intelligence/sdk). For native Android, iOS, Python, .NET, C++ or Rust, [choose an SDK](https://github.com/DeBrie/local-intelligence#choose-an-sdk).

## Installation

For the source build, see [LocalAI and useDocument](https://github.com/DeBrie/local-intelligence/blob/main/sdks/LOCAL-AI.md) for model selection, cancellable setup and reviewed pages.

Use React Native 0.76 or later with the New Architecture enabled.

```bash
npm install @local-intelligence/core
```

Run `pod install` for iOS and rebuild the app after installation. The first iOS pod install downloads Microsoft’s pinned ONNX Runtime from NuGet and verifies its checksum. The package includes the Rust binaries and Swift and Kotlin bindings. SQLite and sqlite-vec are built in. Developers building this repository from source can follow the [mobile build guide](https://github.com/DeBrie/local-intelligence/blob/main/rust/mobile/README.md).

## Shared local SDK

Use `executeLocal` and `streamLocal` with trusted absolute paths to files your app has already prepared. The [model guide](https://github.com/DeBrie/local-intelligence/blob/main/sdks/README.md#what-runs-locally) covers chat, embeddings, OCR, vision, translation, speech synthesis and transcription. These requests do not need a download token or `initialize()`. The `LocalRequest` and `LocalResponses` types match the standalone TypeScript SDK.

```ts
import { executeLocal, streamLocal } from '@local-intelligence/core';

const embedding = await executeLocal({
  op: 'embed', text: 'Open the door', modelPath: miniLmDirectory,
});
const answer = await streamLocal(
  { op: 'chat', prompt: 'What is the capital of France?', modelPath: chatDirectory },
  (fragment) => {
    appendToMessage(fragment);
    return true;
  },
);
```

Return false from the listener to cancel generation. React Native delivers fragments asynchronously and rejects the promise on cancellation. Use `await executeLocal({ op: 'unload' })` to release idle SDK sessions.

## Downloading model packages

On iOS and Android, `prepareDefaultModel` initializes Core, checks for a complete cached installation, and downloads the model only when needed. Subsequent requests work offline. To customize the CDN or cache directory, call `initialize(config)` before the first request.

```ts
import {
  executeLocal, prepareDefaultModel,
} from '@local-intelligence/core';

const modelPath = await prepareDefaultModel('translate');
const translation = await executeLocal({
  op: 'translate', text: 'Open the door', source: 'en', target: 'es', modelPath,
});
```

| Operation | Default model ID | Returned path |
| --- | --- | --- |
| `chat` | `smollm2-135m-instruct-int8` | Directory |
| `vision.classify` | `mobilenet-v2-12` | Directory |
| `vision.detect` | `yolox` | Directory |
| `ocr` | `pp-ocrv4` | Directory |
| `transcribe` | `wav2vec2-base-960h-int8` | Directory |
| `translate` | `opus-mt-en-es-int8` | Directory |
| `speech` | `kokoro-82m-v1-int8` | ONNX file |

Core verifies each file's size and SHA-256 against the CDN manifest before installing the package. Progress covers all files, including `LICENSE.txt` and `NOTICE.txt`. A failed download leaves a previous installation available. Status checks the cached manifest and file sizes without rehashing the weights.

If you manage the files yourself, pass `modelRoot` to resolve these operations from `<modelRoot>/<default model ID>/`. For example, `{ op: 'chat', prompt: 'Hello', modelRoot: '/models' }` uses `/models/smollm2-135m-instruct-int8/`. Supply only one of `modelRoot` or `modelPath`. The shared [model manager](https://github.com/DeBrie/local-intelligence/blob/main/sdks/MODELS.md) also supports portable embeddings under `modelRoot/minilm-onnx` in 0.4.0. Use `verifyCachedModel(id)` to check a downloaded native package against the pinned catalog.

## Model licences

The [CDN model audit](https://github.com/DeBrie/local-intelligence/blob/main/sdks/models/CDN-LICENSES.md) covers all 11 packages, including the seven portable defaults. Their Apache 2.0 terms permit commercial use. When distributing the models with an app, include the licence and applicable attribution in the app's third-party notices. The package includes `model-notices/LICENSE.txt` and model-specific notices. All seven portable defaults install both files with the model. The MobileNet notice also includes the BSD-3-Clause terms for its labels.

## Downloadable speech models

Core supports [Kokoro INT8 and UINT8](https://github.com/DeBrie/local-intelligence/blob/main/sdks/models/audio/README.md) under Apache 2.0 for commercial use. Use `downloadModel('kokoro-82m-v1-int8')` after initialization and pass the returned path to `executeLocal` with `op: 'speech'` and a new WAV output path. Choose `af_heart`, `af_bella`, `am_michael` or `am_fenrir`. The separate MMS-TTS English fixture is **non-commercial evaluation only (CC BY-NC 4.0)**. Installed system voices are independent of these models.

## Features

- **Rust runtime** - Shared tokenization, PII and sentiment inference, vector storage and retrieval

- **Model Management** - Download, cache, and update ML models
- **Hardware Detection** - Detect device capabilities and acceleration support
- **Memory Management** - Automatic model unloading under memory pressure

## Usage

```typescript
import { initialize, getDeviceCapabilities, downloadModel, getModelStatus, checkForModelUpdate } from '@local-intelligence/core';

await initialize();
// Check device capabilities
const capabilities = await getDeviceCapabilities();
console.log(capabilities.hasNPU); // iOS Neural Engine
console.log(capabilities.supportedDelegates.includes("nnapi")); // Android NNAPI

// Download a model
await downloadModel('distilbert-sst2', (progress) => {
  console.log(`${progress.progress * 100}%`);
});

// Check model status
const status = await getModelStatus('distilbert-sst2');
console.log(status.state); // 'ready' | 'downloading' | 'not_downloaded'
```

## Platform Support

| Platform | Minimum Version |
| -------- | --------------- |
| iOS      | 15.0            |
| Android  | API 24          |

## License

MIT
