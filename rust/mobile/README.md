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

### Optional GGUF chat

For the standalone SDK, [install a prebuilt GGUF package](../../sdks/gguf/README.md) or build from source as described below.

Enable llama.cpp in a source build to load a local GGUF instruction model on 64-bit Android and iOS. The default packages use ONNX chat and keep the smaller build. Add CMake, Clang, libclang and a C++ toolchain to the [source build prerequisites](#building-from-source). For Android, put CMake on PATH, for example with `export PATH="$ANDROID_HOME/cmake/3.22.1/bin:$PATH"`. The NDK supplies the target compiler.

Keep the environment variable set for both the Rust build and any Gradle or CocoaPods step which can rebuild it. Pick the commands for the app you are building.

```sh
export LI_MOBILE_GGUF=1
# React Native
rust/mobile/build.sh android
(cd apps/playground/android && ./gradlew assembleDebug)
rust/mobile/build.sh ios
(cd apps/playground/ios && pod install)

# Standalone Android or Swift SDK instead
apps/playground/android/gradlew -p sdks/android assembleRelease
sdks/ios/build.sh
```

Rebuild with `LI_MOBILE_GGUF=0` to remove llama.cpp. Query `{"op":"device"}` and check `gguf` before offering GGUF files. A false or absent value means this SDK lacks the feature. Android armeabi-v7a and x86 always use the portable build. A true value describes the compiled engine, not the available RAM or support for every architecture.

Copy a trusted GGUF file to app-private storage. Pass its absolute file path to `chat` or to `rag.answer` as the generator. ONNX chat still takes a directory. For example, with React Native Core:

```ts
import { executeLocal, streamLocal } from '@local-intelligence/core';

export async function chat(filePath: string, prompt: string) {
  if (!(await executeLocal({ op: 'device' })).gguf) {
    throw new Error('This build lacks GGUF chat');
  }
  return streamLocal({ op: 'chat', modelPath: filePath, prompt, maxTokens: 64 },
    (delta) => { console.log(delta); return true; });
}
```

The runtime uses the embedded template by default. To override missing or incompatible metadata, set `chatTemplate` to the format expected by the specific model. Supported overrides are `chatml` (e.g. Qwen2.5 Instruct), `llama2`, `llama3`, `gemma`, `phi3`, `mistral-v1`, `mistral-v3`, `mistral-v3-tekken`, `mistral-v7` and `mistral-v7-tekken`. A prompt template cannot change model architecture support. GGUF chat uses greedy sampling by default. The total context is bounded by the smaller of 8,192 tokens and the model's training limit. Use a short generation budget on memory-constrained devices. Return false to cancel, then send `{"op":"unload"}` to release idle sessions.

The SDK does not download GGUF files. Verify your chosen weights and include required model, [llama.cpp](https://github.com/ggml-org/llama.cpp/blob/master/LICENSE) and dependency notices in your app.

#### Vulkan on Android

Set `LI_MOBILE_GGUF=vulkan` for the Android build and Gradle invocation. The arm64-v8a and x86_64 slices include llama.cpp and the Vulkan shaders. Android 32-bit slices keep the portable engine. iOS slices built with this setting run GGUF on CPU.

```sh
export LI_MOBILE_GGUF=vulkan
export PATH="$ANDROID_HOME/cmake/3.22.1/bin:$PATH"
rust/mobile/build.sh android           # React Native
rust/mobile/build.sh android sdk       # Standalone SDK
```

The build uses the NDK's host `glslc` and downloads the official Khronos Vulkan-Headers and SPIRV-Headers archives at `vulkan-sdk-1.4.341.0` on first use. It verifies both SHA-256 digests before extraction and caches the headers in the Cargo target directory. An offline build can use that cache or set `VULKAN_INCLUDE_DIR` (contains `vulkan/vulkan.hpp`), `SPIRV_HEADERS_INCLUDE_DIR` (contains `spirv/unified1/spirv.hpp`) and `SPIRV_HEADERS_DIR` (contains `SPIRV-HeadersConfig.cmake`) together. To use a different host shader compiler, set `VULKAN_GLSLC` to its absolute path.

The Android runtime loads the system Vulkan loader on demand. The backend requires a Vulkan 1.2 loader and a compatible compute device with 16-bit storage. A simulator can lack these capabilities even when Vulkan is enabled in its graphics settings. Probe with the specific model on the intended device before recommending acceleration.

Some Vulkan 1.1+ drivers expose 16-bit storage in the core API and omit the former extension name. When device creation fails because of a missing extension, the loader retries without that name and still requires the same hardware features. Run the loader regression tests on a Mac or Linux host after preparing the headers.

```sh
target="${CARGO_TARGET_DIR:-rust/target}"
cc -std=c11 -Wall -Werror -pthread -I"${VULKAN_INCLUDE_DIR:-$target/headers/vulkan-sdk-1.4.341.0/include}" \
  rust/mobile/tests/vulkan-loader.c -ldl -o "$target/vulkan-loader-test"
"$target/vulkan-loader-test"
```

#### Metal on Apple devices

Set `LI_MOBILE_GGUF=metal` for the iOS build and pod install to include llama.cpp's Metal backend and embedded shaders in the arm64 device archive. The simulator and 64-bit Android slices still run GGUF on CPU. For a macOS Rust application enable the `metal` Cargo feature on the SDK or runtime crate. These builds keep CPU as the default until you choose a provider.

#### Choosing a GGUF provider

Use `ggufAcceleration` on a GGUF request. It is separate from the ONNX `acceleration` policy used by embedders and other models.

| Policy | Behavior |
| --- | --- |
| `cpu` (default) | Keep the weights and computation on CPU. |
| `auto` | Try Vulkan on Android or Metal on Apple devices, then load on CPU if the provider is unavailable or initialization fails. |
| `metal` | Require an available Metal device and a successful initial decode. Fail if either is missing. |
| `vulkan` | Require an available Vulkan device and a successful initial decode. Fail if either is missing. |

Check `device.ggufMetal` or `device.ggufVulkan` for build support. To check a specific file, probe the model before generation. The probe loads the weights and runs a one-token test when using a GPU. It does not evaluate your prompt.

```ts
const options = { modelPath: filePath, ggufAcceleration: 'auto' } as const;
const { provider, offloadedLayers, fallbackReason } =
  await executeLocal({ op: 'gguf.probe', ...options });
const answer = await executeLocal({ op: 'chat', ...options, prompt, maxTokens: 64 });
```

The probe reports `cpu`, `metal` or `vulkan`. The layer count describes the placement of the decoder layers and output layer. Individual operators may still run on CPU. Automatic CPU fallback reports `metal-unavailable`, `metal-load-failed`, `vulkan-unavailable` or `vulkan-load-failed`. Switching the path or policy evicts the previous GGUF session. Once generation starts, errors and cancellation propagate without replaying the prompt on another provider. A successful probe does not guarantee enough memory for a long prompt.

#### Verify a GGUF model

Use the same file on the build host and a booted iOS simulator. The simulator check exercises the React Native UniFFI bridge directly after the iOS build and pod install. It verifies streaming, cancellation and unload. Optionally set `LI_CHAT_TEMPLATE` to exercise a template override.

```sh
export LI_CHAT_MODEL=/absolute/path/to/model.gguf
cargo test --locked --manifest-path rust/Cargo.toml -p local-intelligence-sdk \
  --features mobile,chat,portable-chat --test gguf -- --include-ignored
SIMULATOR_UDID=YOUR_SIMULATOR_UUID rust/mobile/tests/gguf-ios.sh
```

Append `--integrated` to the simulator command to check constrained output, tool selection, automatic and CPU embedding parity, document masking, hybrid retrieval and reopening the index via the mobile bridge. It requires `dist/parity/language/minilm` and `dist/benchmarks/bert-small-pii/latest`, or set `LI_FIXTURE_ROOT` to a matching `dist` directory. Set `LI_RERANKER` to an optional [cross-encoder directory](../retrieval/README.md#optional-neural-reranking) to exercise passage rescoring.

To require live Metal inference on a Mac, use a local instruction model such as Qwen2.5 0.5B Instruct Q4_K_M that answers the capital of France prompt with Paris. This opt-in test checks that answer on both providers and reports median latency over five warm requests with a 64-token budget. Measurements include a new context and prompt evaluation on each request.

```sh
LI_METAL_BENCH=1 cargo test --locked --manifest-path rust/Cargo.toml \
  -p local-intelligence-sdk --features metal --test gguf -- --include-ignored --nocapture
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
