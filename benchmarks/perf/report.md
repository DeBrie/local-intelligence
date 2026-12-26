# Rust and native mobile performance

This is the initial migration baseline. See the [threading experiment](threading/report.md) for the updated iOS configuration and Android rerun.

**Android stayed within 1% of the previous median inference latency for all three workloads. On the iOS simulator Rust took 8.3% longer for PII and 19.4% longer for sentiment.** All four Rust launch medians on iOS exceeded the corresponding range of native launch medians. Android launch ranges overlapped on every workload.

The main follow-up is to test ONNX Runtime with identical thread settings on a physical iPhone. Rust sets two intra-op threads while the old native code used runtime defaults. These results cover the full configuration change, including the bridge and preprocessing. They cannot isolate the cause of the slowdown.

## Memory and packaging

- The largest difference in median warm memory was iOS sentiment, down 13.82 MiB. Rust varied from 464.83 to 497.45 MiB across four launches, overlapping the native range. Treat that saving as tentative. Other warm medians changed by less than 2 MiB.
- The stripped iOS simulator executable grew by 1,601,616 bytes. Removing the separate sqlitevec framework offset some of that increase, leaving the unpacked app 1.34 MiB larger.
- Android added 2,901,408 bytes of Rust and 165,992 bytes of JNA native code. Removal of the three old SQLite libraries and the smaller app modules library left a net increase of just 15,872 bytes in native libraries. DEX grew by 260,556 bytes. The final APK grew by 99,469 bytes.
- Downloaded model files were identical and excluded from package sizes. The iOS ZIP and the Android APK use different compression and signing rules. Compare sizes within each platform. Actual device and store sizes may differ.

## Test conditions

