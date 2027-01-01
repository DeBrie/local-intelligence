# Standalone SDKs

These clients use the same [Rust runtime](../rust/sdk/src/lib.rs). Start with an installed package. The platform sections below also explain source builds from the repository root.

See [Flutter and Dart](flutter/README.md) for native FFI and [the browser SDK](web/README.md) for offline search, chat, vision and speech. The [action parsers](ACTIONS.md), [local server](SERVER.md), [vision-language and image generation adapters](VISUAL.md) and [fleet manager](../tools/fleet/README.md) are optional source features.

## Install a package

If your registry still serves an earlier version, use the [verified GitHub release downloads](RELEASE-DOWNLOADS.md).

[Python](#python) · [Node.js](#typescript) · [React Native](../README.md#react-native-packages) · [Android](#android) · [iOS](#ios) · [C#](#c-net) · [Rust](#rust) · [C++](#c-cmake)

The [installation table](../README.md#install) lists the commands side by side. Each guide below starts with the published package. Expand the source instructions only if you want to build from a checkout.

Try [indexing a passage in Python and searching it in Node.js](../README.md#getting-started). It works with the initial release and needs no model download.

In SDK 0.2.1, the [model manager](MODELS.md) adds discovery, explicit installation, verification and session controls across all clients. Use the checkout installer with the initial releases.

## What runs locally

The table describes this checkout. Build the client and native library from the same source revision for `vision.embed`, `model.compatibility`, `chat.completion`, `document.fields`, `voice.turn`, encrypted storage and the backup, statistics and clearing operations. These additions are outside SDK 0.2.1 and React Native 0.4.0.

See the [CDN model licence audit](models/CDN-LICENSES.md) for the exact checkpoints, commercial use and redistribution requirements. The installer includes the licence and notices with every CDN package.

Use the [shared request reference](../rust/README.md#request-examples) for every client. The build scripts and Python wheel enable the Rust `full` feature. React Native exposes the same operations through `executeLocal` and `streamLocal` in core. Its platform-specific packages remain available separately.

| Operation | Local model and result |
| --- | --- |
| `chat`, generated `rag.answer` | [SmolLM2](models/chat/README.md) with streaming and cancellation |
| `chat.completion` | Portable multi-turn messages with token counts and stop reason. See [server compatibility](SERVER.md) |
| `rag.backup`, `vector.backup`, `rag.stats`, `rag.clear` | [Encrypted snapshots, key rotation and lifecycle](../rust/retrieval/README.md#encrypted-indexes) |
| `voice.turn` | [Transcription, chat and synthesis](models/audio/README.md) |
| `pii`, `pii.redact` | [Detect spans or return only masked text and a count](DOCUMENTS.md#protect-a-text-string) |
| `chat.structured`, `chat.tools` | [Constrained JSON, tool proposals and optional MiniLM routing](INFERENCE.md) |
| `document.extract`, `document.fields`, `document.ingest` | [Offline extraction, masking and page citations](DOCUMENTS.md) |
| `rag.index`, `rag.retrieve`, `rag.answer` | Lexical retrieval or [hybrid search with MiniLM](../rust/retrieval/README.md#hybrid-search-with-the-sdk) |
| `gguf.probe` | [Check GGUF placement and Metal fallback](../rust/mobile/README.md#metal-on-apple-devices) |
| `vision.chat` | [Local photo questions](VISUAL.md#ask-about-an-image-with-the-native-sdk) in the optional `vlm` build |
| `model.compatibility` | [Inspect backends and filter the catalog before installing](MODELS.md#check-compatibility-before-installing) |
| `acceleration.providers`, `acceleration.probe`, `acceleration.benchmark` | [Discover providers and test a local ONNX graph](INFERENCE.md#select-an-onnx-provider) |
| `embed` | [MiniLM](models/language/README.md) returns 384 normalized components |
| `translate` | [Marian](models/language/README.md#translation) with a compatible language pair, tested with English to Spanish |
| `ocr` | [PP-OCR](models/vision/README.md) returns text and line bounds for upright images |
| `vision.embed` | [CLIP image and text search](VISUAL.md#search-images-by-text-or-another-image) returns 512 normalized components for a photo or a phrase |
| `vision.classify`, `vision.detect` | [MobileNet and YOLOX](models/vision/README.md) return labels, scores and object bounds |
| `speech` | [Kokoro INT8 or UINT8](models/audio/README.md) with four US English voices under Apache 2.0. MMS-TTS English is **non-commercial evaluation only (CC BY-NC 4.0)** |
| `transcribe` | [English Wav2Vec2](models/audio/README.md) reads mono 16 or 24 kHz PCM16 WAV and returns text and word times |

The same API supports device information, WordPiece, sentiment, PII spans, model unloading, vector storage, indexing and cited answers. Indexing and passage retrieval work without weights. Use the result of `embed` as a vector for `vector.upsert` or `vector.search`.

Use a worker thread for synchronous calls. Supply trusted app paths and use persistent SQLite files for requests that share an index. Document text and metadata are stored in the database. Token and entity offsets are UTF-16 code units with an exclusive end.

Supply model files separately. The [parity setup](tests/README.md) fetches checksum-verified evaluation fixtures. Review each model's usage terms before distribution. Android and iOS builds include ONNX Runtime. On hosts, set `ORT_DYLIB_PATH` to an ONNX Runtime library with API 20. The optional host feature `LI_FEATURES=full,chat` also enables GGUF files through llama.cpp and requires CMake and Clang. A streaming callback returns true to keep decoding or false to cancel. Cancellation raises a generation error.

## Release idle models under memory pressure

With a build from this checkout, register once for the lifetime of your mobile app. The opt-in handlers coalesce pending warnings, run the SDK’s `{"op":"unload"}` off the UI thread and skip active sessions. A later warning can retry. The next request reloads an evicted model from its local files, so it can take longer. These handlers cover SDK session caches. Apps still own external model objects, including standalone MLX and LiteRT-LM engines.

On iOS, retain the monitor in an app-owned property. Dropping it or calling `stop()` removes the notification observer.

```swift
@MainActor final class AppModels {
    private let pressure = MemoryPressureMonitor()
    func stop() { pressure.stop() }
}
```

On Android, retain the registration and close it when the owner stops. The default responds to running-low, critical, background or stronger trim events and legacy low-memory callbacks. Pass `unloadWhenHidden = true` to also release idle models when the UI becomes hidden. Callback availability varies across Android versions.

```kotlin
val pressure = LocalIntelligence.observeMemoryPressure(applicationContext)
// When the owner stops
pressure.close()
```

Stopping either registration discards queued work. An unload that already started can finish. No notification is guaranteed before the OS terminates a process. Select models within your app’s memory budget and use explicit unloading for predictable lifecycle transitions.

For device validation, load a model and check its loaded status. Exercise a system warning both while idle and during a streamed response. Verify that idle models are released, active generation finishes and the next request can reload from disk. Repeat after stopping the registration to confirm the callback has been removed.

## Install the default models

From a checkout with Python 3.9+ and curl, install all seven [portable defaults](../rust/sdk/src/defaults.json) into a directory of your choice. The complete download is about 511 MB. Specify `--only` to install a subset.

```sh
python3 sdks/models/cdn.py --output ./models
python3 sdks/models/cdn.py --output ./models --only chat ocr
```

The installer verifies the manifest and every file against pinned SHA-256 digests. It omits sample inputs and evaluation-only models. Keep each package directory intact when copying the files to app storage. Pass its parent as `modelRoot` in the same request on every platform.

```json
{"op":"chat","modelRoot":"/absolute/path/to/models","prompt":"What is the capital of France?"}
```

The SDK selects the installed model by operation. Generated `rag.answer` uses the chat default when supplied with `modelRoot`. Omit both model fields for retrieval alone. Use `modelPath` instead of `modelRoot` for custom models or the alternative speech package. Explicit paths take precedence. Inference is offline and a missing model returns an error. Portable `embed` accepts its own [ONNX MiniLM directory](models/language/README.md). In this checkout it can also resolve `minilm-onnx` from `modelRoot`. PII and sentiment retain their existing `modelRoot/<id>/latest` layout.

## Android

For Kotlin or Java on Android API 24+, use [Maven Central](https://central.sonatype.com/artifact/dev.localintelligence/local-intelligence/0.2.1). Ensure `mavenCentral()` is in the dependency repositories in `settings.gradle.kts` or `settings.gradle`. Add the dependency to the app module and sync Gradle.

**Kotlin DSL** in `app/build.gradle.kts`

```kotlin
dependencies {
    implementation("dev.localintelligence:local-intelligence:0.2.1")
}
```

**Groovy DSL** in `app/build.gradle`

```groovy
dependencies {
    implementation 'dev.localintelligence:local-intelligence:0.2.1'
}
```

Gradle resolves JNA, ONNX Runtime and the Kotlin standard library from the published dependency metadata.

<details>
<summary>Build from source</summary>

Install JDK 17, Android SDK 35 and the [NDK and Rust targets](../rust/mobile/README.md#android). The Gradle library builds the four Android ABIs and generates Kotlin bindings. The command uses the existing Gradle wrapper only.

```sh
apps/playground/android/gradlew -p sdks/android assembleRelease
```

For a source dependency, include `sdks/android` as a Gradle library module in an app with the Android library and Kotlin Android plugins available. Add `implementation(project(":local-intelligence"))` after mapping that project name to the module in settings. For a binary dependency, copy `sdks/android/build/outputs/aar/local-intelligence-release.aar` into the app's `libs` and supply the AAR's dependencies explicitly.

```kotlin
dependencies {
    implementation(files("libs/local-intelligence-release.aar"))
    implementation("net.java.dev.jna:jna:5.17.0@aar")
    implementation("com.microsoft.onnxruntime:onnxruntime-android:1.20.0")
    implementation("org.jetbrains.kotlin:kotlin-stdlib:2.4.20")
}
```

</details>

In Kotlin, use the JSON object overload or pass a JSON string to get a raw response.

```kotlin
import com.localintelligence.LocalIntelligence
import org.json.JSONObject

fun index(path: String) = LocalIntelligence.execute(
    JSONObject().put("op", "rag.index").put("databasePath", path)
        .put("id", "guide").put("text", "Press reset for four seconds.")
)
```

Java can use the same static methods. Pass the same absolute app-private database path used for indexing.

```java
import com.localintelligence.LocalIntelligence;
import org.json.JSONObject;
import org.json.JSONException;
import uniffi.local_intelligence_sdk.SdkException;

class Guide {
    static JSONObject answer(String path) throws SdkException, JSONException {
        return (JSONObject) LocalIntelligence.execute(new JSONObject()
            .put("op", "rag.answer").put("databasePath", path)
            .put("question", "How long do I press reset?"));
    }
}
```

Use `LocalIntelligence.stream(json, listener)` in Kotlin or Java for chat and generated answers. Both languages can also call `LocalIntelligence.device()` and `LocalIntelligence.tokenize(vocabPath, text)`.

## iOS

For iOS 15+, open **File → Add Package Dependencies** in Xcode. Paste the following repository URL, choose **Exact Version** `0.2.1` and add the `LocalIntelligence` product to your app target.

```text
https://github.com/DeBrie/local-intelligence.git
```

For a Swift package, add this entry to the package’s `dependencies` array in `Package.swift`.

```swift
.package(url: "https://github.com/DeBrie/local-intelligence.git", exact: "0.2.1")
```

Add the product to your target’s `dependencies` array.

```swift
.product(name: "LocalIntelligence", package: "local-intelligence")
```

Use the [SDK release tag](https://github.com/DeBrie/local-intelligence/releases/tag/0.2.1). It includes the Swift package manifest and pins both binary frameworks.

<details>
<summary>Build from source</summary>

Install Xcode and the [iOS Rust targets](../rust/mobile/README.md#ios), then run `sdks/ios/build.sh`. The script prepares the Rust library, Swift bindings and checksum-verified ONNX Runtime 1.20.0. The first build needs network access for ONNX Runtime. Add `sdks/ios` as a local package in Xcode and link the LocalIntelligence product. Rebuild after Rust changes.

</details>

```swift
import LocalIntelligence

struct Answer: Decodable {
    let answer: String?
}

func answer(path: String) throws -> String? {
    try Client.call(["op": "rag.answer", "databasePath": path,
                     "question": "How long do I press reset?"], as: Answer.self).answer
}
```

Use `Client.device()` and `Client.tokenize(vocabPath:text:maxLength:)` for typed results, or `try execute(request: json)` for raw JSON. For streaming, pass a `DeltaListener` to `try stream(request: json, listener: listener)`. Native request failures throw `SdkError`.

## Python

The [PyPI package](https://pypi.org/project/local-intelligence-sdk/) provides wheels for CPython 3.9+ on macOS arm64 and Linux x64. Choose one command in your project or virtual environment.

```sh
python3 -m pip install local-intelligence-sdk
```

```sh
uv add local-intelligence-sdk
```

```sh
poetry add local-intelligence-sdk
```

Import `local_intelligence_sdk` with underscores. For the embedding example, set [`ORT_DYLIB_PATH`](#what-runs-locally) and point `modelPath` at the [MiniLM ONNX files](models/language/README.md).

<details>
<summary>Build from source</summary>

Use Python 3.9 or later and maturin. From the repository root, run `(cd rust/sdk && maturin build --locked --out ../../sdks/dist/packages)`. Install the wheel for your platform with pip and set `ORT_DYLIB_PATH` before running inference.

</details>

```python
import json
from local_intelligence_sdk import execute

request = {"op": "embed", "modelPath": "dist/parity/language/minilm", "text": "Open the door"}
embedding = json.loads(execute(json.dumps(request)))
```

Use `stream(request_json, callback)` with chat or generated RAG. Return a boolean from the callback. Request errors raise `ValueError`.

## TypeScript

For JavaScript or TypeScript running in Node.js, install [`@local-intelligence/sdk`](https://www.npmjs.com/package/@local-intelligence/sdk) with one of these commands. The native addon supports macOS and Linux (glibc) on x64 and arm64.

```sh
npm install @local-intelligence/sdk
```

```sh
pnpm add @local-intelligence/sdk
```

```sh
yarn add @local-intelligence/sdk
```

```sh
bun add @local-intelligence/sdk
```

For a mobile app, use [React Native core](../README.md#react-native-packages).

<details>
<summary>Build from source</summary>

Use a Node.js process on the build host's OS and architecture. Run `npm ci` at the root and `(cd sdks/typescript && npm pack)`. Install the resulting tarball into the consuming app. For development, `npm --prefix sdks/typescript run build` prepares the local module.

</details>

```ts
import { execute } from '@local-intelligence/sdk';

const databasePath = './guide.sqlite';
execute({ op: 'rag.index', databasePath, id: 'guide', text: 'Press reset for four seconds.' });
const result = execute({ op: 'rag.answer', databasePath, question: 'How long do I press reset?' });
console.log(result.answer, result.sources);
```

The `op` selects the response type. Use `stream(request, onDelta)` with a local `modelPath` directory.

## C# (.NET)

The [NuGet package](https://www.nuget.org/packages/LocalIntelligence/) targets .NET 10 on macOS arm64 and Linux x64. Run the .NET CLI in the directory containing your project file.

```sh
dotnet add package LocalIntelligence
```

Alternatively, add a reference inside an `ItemGroup` in your `.csproj` and run `dotnet restore`.

```xml
<PackageReference Include="LocalIntelligence" Version="0.2.1" />
```

<details>
<summary>Build from source</summary>

Run `rust/sdk/build.sh ffi`. Reference [LocalIntelligence.csproj](csharp/LocalIntelligence.csproj) or run `dotnet pack sdks/csharp -o sdks/dist/packages` to build a local NuGet package for the build host. The project copies the native library to the output directory. Set `-p:NativeDir=/absolute/path` for another library location.

</details>

```csharp
using LocalIntelligence;
using System.Text.Json;

var device = Client.Call<JsonElement>(new { op = "device" });
Console.WriteLine(device.GetProperty("cpuThreads"));
```

Use `Client.Execute(json)` for raw JSON. Both methods accept an optional `Func<string, bool>` for streaming. Request failures throw `InvalidOperationException`.

## C++ (CMake)

Download the C++17 archive for [Apple Silicon macOS](https://github.com/DeBrie/local-intelligence/releases/download/0.2.1/local-intelligence-cpp-osx-arm64.tar.gz) or [Linux x64](https://github.com/DeBrie/local-intelligence/releases/download/0.2.1/local-intelligence-cpp-linux-x64.tar.gz). Extract it into `vendor/local-intelligence` in your project. The archive includes the headers, CMake project and shared library.

After defining your executable in `CMakeLists.txt`, replace `my_app` with your target name.

```cmake
add_subdirectory(vendor/local-intelligence)
target_link_libraries(my_app PRIVATE LocalIntelligence::SDK)
```

<details>
<summary>Build from source</summary>

Run `rust/sdk/build.sh ffi`, then add the [CMake project](cpp/CMakeLists.txt) to your build.

```cmake
add_subdirectory(path/to/local-intelligence/sdks/cpp local-intelligence)
target_link_libraries(my_app PRIVATE LocalIntelligence::SDK)
```

</details>

```cpp
#include <iostream>
#include <local_intelligence.hpp>

int main() {
    std::cout << local_intelligence::execute(R"({"op":"device"})") << '\n';
}
```

Pass a UTF-8 JSON string and optionally a callback accepting `std::string_view`. Copy fragments you need after the callback returns. Request failures throw `std::runtime_error`. The wrapper frees success and error messages. If calling the [C ABI](cpp/include/local_intelligence.h) directly, release each output with `li_free`.

For deployment, ship the library from the archive’s `native/` directory (or `rust/target/debug/native` for source builds) with the app and configure its library search path. Set `LI_NATIVE_DIR` in CMake to link an alternate build. The host scripts produce development binaries for macOS or Linux. On macOS, use Xcode with `xcrun tapi` to generate the linker stub.

## Rust

Add the [SDK crate](https://crates.io/crates/local-intelligence-sdk) with the `full` feature for all portable engines, including the retrieval example below. Audio requires Rust 1.92+.

```sh
cargo add local-intelligence-sdk --features full
```

Alternatively, add this entry to `Cargo.toml` under `[dependencies]`.

```toml
local-intelligence-sdk = { version = "0.2.1", features = ["full"] }
```

For retrieval alone, replace `full` with `retrieval`.

<details>
<summary>Build from source</summary>

Use the [SDK crate](../rust/sdk/Cargo.toml) directly. Adjust the path relative to your Cargo manifest. By default the crate provides device information and tokenization. Select `full` for parity, or choose individual features from the manifest.

```toml
[dependencies]
local-intelligence-sdk = { path = "../local-intelligence/rust/sdk", features = ["full"] }
```

</details>

```rust
use local_intelligence_sdk::retrieval::{Rag, RetrievalOptions};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut index = Rag::open("guide.sqlite", "rag_index")?;
    index.index("guide", "Press reset for four seconds.", Default::default(), 800)?;
    let result = index.answer("How long do I press reset?", RetrievalOptions::default())?;
    println!("{:?}", result.answer);
    Ok(())
}
```

The SDK re-exports `runtime`, `tokenizer` and feature-gated `retrieval`. Use `local_intelligence_sdk::execute(request)` to exchange the same JSON as the other clients.

## Verify

Run the [real-model parity suite](tests/README.md) for cross-client comparisons. The following smaller checks also work without downloading the evaluation weights.

```sh
# Requires npm ci, a C++ compiler, CMake, .NET 10 SDK, Python 3.9+ and Rust
sdks/tests/run.sh
# With an emulator connected
apps/playground/android/gradlew -p sdks/android connectedDebugAndroidTest
# Substitute an installed simulator name after building the Swift package
(cd sdks/ios && xcodebuild -scheme LocalIntelligence -destination 'platform=iOS Simulator,name=iPhone 17' test)
```

The host suite reopens a shared SQLite database and compares clients against Python. Set `ORT_DYLIB_PATH` with the local benchmark models to include ONNX checks. Set both `LI_CHAT_MODEL` and the chat build feature for streaming and cancellation checks.
