# Mobile inference comparison

See [GPU and ONNX provider measurements](acceleration/report.md) for GGUF Metal and Vulkan, Core ML and Android NNAPI checks. The [Apple](../energy/apple/README.md) and [Android](../../sdks/tests/README.md#sustained-android-inference) runners capture sustained latency, thermal state and battery readings.

See the [three-way Android threading comparison](android-threading/report.md) and [raw data](android-threading/measurements/). The [iOS threading experiment](threading/report.md) compared three iOS builds and retested two-thread Android. The [initial migration comparison](report.md) used two intra-op threads on both platforms.

Compare the pre-migration Playground from `f867be3` with the current Rust build. Both use the same [React Native workload](../performance.js). The scripts create isolated benchmark apps with their own model caches. They serve local fixtures over loopback on port 19873.

## Build the two versions

Start from the repository root with npm dependencies installed. Follow the [mobile setup](../../rust/mobile/README.md) for your platform. You need the native Git revision locally. The scripts use an isolated copy of the old sources with op-sqlite 11.4.9. They run npm ci there if the old SQLite package is missing from your workspace.

On Apple Silicon, install the current Playground pods and build the arm64 simulator releases.

```sh
(cd apps/playground/ios && pod install)
python3 benchmarks/perf/ios.py --build
```

For Android use JDK 17, the Android SDK, the NDK and rsync. The arm64-only release APKs use the Playground debug signing key and allow local HTTP for testing. They are unsuitable for distribution.

```sh
rust/mobile/build.sh android
bash benchmarks/perf/android-build.sh
```

Builds can run in parallel. Finish compiling before timing either platform. Use a single booted iOS simulator or specify `SIMULATOR_UDID`. Set `ANDROID_SERIAL` to an arm64 Android emulator.

## Run

Reuse the [accuracy benchmark](../README.md) models in `dist/benchmarks`. Add `--download` on the first run for each missing model. The same files are used by both versions, and the runner records their SHA-256 digests. Run one command at a time.

```sh
python3 benchmarks/perf/run.py ios --model pii
python3 benchmarks/perf/run.py ios --model sentiment
python3 benchmarks/perf/run.py android --model pii
python3 benchmarks/perf/run.py android --model sentiment
python3 benchmarks/perf/run.py android --model semantic
python3 benchmarks/perf/summarize.py benchmarks/results/perf
```

The runner writes per-call measurements to `benchmarks/results/perf`. The default order alternates two balanced blocks, native–Rust–Rust–native and Rust–native–native–Rust. Each version receives four launches with 20 timed calls each. To change the number of calls use `--samples` in multiples of five. Use `--order native,rust,rust,native` to specify the launch order. Keep the number of launches balanced. Each app populates its model cache in a separate process before the timed launches.

## Isolate Android threading

The optional Android experiment compares native Kotlin (`native`), Rust with two intra-op threads (`rust`) and Rust with ONNX Runtime defaults (`auto`). Build all three with separate application IDs. Use a single arm64 emulator and the same cached models as above.

```sh
bash benchmarks/perf/android-build.sh --with-auto
for model in pii sentiment semantic; do
  python3 benchmarks/perf/run.py android --model "$model" --with-auto
done
python3 benchmarks/perf/android_threading.py benchmarks/results/perf/android-threading
```

In the three-way test, the runner supplies `intraOpNumThreads: 2` to the Rust control for PII and sentiment. The two Rust apps share the same library and JS bundle. The controller checks the loaded override before accepting each result. Rebuild archived APKs before using this runner. Each workload uses all six permutations of the three apps, one launch per build per block. The summary checks the launch order, package identities and recorded outputs. It reports the median of the six within-block percentage changes alongside pooled timings. MiniLM is a control for run-to-run variation since it uses TensorFlow Lite.

On this emulator the shell can read process CPU ticks in `/proc/<pid>/stat`. The runner reads them immediately before releasing the warm-up barrier and when the timed loop reports completion. CPU time covers all app threads and a little reporting overhead. Dividing by the sum of the timed call durations estimates average CPU use in cores during the loop. It cannot identify ONNX Runtime's exact worker count.

To repeat the CPU-count comparison, start the same read-only emulator with `-cores 4` or `-cores 8` and check `adb shell cat /sys/devices/system/cpu/online`. Keep the APKs fixed. Save the first run before running again or use `--output` to redirect each JSON file. The eight-core run includes only the two ONNX models. Copy the unchanged `android-size.json` into the second directory before summarizing.

Regenerate the saved tables from the repository root.

```sh
python3 benchmarks/perf/android_threading.py benchmarks/perf/android-threading/measurements/four
python3 benchmarks/perf/android_threading.py benchmarks/perf/android-threading/measurements/eight --onnx-only
python3 benchmarks/perf/summarize.py benchmarks/perf/threading/measurements
```

## Isolate iOS threading

To compare both Rust configurations with Swift in one run, package the current arm64 simulator Release app twice. The runner requests two threads for the `previous` app and automatic threading for `rust`. Both copies must support the runtime option and report the setting on the loaded session.

```sh
rust/mobile/build.sh ios
python3 benchmarks/perf/ios.py --build --with-previous
python3 benchmarks/perf/run.py ios --model pii --with-previous
python3 benchmarks/perf/run.py ios --model sentiment --with-previous
python3 benchmarks/perf/summarize.py benchmarks/results/perf
```

The three apps use separate bundle IDs. The runner schedules four launches per app with the same average position in the sequence. The summary compares both Swift and two-thread Rust with automatic Rust. It checks outputs across all three.

## What the numbers mean

- **Warm latency** measures one serial JS API call with `performance.now()` through promise resolution. It includes preprocessing, native inference, postprocessing and the React Native bridge. The five texts range from one sentence to a paragraph. Sentiment caching is disabled and PII uses only types requiring ML. Each launch makes a separate first call, warms up with all five texts and then cycles through them in the same order. No memory polling or HTTP requests run during the timed loop.
- **First call** starts after the model is ready. It excludes process startup, model loading and downloads. Memory sampling runs during this phase. Treat it as a secondary metric.
- **Memory** is resident set size of the whole app process. The host samples iOS simulator RSS with `ps` and Android VmRSS from `/proc` through adb. Idle and warm are medians of five readings after a short settling period. The peak is the highest observed reading from model loading through warm-up, sampled roughly every 50 ms plus probing overhead. Brief spikes can be missed. RSS includes shared mappings and differs from private memory or operating-system high-water measurements.
- **App size** excludes downloaded models. Android reports APK bytes and the sum of unpacked members. iOS reports a level-6 ZIP of the stripped simulator app and the sum of its files. Compare within each platform. Store download sizes and installed disk use can differ from these local build measurements.
- **Outputs** compare PII type and UTF-16 ranges, sentiment labels and eight MiniLM coordinates rounded to five decimals for the first cycle of each launch. This is a consistency check. Use the separate accuracy suites for model quality.

The comparison includes changes in dependencies and runtime configuration. Both BERT paths use ONNX Runtime 1.20.0 with 512-token inputs. The native sessions use default thread counts. Rust uses the runtime default on both platforms unless the comparison explicitly requests a fixed count. Android MiniLM retains the existing TensorFlow Lite interpreter and switches WordPiece to Rust. iOS uses Apple's unchanged NLEmbedding implementation, so it has no comparable tokenizer migration.
