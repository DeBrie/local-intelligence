# SDK parity checks

The same ordered requests run in Rust, Python, TypeScript for Node.js, C++, C#, Dart, Android Kotlin, Android Java, iOS Swift, and React Native on Android and iOS. The React Native tests call the public `models`, `executeLocal` and `streamLocal` methods in core. Platform-specific providers such as Foundation Models, system voices and MediaPipe use different models and are outside this comparison.

## Host preparation

Start in the repository root with Rust 1.92+, Python 3.9+, curl, Node.js 22, CMake, a C++17 compiler and .NET 10. Set `ORT_DYLIB_PATH` to an ONNX Runtime shared library supporting API 20. The [manual host workflow](../../.github/workflows/sdk-parity.yml) shows how to obtain it from the Python wheel.

The fixture installer downloads and verifies the model assets under `dist/benchmarks` and `dist/parity`. The default [speech profile](../models/audio/README.md) is Apache 2.0 Kokoro INT8. Optional MMS-TTS English weights are **non-commercial evaluation only (CC BY-NC 4.0)**. The models are separate from the SDK packages.

```sh
npm ci
python3 sdks/models/fetch.py
sdks/tests/run.sh --parity --clients rust python typescript cpp csharp
```

For the [Flutter binding](../flutter/README.md), run `dart pub get` in `sdks/flutter` and add `dart` to the host client list. The native Dart VM uses the same library as C++ and checks chat, conversation and transcription stream reconstruction and cancellation.

The runner builds host clients and runs Rust first even for a single selected client. For repeated runs with the same binaries use `python3 sdks/tests/parity.py` with the same arguments. A missing dependency, skipped device test, missing response or failed comparison fails the run. The report defaults to `dist/parity/results.json`. Use `--report path.json` for separate runs.

Use `python3 sdks/models/audio/fetch.py --speech uint8` and append `--speech uint8` to the parity command to test the second Kokoro variant. For a permitted non-commercial MMS evaluation use `--speech mms-evaluation` on both commands. The default suite uses staged files. Add `--cdn-speech` for the React Native clients to exercise the live Kokoro download, verification and cache before synthesis.

## Full CDN default check

Run `python3 sdks/models/fetch.py --defaults` instead of the legacy fixture command and add `--cdn-models` to the parity command. This layout uses the ID directories in `dist/parity/defaults`. Only the test inputs and the separate ONNX embedding fixture use other hosts. The standalone SDK requests pass a common `modelRoot`. Each React Native benchmark app clears its own model cache, checks the seven default IDs, downloads them through the production installer, verifies the cached files against the SDK catalog and runs inference with the returned paths. A missing download or ID mismatch fails the run. This mode includes Kokoro INT8.

## Android preparation

