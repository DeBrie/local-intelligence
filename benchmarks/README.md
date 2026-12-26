# Native model checks

The runner builds a standalone Android playground variant (`com.playground.benchmark`) with the React Native entry point in `native.js`. It runs the public package APIs against the real models on a booted Android emulator. These are small, hand-written regression samples. Scores apply only to these inputs.

| Suite | Inputs | Required score |
| --- | --- | --- |
| PII | 11 examples with structured identifiers, names, and negative cases | F1 ≥ 0.80 |
| Sentiment | 30 positive or negative reviews | Accuracy ≥ 0.88 |
| Semantic search | 20 sentence pairs with similarity ratings | Spearman ≥ 0.70 |

The runner also checks custom redaction and UTF-16 offsets, batch redaction, model status, SQLite vector insertion and replacement, nearest-neighbor search, and model unloading.

## Running locally

Install Node 22.13 or newer, Python 3, curl, JDK 17 and the Android SDK. Set `ANDROID_HOME` and start one emulator. Set `ANDROID_SERIAL` if multiple targets are connected.

```sh
npm ci
npm run benchmark
# Or pick a single suite
npm run benchmark:pii
npm run benchmark:sentiment
npm run benchmark:semantic
```

Allow several minutes and space for the Android build and model downloads. The runner serves only the selected artifacts over loopback on port 19872 via adb reverse. All models, including the external ONNX weights, come from `cdn.localintelligence.dev`. No artifacts are uploaded by the local runner.

Results go to `benchmarks/results/`. A failed runtime check or missed minimum score exits nonzero. The GitHub workflow runs on relevant changes and weekly, and saves the JSON results.
