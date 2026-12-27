# Local accelerator measurements

On this Apple M4 Mac, Metal reduced warm Qwen request latency by about 22%. The smaller SmolLM2 model showed no consistent gain. Core ML helped MobileNet while MiniLM performed better on CPU. Keep CPU as the default and measure each graph and device before selecting a provider.

See the separate [60-second CPU and Metal tests](../../energy/apple/results.md) for request latency, battery readings and thermal state.

## GGUF on the M4

| Model (Q4_K_M) | CPU | Metal | Layers assigned to Metal | Output bytes, CPU / Metal |
| --- | ---: | ---: | ---: | ---: |
| Qwen2.5 0.5B Instruct | 524 ms | 411 ms | 25 | 64 / 64 |
| SmolLM2 135M Instruct | 193 ms | 206 ms | 31 | 186 / 189 |

The numbers are medians of three runs of the [Metal integration test](../../../rust/sdk/tests/gguf.rs). Each run measures five warm requests per provider using a fresh context, the same prompt and a 64-token budget. Rust used the test profile with the native llama.cpp backend. Both providers answered the capital question correctly and passed the cancellation check. SmolLM2 produced different amounts of text, so the timings compare whole requests and cannot establish equal-work throughput.

The test excludes loading weights and compiling Metal shaders. Cold compilation took several seconds. Include startup cost when choosing a provider for short sessions. See [the Mac results and weight checksums](mac.json) and [reproduction steps](../../../rust/mobile/README.md#verify-a-gguf-model).

## ONNX on the M4

| Graph | CPU median | Core ML median | CPU / Core ML load | Cosine to CPU | Recommendation |
| --- | ---: | ---: | ---: | ---: | --- |
| MiniLM | 1.55 ms | 7.21 ms | 77 / 627 ms | 0.99028 | CPU |
| MobileNet | 7.73 ms | 0.79 ms | 9 / 361 ms | 0.99999 | Core ML |

The [benchmark](../../../sdks/INFERENCE.md#measure-an-onnx-graph) used ONNX Runtime 1.20.1, fixed synthetic inputs and five warm graph runs per provider. The timings exclude preprocessing and app overhead. Kernel counts come from a separate profiling session. ONNX Runtime may fuse many operations into one provider kernel. Core ML registration alone does not identify which Apple hardware unit handled an operation.

## Android ARM64 emulator

The [Android test](../../../sdks/tests/README.md#android-hardware-checks) ran on an API 36 ARM64 emulator using ONNX Runtime 1.20.0. NNAPI handled 24 MiniLM kernels but increased median graph latency from 1.37 ms to 5.73 ms. The MobileNet trace showed only CPU kernels even after NNAPI registration. The benchmark recommended CPU for both graphs.

The [emulator report](android-emulator.json) also records successful scanned PDF extraction, neural reranking and GGUF structured output. These measurements establish software behavior in the emulator. They cannot predict performance, battery use or thermal behavior on a physical phone.

### Android Vulkan validation

A later API 36 ARM64 run used the Android emulator with host graphics on an Apple M4. The [integration test](android-vulkan-integration.json) chose Vulkan automatically, offloaded 31 layers of SmolLM2 and produced the structured answer Paris. It also passed the PDF, masking, embedding and neural reranking checks. During development, the emulator rejected a redundant extension name for a feature available in core Vulkan. The original build failed in strict mode and reported `vulkan-load-failed` under `auto`. The loader now retries device creation while retaining the required storage feature.

The [sustained runs](android-vulkan.json) used explicit CPU and Vulkan policies, the same prompt and a 64-token cap. Every stream reconstructed its final response. The SmolLM2 test lasted 12 seconds per policy and the Qwen2.5 test lasted 30 seconds. Each allowed a final in-flight request to finish. Both Q4_K_M models used the SDK release library in a debug test APK. The host was also running builds and evaluations. Use the timing fields for diagnostics only. This experiment provides no phone speedup, battery estimate or thermal qualification.

To reproduce, use the [Android benchmark](../../../sdks/tests/README.md#sustained-android-inference) with `--baseline-seconds 3` and the durations above. Use longer intervals and wireless debugging for phone measurements. See the [tool selection tests](../../accuracy/tools/README.md) for quality checks with these weights.
