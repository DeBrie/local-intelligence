# SDK parity checks

The same ordered requests run in Rust, Python, TypeScript for Node.js, C++, C#, Android Kotlin, Android Java, iOS Swift, and React Native on Android and iOS. The React Native tests call the public `models`, `executeLocal` and `streamLocal` methods in core. Platform-specific providers such as Foundation Models, system voices and MediaPipe use different models and are outside this comparison.

## Host preparation

Start in the repository root with Rust 1.92+, Python 3.9+, curl, Node.js 22, CMake, a C++17 compiler and .NET 10. Set `ORT_DYLIB_PATH` to an ONNX Runtime shared library supporting API 20. The [manual host workflow](../../.github/workflows/sdk-parity.yml) shows how to obtain it from the Python wheel.

The fixture installer downloads and verifies the model assets under `dist/benchmarks` and `dist/parity`. The default [speech profile](../models/audio/README.md) is Apache 2.0 Kokoro INT8. Optional MMS-TTS English weights are **non-commercial evaluation only (CC BY-NC 4.0)**. The models are separate from the SDK packages.

```sh
npm ci
python3 sdks/models/fetch.py
sdks/tests/run.sh --parity --clients rust python typescript cpp csharp
```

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

The [runner](parity.py) checks 25 distinct operations in 31 requests per client, using fresh SQLite and WAV paths. Each result must meet the fixture expectations and the applicable Rust comparison. A successful build alone cannot pass these checks.

- [Chat](../models/chat/README.md) must match the Rust completion and mention Paris. Each client checks that deltas reconstruct the completion and returning false cancels generation. Retrieval checks include quotes, a generated answer with sources and a no-match response after deletion.
- [Embeddings and translation](../models/language/README.md) require 384 normalized components, a reference component, cosine similarity above 0.99 and the exact Spanish translation for the English fixture.
- [Vision and OCR](../models/vision/README.md) check the ranked labels, scores, detected objects, normalized boxes and text. OCR needs known words, matching line count, aligned line bounds and at least 95% character similarity.
- [Audio](../models/audio/README.md) checks English transcription, ordered word times and at least 90% word-sequence similarity for the prerecorded clip. Speech must create a non-silent mono PCM16 WAV at the expected rate (24 kHz for Kokoro, 16 kHz for MMS) with the reported duration. Each client then transcribes its own generated file and must recover the phrase “front door”. Synthesis can vary, so waveform bytes may differ.
- Catalog entries, model status, device info, UTF-16 offsets, PII spans, sentiment, model unload and vector operations have independent assertions or exact comparisons.

The fixtures establish compatibility for these model profiles and inputs. They do not measure production accuracy, physical-device performance or support for arbitrary model architectures.