The baseline was [f867be3](https://github.com/DeBrie/local-intelligence/commit/f867be32431721dc34972e33bf1552b9e5581372). The comparison build used the migrated workspace. [Raw measurements](measurements/) include SHA-256 digests of the packages, JS workload and fixtures.

|                   | Setup                                                                                                                |
| ----------------- | -------------------------------------------------------------------------------------------------------------------- |
| Host              | Apple M4, 10 CPU cores, 16 GiB RAM, macOS 26.6.1                                                                     |
| iOS               | iPhone 17e simulator, iOS 27.2, arm64 Release, Xcode 27.2                                                            |
| Android           | Android 16 API 36 emulator, arm64 Release, four virtual CPUs, 4 GiB RAM                                              |
| PII and sentiment | BERT Small PII and DistilBERT SST-2, ONNX Runtime 1.20.0 on both paths                                               |
| Embeddings        | Android MiniLM with TensorFlow Lite and either Kotlin or Rust WordPiece. iOS NLEmbedding was unchanged and excluded. |

Both implementations processed the same five texts, from a short sentence to a paragraph. Each platform and model pair used eight fresh processes in two balanced blocks. Each launch made a first call after the model was ready, five warm-up calls and 20 measured calls. That yielded 80 warm calls per implementation and workload, 800 total. The [runner](README.md) timed public React Native calls serially, with sentiment caching disabled and PII configured to require the model.

Memory is whole-process resident set size. Sampled peaks cover loading through warm-up. Polling stopped before steady-state timing, so peaks may miss transient allocations. First-call timings include sampling overhead and exclude startup and model loading. Tail estimates use 80 samples per group and can be sensitive to a few slow calls. All results are from virtual devices.

Pairs show **native → Rust**. Changes are relative to native. Negative values mean lower measurements.

## Inference latency (ms)

| Platform | Model     | Warm median     | Change | Warm p95        | Change | First call      | Change |
| -------- | --------- | --------------- | ------ | --------------- | ------ | --------------- | ------ |
| iOS      | PII       | 71.34 → 77.29   | +8.3%  | 84.84 → 111.08  | +30.9% | 81.43 → 95.20   | +16.9% |
| iOS      | Sentiment | 199.87 → 238.66 | +19.4% | 234.27 → 278.30 | +18.8% | 211.65 → 255.59 | +20.8% |
| Android  | PII       | 80.17 → 80.52   | +0.4%  | 95.15 → 97.58   | +2.6%  | 96.08 → 94.87   | -1.3%  |
| Android  | Sentiment | 250.80 → 251.33 | +0.2%  | 286.17 → 283.72 | -0.9%  | 270.52 → 277.70 | +2.7%  |
| Android  | MiniLM    | 77.90 → 78.57   | +0.9%  | 89.34 → 92.45   | +3.5%  | 170.45 → 136.38 | -20.0% |

## Process RSS (MiB)

| Platform | Model     | Warm            | Change | Sampled peak    | Change | Warm minus idle | Change |
| -------- | --------- | --------------- | ------ | --------------- | ------ | --------------- | ------ |
| iOS      | PII       | 343.46 → 342.80 | -0.2%  | 343.58 → 342.91 | -0.2%  | 142.81 → 142.10 | -0.5%  |
| iOS      | Sentiment | 498.03 → 484.21 | -2.8%  | 498.03 → 486.30 | -2.4%  | 297.48 → 283.52 | -4.7%  |
| Android  | PII       | 350.15 → 350.19 | +0.0%  | 350.15 → 350.19 | +0.0%  | 152.22 → 152.66 | +0.3%  |
| Android  | Sentiment | 500.09 → 501.42 | +0.3%  | 500.09 → 501.42 | +0.3%  | 304.47 → 306.13 | +0.5%  |
| Android  | MiniLM    | 365.10 → 366.88 | +0.5%  | 365.10 → 366.88 | +0.5%  | 167.55 → 169.52 | +1.2%  |

## App size (MiB)

| Platform | Measure      | Native | Rust  | Difference | Change |
| -------- | ------------ | ------ | ----- | ---------- | ------ |
| iOS      | Compressed   | 10.04  | 10.70 | +0.65      | +6.5%  |
| iOS      | Uncompressed | 30.08  | 31.42 | +1.34      | +4.4%  |
| Android  | Compressed   | 47.74  | 47.83 | +0.09      | +0.2%  |
| Android  | Uncompressed | 55.82  | 56.10 | +0.29      | +0.5%  |

**iOS** arm64 iOS simulator Release .app, stripped executable, shared JS bundle, ad hoc signed, ZIP level 6, no model files

**Android** arm64-v8a release APK, Hermes, R8 off, debug signing. Compressed is the APK file length including signing and alignment. Uncompressed is the sum of ZIP member sizes. Neither includes downloaded models.

## Range across launches

| Platform | Model     | Native median (ms) | Native warm RSS (MiB) | Rust median (ms) | Rust warm RSS (MiB) |
| -------- | --------- | ------------------ | --------------------- | ---------------- | ------------------- |
| iOS      | PII       | 69.09–75.76        | 342.66–343.89         | 76.56–78.59      | 342.70–343.00       |
| iOS      | Sentiment | 194.50–206.73      | 485.70–498.38         | 237.80–240.17    | 464.83–497.45       |
| Android  | PII       | 80.00–80.78        | 349.69–350.38         | 80.00–82.24      | 350.07–350.34       |
| Android  | Sentiment | 248.04–252.99      | 499.80–502.00         | 249.64–256.13    | 500.96–504.59       |
| Android  | MiniLM    | 76.77–81.55        | 364.82–365.20         | 77.27–79.54      | 366.53–367.04       |

## Run variability and output checks

| Platform | Model     | Warm calls | Run medians in order (ms)                                                                                      | Outputs |
| -------- | --------- | ---------- | -------------------------------------------------------------------------------------------------------------- | ------- |
| iOS      | PII       | 80 → 80    | native 75.76, rust 77.73, rust 78.59, native 70.68, rust 76.72, native 70.38, native 69.09, rust 76.56         | Match   |
| iOS      | Sentiment | 80 → 80    | native 206.73, rust 238.23, rust 238.48, native 199.03, rust 240.17, native 194.50, native 200.22, rust 237.80 | Match   |
| Android  | PII       | 80 → 80    | native 80.78, rust 80.00, rust 82.24, native 80.00, rust 81.10, native 80.10, native 80.03, rust 80.07         | Match   |
| Android  | Sentiment | 80 → 80    | native 252.54, rust 252.84, rust 250.74, native 252.99, rust 256.13, native 251.94, native 248.04, rust 249.64 | Match   |
| Android  | MiniLM    | 80 → 80    | native 76.82, rust 78.60, rust 78.55, native 77.69, rust 77.27, native 76.77, native 81.55, rust 79.54         | Match   |

Warm calls are pooled across runs. The p95 uses nearest rank. First-call latency and RSS are medians across launches. Warm minus idle is calculated per launch before taking the median. Output checks compare the recorded samples across all launches, rounding floating-point values to five decimal places.
