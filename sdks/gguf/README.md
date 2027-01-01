# Mobile GGUF packages

Use these optional packages to load a local GGUF instruction model without compiling Rust or llama.cpp in your app. They replace the standalone SDK in that app. Keep the standard distribution for applications that only use portable operations. These packages do not change the React Native build.

| Platform | Artifact from [Verify mobile GGUF packages](../../.github/workflows/mobile-gguf.yml) | Execution |
| --- | --- | --- |
| [Android 24+](../android/GGUF.md) | `android-gguf` with a local Maven repository | CPU and optional Vulkan on arm64-v8a and x86_64. The two 32-bit ABIs retain portable operations only. |
| [iOS 15+](../ios/gguf/README.md) | `swift-gguf` with a local Swift package | CPU and optional Metal on arm64 devices. CPU on arm64 and x86_64 simulators. |

Use artifacts from a successful workflow on a trusted commit. Record the commit alongside the SDK version because multiple builds can use the same version. Extract the Actions download and run `shasum -a 256 -c *.zip.sha256` in the directory containing the inner archive. A checksum checks file integrity. Establish provenance separately through the trusted workflow run. The job does not sign, publish or update an existing release.

## Before offering a model

1. Check `{"op":"device"}`. Enable GGUF only when `gguf` is true. Keep a portable model available for unsupported targets.
2. Install a [verified GGUF](../MODELS.md#use-a-managed-gguf-file) separately. Check the model's terms and budget for both the file and working memory. An available backend does not guarantee enough memory.
3. Probe the actual file and inspect `provider`, `offloadedLayers` and any `fallbackReason`. CPU is the default. Use `auto` to try GPU placement with CPU fallback. A strict `metal` or `vulkan` request fails if it cannot offload.
4. Use the same path and policy for generation. Cancel by returning false from the stream callback. Wait for in-flight work to finish before unloading or replacing weights.

```json
{"op":"gguf.probe","modelPath":"/models/chat.gguf","ggufAcceleration":"auto"}
{"op":"chat","modelPath":"/models/chat.gguf","ggufAcceleration":"auto","prompt":"Describe a sunrise.","maxTokens":32}
{"op":"unload"}
```

## Reproduce the checks

Use Python 3.11+ and follow the platform build instructions linked above. Run `python3 sdks/gguf/fixture.py` from the repository root. It installs the [pinned SmolLM2 135M Q4_K_M test conversion](https://huggingface.co/bartowski/SmolLM2-135M-Instruct-GGUF/tree/09816acd5d99df7be770d85ea30822623dab342c) in `dist/benchmarks` and rejects a conflicting local file. Only the test consumers receive these weights.

Each job builds and unpacks its release archive before running a consumer test. The tests cover CPU placement, streaming, cancellation and reloading on virtual devices. Real GPU placement, battery life, thermal behaviour and memory limits require [physical device measurements](../tests/README.md#sustained-android-inference). Emulator and simulator timings cannot establish those limits.
