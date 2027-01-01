# Flutter and Dart Native

The package uses Dart FFI and the same [request format](../../rust/README.md) as the other clients. It works in a native Flutter app without a platform channel. For Flutter Web use the separate [browser package](../web/README.md).

## Choose the native runtime

The Dart package contains bindings only. With the 0.3.0 SDK release, Android apps can add `implementation("dev.localintelligence:local-intelligence:0.3.0")` and iOS apps can link the LocalIntelligence Swift package at exact version 0.3.0 with `-Wl,-u,_li_execute -Wl,-u,_li_free` in Other Linker Flags. Desktop apps can pass the native library from the matching C++ archive as `libraryPath`. Check [release availability](https://github.com/DeBrie/local-intelligence/releases) first.

For a self-contained mobile plugin, use the matching `local_intelligence-0.3.0.tar.gz` from the SDK release with the path dependency below. Verify it against the release's `SHA256SUMS`. Use one integration to avoid bundling duplicate native libraries.

## Install the mobile archive

From the repository root on macOS, use Python 3.11+, Xcode, CocoaPods and the Rust and Android NDK targets in the [mobile build guide](../../rust/mobile/README.md). Build the archive once and transfer just the archive and checksum to the app workspace.

```sh
LI_MOBILE_VLM=1 python3 sdks/flutter/package.py
cd sdks/dist/flutter
shasum -a 256 -c local_intelligence-0.3.0.tar.gz.sha256
tar -xzf local_intelligence-0.3.0.tar.gz
```

Set the path below relative to the app's pubspec and run `flutter pub get`. Target Android API 24+ or iOS 15+. The plugin supplies native libraries through Android Gradle and iOS Swift Package Manager or CocoaPods. Keep the extracted iOS package local. Its linker settings preserve both Dart FFI symbols in the static binary. Gradle resolves the Android ONNX Runtime dependency during the build. Prepare dependencies and models before going offline.

```yaml
dependencies:
  local_intelligence:
    path: ../local_intelligence
```

Omit `LI_MOBILE_VLM=1` for a smaller portable build. The vision-language option includes GGUF on 64-bit Android and iOS. The two 32-bit Android ABIs retain portable inference. The build checks the FFI entry points on all seven slices. Use `--skip-build` only with matching, previously built SDK and ONNX artifacts.

## Integrate from source

For desktop or manually managed libraries, point the app at this checkout instead of the mobile archive.

```yaml
dependencies:
  local_intelligence:
    path: ../local-intelligence/sdks/flutter
```

Build the native library from the same commit. The first release of the Swift and Android packages did not export the Dart entry points.

* **Android** — Run `rust/mobile/build.sh android sdk` from the repository root. Copy the ABI directories under `sdks/dist/android/` into the app's `android/app/src/main/jniLibs/`. Use minSdk 24+ and add `implementation("com.microsoft.onnxruntime:onnxruntime-android:1.20.0")` to the app's Gradle dependencies for ONNX operations. Avoid including another copy of the Rust library.
* **iOS** — Run `sdks/ios/build.sh`, link both generated XCFrameworks under `sdks/ios/dist/` into Runner, and link libc++, Accelerate, CoreML, Metal and MetalKit. For the static SDK set Other Linker Flags to `$(inherited) -Wl,-u,_li_execute -Wl,-u,_li_free` and retain these symbols in Release builds. The client looks up both symbols in the app process.
* **Desktop** — Build with the command below and pass the absolute path to the dylib, DLL or .so in a trusted app directory. Configure ONNX Runtime as for the [C++ client](../README.md#c-cmake).

## Example

```dart
import 'package:local_intelligence/local_intelligence.dart';

Future<Object?> findFee(String db) async {
  await LocalIntelligence.execute({
    'op': 'rag.index', 'databasePath': db, 'id': 'terms',
    'text': 'The renewal fee is £450.'
  });
  return LocalIntelligence.execute({
    'op': 'rag.answer', 'databasePath': db,
    'question': 'What is the renewal fee?', 'answerMode': 'strict'
  });
}
```

Use a writable app-private path. For incremental output, call `LocalIntelligence.open().executeSync(request, onDelta: callback)` in a worker isolate and forward the strings with a SendPort. Returning false cancels the request. Handle LocalIntelligenceException for native failures.

## Validate the packaged libraries

The packager checks each Android shared library for both Dart entry points. For iOS, it checks the device and simulator architectures, then uses Xcode’s linker to pull in `_li_execute` and `_li_free` for each slice with the same roots used by the podspec and Swift package. The resulting object must define both functions. A missing architecture, failed link or undefined function stops packaging. Use an Xcode installation with the iOS SDK and the Android NDK specified in the mobile build instructions.

## Host verification

```sh
cargo build --locked --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features ffi,full
cd sdks/flutter
dart pub get
dart analyze
dart run test/native.dart "$PWD/../../rust/target/debug/liblocal_intelligence_sdk.dylib"
```

The smoke test checks background execution, native errors, a UTF-8 quote, streaming and cancellation. Device builds require separate app signing and integration tests.

To exercise the same API in Flutter's widget test engine, run the following from the repository root after building the host library. On Linux change the library suffix to `.so`.

```sh
export LI_LIBRARY_PATH="$PWD/rust/target/debug/liblocal_intelligence_sdk.dylib"
cd sdks/tests/flutter
flutter pub get
flutter test
```

The test writes a temporary index from a worker isolate, checks an unsupported question, verifies the source ID and renders the cited answer. It requires no model download.

## Mobile checks

For a clean consumer, create a sibling app with `flutter create --org dev.localintelligence --platforms ios,android check_sdk`. Point its pubspec at the unpacked archive above. Use [mobile.dart](../tests/flutter/mobile.dart) as the app's `lib/main.dart`. Keep the generated application identifiers. Build both targets after setting platform versions and resolving dependencies.

```sh
flutter pub get
flutter build apk --debug --target-platform android-arm64
flutter build ios --simulator --debug
```

Return to the repository root. Prepare the [parity fixtures](../tests/README.md) and optionally [SmolVLM Q8](../VISUAL.md#ask-about-an-image-with-the-native-sdk). Put Android platform tools and command-line tools on PATH. Select running ARM64 test simulators with no existing copy of the test application. The runner checks the app ID, stages the models in the app sandbox and uninstalls the test app on exit.

```sh
python3 sdks/tests/flutter/smoke.py --android "$ANDROID_SERIAL" --app "$APP/build/app/outputs/flutter-apk/app-debug.apk" --vision "$MODELS"
python3 sdks/tests/flutter/smoke.py --ios "$SIMULATOR_UDID" --app "$APP/build/ios/iphonesimulator/Runner.app" --vision "$MODELS"
```

Set `APP` to the app directory and `MODELS` to the folder containing both Q8 files. Expect `LI_PASS Samoyed Dog.` with the vision-language build. Omit `--vision` for MobileNet classification alone. These checks validate mobile packaging, model discovery and inference. Simulator timings cannot predict physical device performance.
