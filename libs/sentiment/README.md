# @local-intelligence/sentiment

Analyze a single review or a batch of messages on the device. DistilBERT SST-2 returns positive and negative scores for each text.

**React Native for iOS and Android** · [Node.js SDK](https://www.npmjs.com/package/@local-intelligence/sdk) · [All Local Intelligence SDKs](https://github.com/DeBrie/local-intelligence#choose-an-sdk)

## Installation

```bash
npm install @local-intelligence/sentiment @local-intelligence/core
```

## Features

- **On-device inference** - All processing happens locally
- **DistilBERT-SST2** - Production-grade sentiment classification
- **Batch analysis** - Analyze multiple texts efficiently
- **Caching** - Built-in result caching with bounded storage

## Usage

```typescript
import { initialize, downloadModel, waitForModel, analyze, destroy } from '@local-intelligence/sentiment';

// Initialize
await initialize();

// Download and load model (~268 MB)
await downloadModel((progress) => console.log(`${progress}%`));
await waitForModel();

// Analyze sentiment
const result = await analyze('I love this product!');
console.log(result.label); // 'positive'
console.log(result.confidence); // 0.95
console.log(result.scores); // { positive: 0.95, negative: 0.05, neutral: 0 }

// Cleanup
destroy();
```

SST-2 has two outputs. The scores are positive and negative probabilities and `neutral` is zero. When the highest probability is below `minConfidence`, the returned label is `defaultLabel` (neutral by default). Confidence still reports the highest binary probability.

The hosted graph requires `model.onnx.data` alongside it. See the [repair procedure](https://github.com/DeBrie/local-intelligence#sentiment-model-repair) if the server returns HTTP 404.

### Shared model management in 0.4.0

Version 0.4.0 adds `prepareModel()` and `unloadModel()`. The published 0.3.0 API above remains available. Preparation reuses installed files, downloads missing weights and waits for the model to load. Releasing the session keeps the files on disk.

```ts
import * as sentiment from '@local-intelligence/sentiment';

await sentiment.prepareModel();
try {
  const result = await sentiment.analyze('I loved this film!');
  console.log(result.label);
} finally {
  await sentiment.unloadModel();
  sentiment.cleanup();
}
```

Pass `{ autoDownload: false }` to `prepareModel` for offline-only use. Supply `modelRoot` to reuse a [verified SDK folder](https://github.com/DeBrie/local-intelligence/blob/main/sdks/MODELS.md#pii-and-sentiment-in-react-native). The optional second argument receives download progress from 0 to 100 for the React Native cache.

### ONNX Runtime threading

Android and iOS select the intra-op thread count automatically. To set a fixed count for this model, call `await initialize({ intraOpNumThreads: 2 })`. Use an integer from 1 to 256. The setting applies to each new session, including reloads. Once the model is ready, `(await getModelStatus()).intraOpNumThreads` reports the override or `undefined` for automatic mode.

In 0.4.0, `cleanup()` is an alias for `destroy()`. Unloading the model clears cached predictions. Repeated initialization keeps the existing configuration. To change the count, call `destroy()` first, then initialize again. Omit `intraOpNumThreads` to return to automatic mode.

## API

| Function                     | Description                |
| ---------------------------- | -------------------------- |
| `initialize(config?)`        | Initialize the module      |
| `downloadModel(onProgress?)` | Download the ONNX model    |
| `waitForModel(timeout?)`     | Wait for model to be ready |
| `analyze(text)`              | Analyze single text        |
| `analyzeBatch(texts)`        | Analyze multiple texts     |
| `getStats()`                 | Get analysis statistics    |
| `destroy()`                  | Cleanup subscriptions      |

## Platform Support

| Platform | Minimum Version |
| -------- | --------------- |
| iOS      | 15.0            |
| Android  | API 24          |

## License

MIT
