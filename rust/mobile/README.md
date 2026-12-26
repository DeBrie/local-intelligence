# Rust on iOS and Android

The React Native core package supplies the [UniFFI bridge](src/lib.rs). Both platforms run WordPiece, PII and sentiment inference, vector storage and passage retrieval in Rust. Android MiniLM also uses Rust tokenization. Swift and Kotlin own platform APIs, model files, scheduling and memory warnings. Core also exposes the [portable SDK requests](../README.md#request-examples) through `executeLocal` and `streamLocal`.

## Using the npm packages

Install core and the feature packages you use, then run CocoaPods on iOS and rebuild your application. Core includes the generated Swift and Kotlin bindings, a static iOS XCFramework and four Android shared libraries. No environment flag, Cargo install or separate SQLite package is required. On iOS, the core pod downloads Microsoft’s ONNX Runtime 1.20.0 from api.nuget.org, verifies the archive checksum and caches the framework under `dist/ort` in the core package. This step requires network access and a writable package directory on first installation, including for storage-only apps. On Android core supplies the ONNX Runtime AAR.

After updating, keep existing database names and table names. The adapters resolve relative paths in the same iOS Library or app group and Android database directory. Remove the old op-sqlite linking and sqliteVec settings if no other library uses them. Close indexes when finished. Each bridge instance owns its connections and releases them on teardown.

## Building from source

Use stable Rust with Cargo, a C compiler and the targets for the platforms you build. Run commands from the repository root. CocoaPods and Gradle bootstrap missing artifacts in a source checkout. Run the scripts explicitly after Rust changes, before testing or packing a release.

### iOS

Use Xcode and CocoaPods on macOS. The static framework includes arm64 devices and arm64 and x86_64 simulators.

```sh
rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios
rust/mobile/build.sh ios
(cd apps/playground/ios && pod install)
```

### Android

Use macOS or Linux with JDK 17. Set ANDROID_HOME to the SDK root and install NDK 27.1.12297006, or point ANDROID_NDK_HOME at the NDK. The script compiles for API 24 and aligns native library segments to 16 KiB.

```sh
rustup target add aarch64-linux-android x86_64-linux-android armv7-linux-androideabi i686-linux-android
rust/mobile/build.sh android
(cd apps/playground/android && ./gradlew assembleDebug)
```

### ONNX Runtime threading

On Android and iOS, ONNX Runtime chooses its own intra-op thread count for PII and sentiment. Each feature can override that setting when its session is created. For example, to keep the previous Android limit for PII while letting sentiment choose automatically, use the following configuration.

```ts
import * as pii from '@local-intelligence/pii';
import * as sentiment from '@local-intelligence/sentiment';

await pii.initialize({ intraOpNumThreads: 2 });
await sentiment.initialize();
```

An explicit value must be an integer from 1 to 256, including the calling thread. Omit the option for automatic mode. To change it, call `pii.cleanup()` or `sentiment.destroy()` and initialize the feature again. After loading, `(await getModelStatus()).intraOpNumThreads` reports the explicit setting if present. Automatic mode leaves this field absent. The React Native semantic-search package uses separate embedding engines. For direct ONNX requests through the [SDK](../README.md#request-examples), supply the option on each request.

The former Android build flag has been retired. Rebuild the app once to pick up the new bindings. Further changes use initialization options. See the [threading comparison](../../benchmarks/perf/android-threading/report.md) for latency and CPU usage.

### Verification and releases

Run the [tokenizer parity check](../tokenizer/README.md), the [workspace tests](../README.md) and the [device benchmarks](../../benchmarks/README.md). To package core on macOS with both toolchains installed, run the following.

```sh
rust/mobile/build.sh all
npm run build
(cd libs/core && npm pack --dry-run)
```

The generated files under `libs/core/dist/mobile` are ignored by Git. The prepack check requires both bindings, the two iOS slices and all four Android ABIs. The release workflows build them before publishing.
