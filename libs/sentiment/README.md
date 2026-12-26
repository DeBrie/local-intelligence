# @local-intelligence/sentiment

On-device sentiment analysis for React Native using DistilBERT-SST2 ONNX model. Privacy-first, no cloud dependencies.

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

The hosted graph requires `model.onnx.data` alongside it. See the [repair procedure](../../README.md#sentiment-model-repair) if the server returns HTTP 404.

### ONNX Runtime threading

Android and iOS select the intra-op thread count automatically. To set a fixed count for this model, call `await initialize({ intraOpNumThreads: 2 })`. Use an integer from 1 to 256. The setting applies to each new session, including reloads. Once the model is ready, `(await getModelStatus()).intraOpNumThreads` reports the override or `undefined` for automatic mode.

Repeated initialization keeps the existing configuration. To change the count, call `destroy()` first, then initialize again. Omit `intraOpNumThreads` to return to automatic mode.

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
