# Android ONNX Runtime threading

**With eight virtual CPUs, automatic threading cut median latency by 36% for PII and 31% for sentiment compared with two-thread Rust.** It also increased process CPU time per call by 21% and 38%. With four virtual CPUs, both Rust builds used about two cores and the latency differences were small.

| Virtual CPUs | Workload  | Native Kotlin |  Rust (2) | Rust (auto) | Auto vs Rust (2) |
| -----------: | --------- | ------------: | --------: | ----------: | ---------------: |
|            4 | PII       |      84.00 ms |  84.72 ms |    82.71 ms |            −2.4% |
|            4 | Sentiment |     259.57 ms | 260.91 ms |   256.81 ms |            −1.6% |
|            8 | PII       |      65.97 ms |  87.14 ms |    55.79 ms |           −36.0% |
|            8 | Sentiment |     171.15 ms | 258.00 ms |   178.13 ms |           −31.0% |

These are pooled warm medians. Compare builds within each CPU configuration. Both runs used the same three APKs, with 1,800 timed calls over 90 process launches in total. The [four-CPU measurements](measurements/four/) include MiniLM as a control. The [eight-CPU measurements](measurements/eight/) repeat both ONNX workloads.

## What changes in practice

- On eight CPUs, automatic Rust used about 3.9 cores and beat two-thread Rust in five of six PII blocks and all six sentiment blocks. The median within-block reduction was about 35% for both models. PII latency varied considerably. One automatic launch had a 117.29 ms median. We retained that launch, and the pooled PII p95 was 1% higher than with two threads.
- Kotlin and automatic Rust each won three of six blocks per model on eight CPUs. Their paired median differences were under 1%. The pooled medians alone overstate the evidence for a speed advantage over Kotlin.
- On four CPUs, the median paired gains over two-thread Rust were 0.6% and 1.5%. MiniLM's warm median differed by 0.4% between the Rust builds.
- The two Rust APKs were identical in size. The automatic library occupied 1,520 fewer bytes unpacked. Median warm RSS differed by at most 0.51 MiB between the Rust builds.

