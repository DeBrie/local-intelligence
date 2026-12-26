# @local-intelligence

On-device AI for React Native — privacy-first, hardware-accelerated machine learning without cloud dependencies.

## Screenshots

<table>
  <tr>
    <td align="center">
      <img src="assets/core.png" width="250" alt="Core Demo" /><br />
      <b>Core Module</b><br />
      <sub>Device capabilities detection, hardware acceleration status, and model cache management</sub>
    </td>
    <td align="center">
      <img src="assets/sentiment-analysis.png" width="250" alt="Sentiment Analysis" /><br />
      <b>Sentiment Analysis</b><br />
      <sub>Binary classification with a configurable low-confidence fallback with confidence scores and score breakdown</sub>
    </td>
  </tr>
  <tr>
    <td align="center">
      <img src="assets/PII-identifier.png" width="250" alt="PII Detection" /><br />
      <b>PII Detection</b><br />
      <sub>Identify personal information including names, emails, and phone numbers with confidence scores</sub>
    </td>
    <td align="center">
      <img src="assets/PII-redactor.png" width="250" alt="PII Redaction" /><br />
      <b>PII Redaction</b><br />
      <sub>Automatically redact sensitive information while preserving text structure</sub>
    </td>
  </tr>
  <tr>
    <td align="center">
      <img src="assets/semantic-search.png" width="250" alt="Semantic Search" /><br />
      <b>Semantic Search</b><br />
      <sub>Vector embeddings with natural language queries and similarity-ranked results</sub>
    </td>
    <td align="center">
      <img src="assets/nx-graph.png" width="250" alt="Package Dependencies" /><br />
      <b>Monorepo Structure</b><br />
      <sub>Nx-managed packages with core as the shared dependency for all feature modules</sub>
    </td>
  </tr>
</table>

## Packages

| Package                               | Description                                                   | Size    | Model Size | Status     |
| ------------------------------------- | ------------------------------------------------------------- | ------- | ---------- | ---------- |
| `@local-intelligence/core`            | Native engine, model management, hardware detection           | 9.1 kB  | -          | ✅ MVP     |
| `@local-intelligence/pii`             | PII detection with Regex and BERT-ONNX on both platforms  | 11.1 kB | ~114 MB     | ✅ MVP     |
| `@local-intelligence/sentiment`       | Sentiment analysis with DistilBERT-SST2 ONNX (both platforms) | 9.2 kB  | ~268 MB     | ✅ MVP     |
| `@local-intelligence/semantic-search` | Text embeddings: NLEmbedding (iOS) / MiniLM TFLite (Android)  | 10.5 kB | ~45 MB     | ✅ MVP     |
| `@local-intelligence/chat`            | On-device LLM (Foundation Models / ExecuTorch)                | -       | -          | 🚧 Planned |

Inference runs on the device. Initial setup downloads model assets from `cdn.localintelligence.dev`. Persistent semantic search uses `@op-engineering/op-sqlite` with sqlite-vec.

## Models

Model sizes include the external weights. The PII and sentiment graphs refer to distinct files that both have the name `model.onnx.data`. Keep each graph, its weights and its vocabulary together in a separate directory.

