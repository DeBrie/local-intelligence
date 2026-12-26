# iOS ONNX Runtime threading and Android retest

**Letting ONNX Runtime choose its iOS thread count removed the median regression in this simulator run.** Relative to the two-thread Rust build, median warm latency fell 10.4% for PII and 15.4% for sentiment. Warm RSS rose by 0.33 MiB and 0.70 MiB respectively. The unpacked simulator app shrank by 288 bytes.

| iOS workload |     Swift | Rust with two threads | Rust with default threading | Change vs two threads |
| ------------ | --------: | --------------------: | --------------------------: | --------------------: |
| PII          |  74.58 ms |              79.49 ms |                    71.23 ms |                −10.4% |
| Sentiment    | 231.97 ms |             251.62 ms |                   212.84 ms |                −15.4% |

All four updated launch medians were below the fastest two-thread launch for each model. The improvement held for all five inputs, ranging from 6.8% to 12.2% for PII and 12.7% to 16.1% for sentiment. Those are per-input medians over 16 calls per build. Swift's launch medians varied substantially and overlapped those of the updated Rust build. These measurements support returning to native performance. They do not establish a speed advantage over Swift on phones.

**Android warm medians stayed within 1% of native** on all three workloads. MiniLM had a 6.2% higher p95 and an 8.6% slower first call. Its launch medians overlapped. This path uses TensorFlow Lite and was unaffected by the ONNX threading change. Warm RSS stayed within 3 MiB of native for all three models. The rebuilt APK was 83,085 bytes larger than native and 16,384 bytes smaller than the original Rust APK.

## How we isolated the change

The original Swift sessions used ONNX Runtime's default thread count. The first Rust implementation explicitly set two intra-op threads for every session. [The fix](../../../rust/runtime/src/onnx.rs) leaves that setting unset on iOS so the runtime can choose it. Android and host builds used the two-thread limit in this run. Android later [switched to automatic threading](../android-threading/report.md). We did not instrument the runtime's actual worker count.

