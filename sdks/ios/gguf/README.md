# Swift package with GGUF chat

The optional package targets iOS 15+ and includes the Swift API, ONNX Runtime and llama.cpp. Physical arm64 devices include embedded Metal shaders. Both simulator architectures (arm64 and x86_64) run GGUF on the CPU. The normal Swift SDK keeps its existing ONNX build.

## Install

1. Download the `swift-gguf` artifact from a successful [Verify mobile GGUF packages](https://github.com/DeBrie/local-intelligence/actions/workflows/mobile-gguf.yml) run for a trusted commit. Extract the outer Actions archive.
2. In the extracted directory, check the inner package against its checksum and unzip it.

   ```sh
   shasum -a 256 -c LocalIntelligence-GGUF-*-swift.zip.sha256
   unzip LocalIntelligence-GGUF-*-swift.zip
   ```

3. In Xcode, add the extracted `LocalIntelligence` folder as a local package. Link the `LocalIntelligence` product to your target. Replace any previous copy of this SDK to avoid duplicate symbols. Retain the package and dependency notices in your app.

Supply a verified, app-readable instruction GGUF file separately. See [managed files](../../MODELS.md#use-a-managed-gguf-file). These calls are synchronous, so run them off the main thread.

```swift
import LocalIntelligence

func reply(modelPath: String, prompt: String) throws -> String {
    try Client.call([
        "op": "chat", "modelPath": modelPath, "prompt": prompt,
        "ggufAcceleration": "auto"
    ], as: String.self)
}
```

The default policy is CPU. The example requests Metal with CPU fallback. Use [the placement probe](../../../rust/mobile/README.md#choosing-a-gguf-provider) to inspect the actual provider before benchmarking. A successful probe alone does not establish available memory for a long conversation.

## Build and validate from source

On a Mac with Xcode, an installed iPhone simulator, CMake, Clang, Python 3.11+ and the [Rust build prerequisites](../../../rust/mobile/README.md#building-from-source), run from the repository root.

```sh
rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios
sdks/ios/gguf/package.sh
```

Set `SIMULATOR_UDID` to select an installed iPhone simulator. The script downloads and verifies a test-only SmolLM2 fixture and prepares ONNX Runtime. It unpacks the new archive, checks the binary slices, links a device test bundle without signing and runs Release tests on the simulator. The tests exercise CPU placement, streaming, cancellation, unloading and reloading. The fixture stays outside the distributed package. The zip and checksum appear in `dist/gguf` after verification. Physical Metal inference and sustained power use require separate device tests.