| Model             | Package         | Format | Size  | Source                                                                                                                    |
| ----------------- | --------------- | ------ | ----- | ------------------------------------------------------------------------------------------------------------------------- |
| `bert-small-pii`  | pii             | ONNX   | 114 MB | [gravitee-io/bert-small-pii-detection](https://huggingface.co/gravitee-io/bert-small-pii-detection)                       |
| `minilm-l6-v2`    | semantic-search | TFLite | 45 MB | [sentence-transformers/all-MiniLM-L6-v2](https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2)                   |
| `distilbert-sst2` | sentiment       | ONNX   | 268 MB | [distilbert-base-uncased-finetuned-sst-2-english](https://huggingface.co/distilbert-base-uncased-finetuned-sst-2-english) |

> **⚠️ Cross-Platform Note:** iOS semantic-search uses Apple's NLEmbedding (512-dim) while Android uses MiniLM-L6-v2 TFLite (384-dim). Embeddings are **not compatible across platforms** - indexes built on one platform cannot be searched from another.

## Sentiment model repair

The published [sentiment weights](https://cdn.localintelligence.dev/models/distilbert-sst2/latest/model.onnx.data) belong alongside the 55,588-byte ONNX graph. To rebuild this specific export for a mirror or recovery, run `uv run --python 3.11 scripts/repair_sentiment.py`. The script checks the graph, vocabulary and upstream checkpoint hashes, then compares logits on five samples. It refuses to mix different exports.

The output is `dist/model-repair/distilbert-sst2/latest/model.onnx.data`. The script does not publish anything. Serve the file next to the exact graph and vocabulary on your model server. For local testing, initialize core with `cdnBaseUrl` pointing to a compatible server before initializing any feature.

## Features

### Model Version Tracking

Version checks use the `version` field in hosted metadata. Without this field, the API reports `unversioned` and cannot detect a newer copy automatically.

```typescript
import { initialize, checkForModelUpdate, updateModel } from '@local-intelligence/core';

await initialize();
// Check if update available
const { hasUpdate, currentVersion, latestVersion } = await checkForModelUpdate('bert-small-pii');

// Update to latest version
if (hasUpdate) {
  const { path, version } = await updateModel('bert-small-pii', (progress) => {
    console.log(`Downloading: ${progress.progress * 100}%`);
  });
}
```

### Memory Pressure Handling

Models are automatically unloaded when:

- **iOS**: System sends memory warning and model idle > 30 seconds
- **Android**: `onTrimMemory` called with moderate+ level and model idle

Manual unload:

```typescript
import { unloadModel } from '@local-intelligence/semantic-search';
await unloadModel(); // Frees memory immediately
```

### Accuracy Benchmarks

Run the [native checks](benchmarks/README.md) with a booted Android emulator. Each suite uses a small set of sample inputs.

```bash
npm run benchmark:pii      # PII detection (target: F1 > 0.80)
npm run benchmark:sentiment # Sentiment analysis (target: accuracy > 0.88)
npm run benchmark:semantic  # Semantic search (target: Spearman > 0.70)
```

See `benchmarks/README.md` for details.

## Getting Started

### Prerequisites

- Node.js 22.13+ (required for the SQLite integration tests)
- React Native 0.76+ (New Architecture required)
- Xcode and CocoaPods (for iOS)
- Android Studio (for Android)

### Installation

```bash
# Clone the repository
git clone https://github.com/local-intelligence/local-intelligence.git
cd local-intelligence

# Install dependencies
npm ci

# iOS: Install pods
cd apps/playground/ios && pod install && cd ../../..

# Run the playground app
npx nx run @local-intelligence/playground:run-ios
# or
npx nx run @local-intelligence/playground:run-android
```

## Development

This is an Nx monorepo with the following structure:

```
local-intelligence/
├── libs/
│   ├── core/           # Native bridge and download manager
│   ├── pii/
│   ├── sentiment/
│   └── semantic-search/
├── apps/
│   └── playground/     # Demo app showcasing all features
├── nx.json             # Nx configuration
└── package.json        # Root package.json
```

### Commands

```bash
# Build all packages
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

### Conventional Commits

This project uses [Conventional Commits](https://www.conventionalcommits.org/) for semantic versioning.

**Format:** `type(scope): description`

**Types:**

- `feat` - New feature (minor version bump)
- `fix` - Bug fix (patch version bump)
- `docs` - Documentation only
- `style` - Code style (formatting, etc.)
- `refactor` - Code refactoring
- `test` - Adding tests
- `chore` - Maintenance tasks

**Scopes:** `core`, `pii`, `sentiment`, `semantic-search`, `chat`, `playground`, `workspace`, `deps`, `release`

**Examples:**

```bash
git commit -m "feat(core): add device capability detection"
git commit -m "fix(core): handle model download cancellation"
git commit -m "docs(workspace): update README"
```

## Platform Support

| Platform | Minimum Version | Notes                        |
| -------- | --------------- | ---------------------------- |
| iOS      | 15.0            | NLEmbedding, ONNX Runtime            |
| iOS      | 26.0            | Foundation Models (for chat) |
| Android  | API 24          | LiteRT base support          |
| Android  | API 27          | NNAPI acceleration           |

## License

MIT © [Local Intelligence](https://github.com/debrie/local-intelligence)