We ran the native [f867be3](https://github.com/DeBrie/local-intelligence/commit/f867be32431721dc34972e33bf1552b9e5581372) release, the original two-thread Rust release and the updated Rust release in the same iOS experiment. The two Rust apps differed in the thread policy and build metadata. All three used the same JS bundle, ONNX Runtime 1.20.0, model files and 512-token inputs. The previous Rust app was re-signed with a separate bundle ID. Android compared the native release with a fresh Rust release. They used the same benchmark entry point and separate Hermes bundles for their respective SDKs. The Rust Hermes bundle matched the original Rust APK byte for byte. Its MiniLM workload uses TensorFlow Lite with Kotlin or Rust WordPiece. iOS uses unchanged system embeddings, so we excluded that workload.

- The host was an Apple M4 with 10 CPU cores, 16 GiB RAM and macOS 26.6.1. We used an arm64 iPhone 17e simulator running iOS 27.2 and an arm64 Android 16 API 36 emulator with four virtual CPUs and 4 GiB RAM. Release builds finished before timing. The platforms ran sequentially.
- Each build and model got four fresh launches with balanced launch order. Each launch performed a first call after loading, five warm-ups and 20 timed calls over the same five texts. The 960 timed calls cover the full React Native API, including preprocessing and postprocessing. PII used learned entity types and sentiment caching was disabled.
- The [raw measurements](measurements/) include timings, memory samples, launch order, output checks and package, workload and model hashes. See the [runner instructions](../README.md) to reproduce the experiment. Each p95 comes from just 80 calls in four processes. Treat small differences and tail estimates as provisional.
- RSS covers the whole app process. The sampled peak covers loading and warm-up. Package sizes exclude downloaded models. The simulator ZIP and the emulator APK are local builds. Physical-device speeds, power consumption and store sizes remain unmeasured.

## Correctness

All recorded PII types and ranges, sentiment labels and sampled MiniLM coordinates matched across builds and the [original experiment](../report.md). The separate accuracy suites retained PII F1 of 0.9697 (16 true positives and one missed organization) and 30/30 correct sentiment predictions on both platforms. Android MiniLM retained Spearman correlation of 0.7889. Both platforms passed retrieval checks.

## Interrupted run

We discarded a first pass after the two-thread iOS app crashed during activation under heavy host memory pressure. We closed the Android emulator and repeated both iOS workloads from the beginning. All launches in the repeat are included, including slow ones. The crash stack pointed to React Native reading `UIApplication.delegate.window` when only the scene delegate exposed the window. All three timed apps shared this Playground code. We tested the [app delegate fix](../../../apps/playground/ios/Playground/AppDelegate.swift) separately after timing. The rebuilt Release app survived two background and foreground cycles with the same process ID, and React Native reported the expected state transitions.

## Detailed results

Pairs show **native → Rust** unless otherwise labelled. Changes are relative to the first value.

## Inference latency (ms)

| Platform | Model     | Warm median     | Change | Warm p95        | Change | First call      | Change |
| -------- | --------- | --------------- | ------ | --------------- | ------ | --------------- | ------ |
| iOS      | PII       | 74.58 → 71.23   | -4.5%  | 107.08 → 81.47  | -23.9% | 94.61 → 91.49   | -3.3%  |
| iOS      | Sentiment | 231.97 → 212.84 | -8.2%  | 394.24 → 251.91 | -36.1% | 223.72 → 220.30 | -1.5%  |
| Android  | PII       | 82.29 → 81.61   | -0.8%  | 100.40 → 100.05 | -0.3%  | 114.05 → 115.43 | +1.2%  |
| Android  | Sentiment | 257.28 → 255.49 | -0.7%  | 317.82 → 303.48 | -4.5%  | 280.65 → 285.62 | +1.8%  |
| Android  | MiniLM    | 78.91 → 79.48   | +0.7%  | 87.57 → 93.00   | +6.2%  | 144.10 → 156.56 | +8.6%  |

## Previous Rust → current Rust

| Platform | Model     | Previous calls | Median (ms)     | Change | p95 (ms)        | Change | Warm RSS (MiB)  | Change |
| -------- | --------- | -------------- | --------------- | ------ | --------------- | ------ | --------------- | ------ |
| iOS      | PII       | 80             | 79.49 → 71.23   | -10.4% | 110.72 → 81.47  | -26.4% | 342.90 → 343.23 | +0.1%  |
| iOS      | Sentiment | 80             | 251.62 → 212.84 | -15.4% | 273.67 → 251.91 | -8.0%  | 496.82 → 497.52 | +0.1%  |

## Process RSS (MiB)

| Platform | Model     | Warm            | Change | Sampled peak    | Change | Warm minus idle | Change |
| -------- | --------- | --------------- | ------ | --------------- | ------ | --------------- | ------ |
| iOS      | PII       | 339.13 → 343.23 | +1.2%  | 342.34 → 343.23 | +0.3%  | 138.66 → 142.38 | +2.7%  |
| iOS      | Sentiment | 495.28 → 497.52 | +0.5%  | 497.78 → 497.62 | -0.0%  | 294.48 → 296.84 | +0.8%  |
| Android  | PII       | 349.49 → 346.88 | -0.7%  | 349.49 → 346.88 | -0.7%  | 151.88 → 149.87 | -1.3%  |
| Android  | Sentiment | 500.39 → 501.77 | +0.3%  | 500.39 → 501.77 | +0.3%  | 304.91 → 306.60 | +0.6%  |
| Android  | MiniLM    | 364.72 → 366.60 | +0.5%  | 364.72 → 366.60 | +0.5%  | 167.21 → 169.59 | +1.4%  |

## App size (MiB)

| Platform | Measure      | Native | Rust  | Difference | Change |
| -------- | ------------ | ------ | ----- | ---------- | ------ |
| iOS      | Compressed   | 10.04  | 10.70 | +0.65      | +6.5%  |
| iOS      | Uncompressed | 30.08  | 31.42 | +1.34      | +4.4%  |
| Android  | Compressed   | 47.74  | 47.82 | +0.08      | +0.2%  |
| Android  | Uncompressed | 55.82  | 56.10 | +0.28      | +0.5%  |

**iOS** arm64 iOS simulator Release .app, stripped executable, shared JS bundle, ad hoc signed, ZIP level 6, no model files

**Android** arm64-v8a release APK, Hermes, R8 off, debug signing. Compressed is the APK file length including signing and alignment. Uncompressed is the sum of ZIP member sizes. Neither includes downloaded models.

## Range across launches

| Platform | Model     | Native median (ms) | Native warm RSS (MiB) | Rust median (ms) | Rust warm RSS (MiB) |
| -------- | --------- | ------------------ | --------------------- | ---------------- | ------------------- |
| iOS      | PII       | 71.15–91.73        | 326.22–343.55         | 70.01–73.38      | 337.59–343.31       |
| iOS      | Sentiment | 210.22–268.94      | 477.02–498.28         | 211.15–230.14    | 486.44–497.64       |
| Android  | PII       | 81.32–84.86        | 349.15–349.80         | 80.92–84.93      | 346.80–349.82       |
| Android  | Sentiment | 251.98–264.70      | 500.29–502.36         | 251.80–257.32    | 501.40–503.68       |
| Android  | MiniLM    | 77.75–80.26        | 364.66–364.97         | 78.02–82.11      | 366.45–366.69       |

## Run variability and output checks

| Platform | Model     | Warm calls | Run medians in order (ms)                                                                                                                                                          | Outputs |
| -------- | --------- | ---------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------- |
| iOS      | PII       | 80 → 80    | native 91.73, previous 88.10, rust 73.38, rust 70.01, previous 81.37, native 71.99, previous 78.53, rust 71.44, native 74.64, native 71.15, rust 70.75, previous 77.91             | Match   |
| iOS      | Sentiment | 80 → 80    | native 231.97, previous 252.71, rust 212.10, rust 211.65, previous 252.34, native 210.22, previous 249.57, rust 211.15, native 268.94, native 246.79, rust 230.14, previous 252.72 | Match   |
| Android  | PII       | 80 → 80    | native 82.34, rust 82.86, rust 80.92, native 82.44, rust 84.93, native 81.32, native 84.86, rust 80.98                                                                             | Match   |
| Android  | Sentiment | 80 → 80    | native 264.70, rust 256.44, rust 254.11, native 255.60, rust 251.80, native 255.17, native 251.98, rust 257.32                                                                     | Match   |
| Android  | MiniLM    | 80 → 80    | native 77.75, rust 82.11, rust 78.02, native 80.26, rust 79.74, native 78.33, native 78.80, rust 78.71                                                                             | Match   |

Warm calls are pooled across runs. The p95 uses nearest rank. First-call latency and RSS are medians across launches. Warm minus idle is calculated per launch before taking the median. Output checks compare the recorded samples across all launches, rounding floating-point values to five decimal places.