Use a running test emulator with at least 2 GB of free storage. Set `ANDROID_SERIAL` and put the Android platform tools on PATH. Install the [Rust and NDK targets](../../rust/mobile/README.md#android) and JDK 17. The test APK includes the standalone SDK. The benchmark build uses a separate app ID and enables `run-as` for staging fixtures in app-private storage.

```sh
apps/playground/android/gradlew -p sdks/android assembleRelease assembleDebugAndroidTest
adb install -r sdks/android/build/outputs/apk/androidTest/debug/local-intelligence-debug-androidTest.apk
(cd apps/playground/android && ./gradlew :app:assembleDebug -PnativeBenchmark -PsdkParity \
  -PreactNativeArchitectures="$(adb shell getprop ro.product.cpu.abi | tr -d '\r')")
adb install -r apps/playground/android/app/build/outputs/apk/debug/app-debug.apk
python3 sdks/tests/parity.py --clients kotlin java react-native
```

## iOS preparation and full comparison

Use a Mac with Xcode, CocoaPods and the [iOS Rust targets](../../rust/mobile/README.md#ios). Boot an iOS simulator and set `SIMULATOR_UDID` to its identifier from `xcrun simctl list devices booted`. The benchmark installs a separately signed copy of the simulator app. Leave local port 19872 free for the React Native harness.

```sh
sdks/ios/build.sh
rust/mobile/build.sh ios
(cd apps/playground/ios && pod install)
xcodebuild -workspace apps/playground/ios/Playground.xcworkspace -scheme Playground \
  -configuration Debug -sdk iphonesimulator -destination "platform=iOS Simulator,id=$SIMULATOR_UDID" \
  -derivedDataPath "$PWD/tmp/parity-app" ENABLE_DEBUG_DYLIB=NO build
app="$PWD/tmp/parity-app/Build/Products/Debug-iphonesimulator/Playground.app"
python3 sdks/tests/parity.py --clients swift --ios-app "$app"
# With both mobile platforms prepared, run every client.
sdks/tests/run.sh --parity --ios-app "$app"
```

## What counts as a pass

The [runner](parity.py) checks 36 distinct operations in 50 requests per client, using fresh SQLite and WAV paths. Each result must meet the fixture expectations and the applicable Rust comparison. A successful build alone cannot pass these checks.

- Provider discovery must include CPU. The CPU probe opens MiniLM. Text extraction and two-page hybrid ingestion must recover the right page for a paraphrase and reject the unrelated fare question. Structured generation checks an enum and a named tool with typed arguments. Semantic routing must pick a matching description and abstain on identical descriptions. The redaction check requires only masked text and a count.
- [Chat](../models/chat/README.md) must match the Rust completion and mention Paris. Each client checks that deltas reconstruct the completion and returning false cancels generation. Conversation checks compare model token counts and the completion limit. Retrieval checks include quotes, a generated answer with sources and a no-match response after deletion.
- [Embeddings and translation](../models/language/README.md) require 384 normalized components, a reference component, cosine similarity above 0.99 and the exact Spanish translation for the English fixture.
- [Vision and OCR](../models/vision/README.md) check the ranked labels, scores, detected objects, normalized boxes and text. OCR needs known words, matching line count, aligned line bounds and at least 95% character similarity.
- [Audio](../models/audio/README.md) checks English transcription, ordered word times and at least 90% word-sequence similarity for the prerecorded clip. Speech must create a non-silent mono PCM16 WAV at the expected rate (24 kHz for Kokoro, 16 kHz for MMS) with the reported duration. Each client then transcribes its own generated file and must recover the phrase “front door”. Synthesis can vary, so waveform bytes may differ.
- Document profile planning, contract-date preservation, custom redaction terms and field labels, field-level quotes and offsets, strict quotes, abstention, catalog entries, model status, device info, UTF-16 offsets, PII spans, sentiment, model unload and vector operations have independent assertions or exact comparisons.

The fixtures establish compatibility for these model profiles and inputs. They do not measure production accuracy, physical-device performance or support for arbitrary model architectures.

## Android hardware checks

After installing the debug Android test APK above, select a test phone or emulator explicitly. Prepare the local fixtures from the host setup. The runner stages them in a unique app-private directory and removes that directory when it exits. No live model download is needed.

```sh
python3 sdks/tests/android-hardware.py --serial "$ANDROID_SERIAL"
```

For the full check, build the test APK with `LI_MOBILE_GGUF=1` on a 64-bit target and add `--gguf /path/to/instruct.gguf --reranker /path/to/ms-marco`. See [GGUF builds](../../rust/mobile/README.md#optional-gguf-chat) and [cross-encoder fixtures](../../rust/retrieval/README.md#optional-neural-reranking).

The test compares CPU and available ONNX providers, classifies the sample image, creates and reads a scanned PDF, masks a synthetic contact and retrieves a cited passage. The optional fixtures exercise GGUF structured generation and neural reranking. Use physical-device reports when choosing an Android acceleration policy. Emulators can exercise NNAPI without physical NPU hardware.

## Sustained Android inference

Use the [Vulkan setup](../../rust/mobile/README.md#vulkan-on-android) for a 64-bit Android test phone. Rebuild the standalone SDK test APK from the same commit as the host runner. The timing test requires the native `gguf.benchmark` operation. The following commands install only on the selected development device. Use an absolute path to a trusted instruction model. MiniLM uses the fixture under `dist/parity/language/minilm`.

```sh
export LI_MOBILE_GGUF=vulkan
export PATH="$ANDROID_HOME/cmake/3.22.1/bin:$ANDROID_HOME/platform-tools:$PATH"
apps/playground/android/gradlew -p sdks/android assembleDebugAndroidTest
adb -s "$ANDROID_SERIAL" install -r sdks/android/build/outputs/apk/androidTest/debug/local-intelligence-debug-androidTest.apk
python3 sdks/tests/android-hardware.py --serial "$ANDROID_SERIAL" --require-physical --workload gguf \
  --gguf "$LI_CHAT_MODEL" --policy vulkan --seconds 180 --baseline-seconds 60 --output vulkan.json
python3 sdks/tests/android-hardware.py --serial "$ANDROID_SERIAL" --require-physical --workload gguf \
  --gguf "$LI_CHAT_MODEL" --policy cpu --seconds 180 --baseline-seconds 60 --output cpu.json
python3 sdks/tests/android-hardware.py --serial "$ANDROID_SERIAL" --workload embed \
  --policy auto --seconds 180 --baseline-seconds 60 --output minilm.json
```

The `--require-physical` flag rejects emulator signals, missing device identification and a non-ARM64 process. Omit it for an emulator smoke run. Inspect the hardware and model names as a separate check. Detection uses ADB properties and the Android build identity and cannot prove device authenticity.

For battery measurements, connect through wireless debugging and unplug the device before starting. Keep brightness, screen state, power mode and background apps stable. Let the phone cool between runs. Alternate provider order and repeat at least three times before making a device recommendation. CPU remains the default SDK policy. This test defaults to `auto` and records any fallback. Required providers must match the probe. For NNAPI, use the separate integration test above to check how many kernels were actually delegated.

Each report includes the model digest, device and policy, an idle baseline, provider probe time, a separate warmup, and a timed loop with monotonic timestamps. The final request may finish after the target duration. The GGUF workload streams a fixed counting prompt with a 64-token cap, verifies every stream against the completed message and records output bytes. First delta measures time to the first nonempty text fragment. Output lengths can differ between providers. The embedding workload checks a normalized 384-element vector. Compare median and p95 request latency, throughput and the first and last fifth medians when there are at least ten calls.

For GGUF, the APK checks the transferred file against the host SHA-256 before the baseline. This warms the filesystem cache. The report records `modelSha256`, `prompt` and `maxTokens`. For matched CPU runs use the same file on both phones.

- `loadMs` is the duration of the first `gguf.probe` call, including opening the model and checking placement. It shares the session with generation and equals `probeMs`. Inspect `placement.provider` and `offloadedLayers` for actual placement.
- `firstTokenMs` measures native generation until the first sampled token. `firstVisibleDeltaMs` includes the callback bridge and waits for non-whitespace text. One text fragment can represent multiple tokens.
- `generatedTokens` excludes the end token. For requests with two or more samples, divide `generatedTokens - 1` by `decodeMs / 1000` for decode tokens per second. The interval ends on the last sampled token. Exclude warmup from summaries.
- `peakResidentBytes` reads the test process lifetime high-water mark from Linux `VmHWM`. An inaccessible counter gives null. This includes earlier work in the process and excludes memory held only by GPU drivers.

[PowerManager](https://developer.android.com/reference/android/os/PowerManager) thermal status is available on API 29+. The test samples between calls about once per second and checks thermal status during generation. It stops at severe thermal status, 10% remaining charge or 50,000 calls. A stopped run returns a partial report and fails the command. An in-flight synchronous call can delay detection. Battery temperature describes the battery cell.

[BatteryManager](https://developer.android.com/reference/android/os/BatteryManager) reports remaining energy in nWh or charge in µAh. The script prefers energy, otherwise multiplying charge loss by median voltage. It suppresses power estimates for emulators, stopped runs, phases under 30 seconds, charging, and unreliable or unchanged counters. A delta requires a common source and stable screen and power-saving states. These are whole-device estimates. Gauge resolution, delayed readings and other processes can dominate small changes. Inspect raw samples before interpreting a delta.

Use the [Apple harness](../../benchmarks/energy/apple/README.md) for a physical iPhone, iPad or Mac. See [accuracy evaluation](../../benchmarks/accuracy/README.md) and [tool routing](../../benchmarks/accuracy/tools/README.md) for task quality.