**Current configuration.** Automatic threading is now the default on Android and iOS. Use `intraOpNumThreads: 2` at [initialization](../../../rust/mobile/README.md#onnx-runtime-threading) to reproduce the earlier limit. These measurements used separate builds before the runtime override was available. CPU time alone cannot establish battery cost.

## Eight virtual CPUs

### Automatic Rust relative to each baseline

| Model     | Baseline | Median | p95    | CPU/call | Median paired change | Faster blocks | Warm RSS Δ (MiB) |
| --------- | -------- | ------ | ------ | -------- | -------------------- | ------------- | ---------------- |
| PII       | Rust (2) | -36.0% | +1.0%  | +20.7%   | -34.7%               | 5/6           | +0.51            |
| PII       | Kotlin   | -15.4% | +16.5% | -12.0%   | -0.9%                | 3/6           | +2.65            |
| Sentiment | Rust (2) | -31.0% | -9.7%  | +38.2%   | -34.6%               | 6/6           | +0.08            |
| Sentiment | Kotlin   | +4.1%  | +8.2%  | +1.2%    | 0.0%                 | 3/6           | +1.40            |

### Measurements

| Model     | Build       | Median (ms) | p95 (ms) | First (ms) | Warm RSS (MiB) | Peak RSS (MiB) | CPU ms/call | CPU/wall |
| --------- | ----------- | ----------- | -------- | ---------- | -------------- | -------------- | ----------- | -------- |
| PII       | Kotlin      | 65.97       | 108.34   | 114.65     | 346.86         | 346.86         | 253.25      | 3.89     |
| PII       | Rust (2)    | 87.14       | 125.01   | 100.68     | 349.00         | 349.00         | 184.50      | 1.97     |
| PII       | Rust (auto) | 55.79       | 126.23   | 94.35      | 349.51         | 349.51         | 222.75      | 3.90     |
| Sentiment | Kotlin      | 171.15      | 266.94   | 193.37     | 499.69         | 499.69         | 713.75      | 3.89     |
| Sentiment | Rust (2)    | 258.00      | 319.73   | 303.30     | 501.01         | 501.01         | 522.50      | 1.98     |
| Sentiment | Rust (auto) | 178.13      | 288.82   | 231.02     | 501.09         | 501.09         | 722.00      | 3.90     |

## Four virtual CPUs

### Automatic Rust relative to each baseline

| Model     | Baseline | Median | p95   | CPU/call | Median paired change | Faster blocks | Warm RSS Δ (MiB) |
| --------- | -------- | ------ | ----- | -------- | -------------------- | ------------- | ---------------- |
| PII       | Rust (2) | -2.4%  | -3.3% | -2.1%    | -0.6%                | 5/6           | +0.03            |
| PII       | Kotlin   | -1.5%  | +2.3% | +0.8%    | +1.4%                | 2/6           | +0.74            |
| Sentiment | Rust (2) | -1.6%  | -3.9% | -1.7%    | -1.5%                | 5/6           | -0.14            |
| Sentiment | Kotlin   | -1.1%  | -4.0% | -0.6%    | -0.3%                | 4/6           | +1.62            |
| MiniLM    | Rust (2) | +0.4%  | 0.0%  | 0.0%     | +0.1%                | 3/6           | +0.30            |
| MiniLM    | Kotlin   | +1.0%  | -4.3% | -1.5%    | -0.2%                | 3/6           | +1.90            |

### Measurements

| Model     | Build       | Median (ms) | p95 (ms) | First (ms) | Warm RSS (MiB) | Peak RSS (MiB) | CPU ms/call | CPU/wall |
| --------- | ----------- | ----------- | -------- | ---------- | -------------- | -------------- | ----------- | -------- |
| PII       | Kotlin      | 84.00       | 97.38    | 100.48     | 348.79         | 348.79         | 165.75      | 1.97     |
| PII       | Rust (2)    | 84.72       | 102.96   | 92.00      | 349.51         | 349.51         | 170.50      | 1.96     |
| PII       | Rust (auto) | 82.71       | 99.57    | 98.81      | 349.53         | 349.53         | 167.00      | 1.96     |
| Sentiment | Kotlin      | 259.57      | 303.53   | 295.81     | 499.37         | 499.37         | 518.00      | 1.97     |
| Sentiment | Rust (2)    | 260.91      | 303.41   | 300.13     | 501.12         | 501.12         | 523.75      | 1.96     |
| Sentiment | Rust (auto) | 256.81      | 291.49   | 301.51     | 500.99         | 500.99         | 514.75      | 1.97     |
| MiniLM    | Kotlin      | 80.04       | 92.02    | 159.44     | 364.50         | 364.50         | 81.75       | 1.00     |
| MiniLM    | Rust (2)    | 80.52       | 88.04    | 139.12     | 366.10         | 366.10         | 80.50       | 1.00     |
| MiniLM    | Rust (auto) | 80.84       | 88.07    | 156.06     | 366.40         | 366.40         | 80.50       | 1.00     |

## Release size in bytes

| Build       | APK      | Unpacked | Rust library |
| ----------- | -------- | -------- | ------------ |
| Kotlin      | 50056124 | 58527878 | —            |
| Rust (2)    | 50139209 | 58825995 | 2899696      |
| Rust (auto) | 50139209 | 58824475 | 2898176      |

## What we measured

The control APKs are the native Kotlin implementation from [f867be3](https://github.com/DeBrie/local-intelligence/commit/f867be32431721dc34972e33bf1552b9e5581372) and the two-thread Rust release from the [previous benchmark](../threading/report.md). Their package hashes match that run. We built a third release that omits the Rust call to `SetIntraOpNumThreads(2)` on Android. Kotlin uses the runtime default as well. We verified the compiled setting in the arm64 libraries.

- All APKs used the same ONNX Runtime 1.20.0 binary, model files, 512-token inputs and [benchmark entry point](../../performance.js). The Rust APKs had identical Hermes bundles. They were built separately with different application IDs, so package metadata and generated bridge binaries also differ.
- We used arm64 Release APKs on a headless Android 16 API 36 emulator with 4 GiB of RAM on a 10-core Apple M4 host with 16 GiB of RAM. Compilation and accuracy checks finished before timing. Each workload used all six orders of the three builds, one app at a time. Each launch used a separate process, one first call after loading, five warm-ups and 20 timed calls over five texts. Sentiment caching was disabled.
- Latency includes the full React Native call. Median and nearest-rank p95 pool 120 warm calls per build and workload. The paired change compares the two launch medians within each block and takes the median of those six percentages. A faster block means automatic Rust had a lower launch median. The six launches give a better indication of repeatability than treating 120 calls as independent experiments.
- Warm RSS, sampled peak RSS during load and warm-up, and first-call latency are medians across launches. CPU time comes from whole-process CPU ticks at the two boundaries of the warm loop, including a small amount of reporting overhead. CPU/wall estimates average cores in use. It does not reveal the exact ONNX Runtime worker count. APK sizes exclude downloaded model files.
- MiniLM uses TensorFlow Lite with Rust WordPiece in both Rust builds. It helps gauge variation unrelated to ONNX threading. Emulator measurements cannot establish performance, battery use or thermal behavior on physical phones.

## Correctness

All recorded PII types and ranges, sentiment labels and sampled MiniLM coordinates matched the previous native run. The separate automatic-thread accuracy run reproduced the two-thread results exactly. PII F1 was 0.9697 with one missed organization, sentiment scored 30/30 and MiniLM Spearman correlation was 0.7889. Retrieval and persistence checks passed.

See the [build and rerun instructions](../README.md#isolate-android-threading) to reproduce the experiment.
