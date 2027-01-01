# Constrained chat, tools and hardware selection

SDK 0.2.1 and React Native 0.4.0 support constrained generation and tool proposals. Multi-turn `chat.completion` and Qualcomm HTP require a build from this checkout. The shared SDK's `full` feature includes the ONNX chat engine, hybrid retrieval and [document import](DOCUMENTS.md). Add the Rust `chat` feature for llama.cpp on hosts or follow the [mobile GGUF build guide](../rust/mobile/README.md#optional-gguf-chat). Check `{"op":"device"}` for `gguf: true` before offering GGUF files.

Use the shared execution API with an installed `modelRoot`, an explicit SmolLM2 ONNX directory or a local GGUF file as `modelPath`. Supply only one location. Install weights before going offline. The SDK uses the GGUF's embedded chat template unless you supply a supported `chatTemplate` override.

## Apply a local LoRA adapter

Use a source build with `chat` enabled and a trusted GGUF adapter trained for the exact base model. Check [backend availability](MODELS.md#check-compatibility-before-installing) before loading the weights.

```json
{"op":"chat","modelPath":"/models/base.gguf","adapterPath":"/models/notes.gguf","adapterScale":0.8,"prompt":"Summarize the notes."}
```

The optional scale defaults to 1 and must be finite and between −16 and 16. Each request selects one adapter. Omit both adapter fields to return to the base model. The native cache distinguishes canonical file paths, adapter scale and acceleration settings. Unload the session before replacing files in place. ONNX directories cannot use these adapters. See [native vision](VISUAL.md#ask-about-an-image-with-the-native-sdk) for the offline regression test and [the Python server](SERVER.md) for MLX adapters.

## Send a conversation

The portable engine in the source checkout accepts an optional initial system or developer instruction and a history of text messages ending in a user question. Supply the complete history on every request. Role boundaries are encoded by the local tokenizer. The SDK keeps no conversation history between requests.

```json
{"op":"chat.completion","modelRoot":"./models","messages":[{"role":"user","content":"What is the capital of France?"}],"maxTokens":32}
```

The result contains `text`, `finishReason` (`stop` or `length`) and `usage` with `prompt_tokens`, `completion_tokens` and `total_tokens`. Streaming emits only the incremental text. Use a maximum of 128 messages and 65,536 bytes of message text within the model's 8,192-token context. For a loopback HTTP endpoint, see the [local server](SERVER.md).

## Extract a typed value

Send this request through `execute` or React Native Core's `executeLocal`.

```json
{
  "op": "chat.structured",
  "modelRoot": "./models",
  "prompt": "Which country is Paris in?",
  "schema": {
    "type": "object",
    "properties": {
      "country": { "type": "string", "enum": ["France", "Spain"] }
    },
    "required": ["country"]
  }
}
```

Decoding filters candidate tokens against the schema. The result is a complete object such as `{"country":"France"}`. The shape is constrained, but the model can still choose an incorrect value. These operations do not stream partial JSON. Raise `maxTokens` (default 128) if decoding ends with `INCOMPLETE_OUTPUT`.

The supported JSON Schema subset has a top-level object with `properties`. Objects are closed. Use `required` for mandatory fields. Omitted or empty `required` makes the decoder emit all declared keys. Nested objects, arrays with `items`, strings, integers, numbers, booleans and null are supported. Scalar types accept `enum`. Strings accept `minLength` and `maxLength` between 0 and 1,024. Other constraints such as `pattern`, `oneOf` and references are unsupported. Keep schemas small for the model's context window. Limits include nesting depth 8, 64 keys per object, 128 choices per enum and 32 KiB for the specification. Compiled grammar size and memory limits may reject complex schemas earlier.

## Select a tool

```json
{
  "op": "chat.tools",
  "modelPath": "/models/instruct.gguf",
  "prompt": "What's the weather in Paris?",
  "toolChoice": "required",
  "tools": [{
    "name": "weather",
    "description": "Read the cached weather for a city",
    "parameters": {
      "type": "object",
      "properties": {"city": {"type": "string", "minLength": 1, "maxLength": 32}},
      "required": ["city"]
    }
  }]
}
```

The shared SDK returns one proposal such as `{"name":"weather","arguments":{"city":"Paris"}}`. The default `toolChoice` is `auto`, which also permits `null`. Set `required` to force one proposal or pass the exact tool name. Supply 1–32 uniquely named tools. Use letters, digits, underscores or hyphens in names up to 64 ASCII characters.

The shared API never runs a handler. Validate arguments and permissions against application state, especially for prompts containing document text. Ask for confirmation before sensitive actions. React Native's `selectTool` returns the proposal for review. Its `callTool` helper immediately runs the matching application-supplied handler when selected. Only pass handlers already authorized for that request.

### Semantic tool routing

Add `toolRouting` to `chat.tools` to let a local MiniLM encoder choose among the tool descriptions. This requires `language` and either `chat` or `portable-chat`. The `full` build includes both MiniLM and the portable chat engine. This example needs only the [MiniLM directory](models/language/README.md).

```json
{
  "op": "chat.tools",
  "prompt": "When does the next train leave?",
  "toolRouting": {
    "modelPath": "/models/minilm",
    "minSimilarity": 0.70,
    "minMargin": 0.10
  },
  "tools": [
    {"name":"train_times","description":"When is the next train?","parameters":{"type":"object","properties":{}}},
    {"name":"ticket_refund","description":"Get a refund on a purchased ticket","parameters":{"type":"object","properties":{}}}
  ]
}
```

- Give each tool a distinct, nonempty description. Omit `toolChoice` or use `auto`. The router returns `null` on ties, weak similarity or an insufficient lead over the runner-up. With one tool and no negative examples only the similarity cutoff applies.
- Both thresholds accept values from 0 to 1. Defaults are 0.45 minimum cosine similarity and 0.05 minimum lead. The example uses stricter settings to reduce false selections. Scores are uncalibrated. Measure how often supported and unsupported requests are accepted on a separate development set before deploying.
- If the selected tool takes no arguments, the response contains its name and `arguments: {}`. Otherwise supply a top-level chat `modelPath` or `modelRoot` in addition to the encoder. The generator can only supply arguments conforming to the selected schema. An encoder failure raises an error and never falls back to unrestricted selection.
- Only the most recent catalog's descriptions, examples and vectors are cached in the encoder session. Unloading the session clears them. The router rejects inputs that exceed the encoder's sequence limit.

#### Distinguish similar unsupported requests

With a source build, optionally add these fields inside `toolRouting`. Use application-defined examples and avoid storing user prompts in the catalog.

```json
{
  "modelPath": "/models/minilm",
  "minSimilarity": 0.70,
  "minMargin": 0.10,
  "examples": {
    "train_times": ["Show upcoming departures"],
    "ticket_refund": ["Return my unused ticket"]
  },
  "negativeExamples": ["Buy a train ticket", "Check my refund status"]
}
```

The router scores each tool by its closest description or example. All negative examples form a separate group that can only cause abstention. The winning tool must beat that group and every other tool by the configured margin. A tie returns `null`. The two fields together accept 256 examples, each nonblank and at most 1,024 UTF-8 bytes within the encoder token limit. Unknown tool names fail validation. Extra examples add encoding work when the catalog changes.

In the [Banking77 evaluation](../benchmarks/accuracy/tools/README.md) adding examples reduced unsupported proposals from 43 to 12 at the same thresholds. Keep authorization and confirmation in the application.

## Select an ONNX provider

Existing requests default to `"acceleration":"cpu"`. Set `"acceleration":"auto"` at the top level of an ONNX inference request to try available providers in order. This also applies to the MiniLM encoder for [hybrid retrieval](../rust/retrieval/README.md#hybrid-search-with-the-sdk). For GGUF, use the separate `ggufAcceleration` option below. Platform chat adapters have their own execution policies.

```json
{"op":"acceleration.providers"}
```

The result lists providers advertised by the loaded runtime on this platform. The candidate order is `coreml`, `nnapi`, `cuda`, `directml`, then `cpu`, skipping unavailable providers. The app must supply an ONNX Runtime build with the chosen provider and its dependencies. Test a specific graph before committing to a provider.

```json
{"op":"acceleration.probe","modelPath":"/models/minilm-onnx/model_quantized.onnx","acceleration":"auto"}
```

The probe opens an individual ONNX file and returns the registered provider, for example `{"provider":"coreml"}`. With `auto`, session creation failures trigger the next candidate. An explicit provider name makes an unavailable provider or startup failure an error. Inference errors after initialization are returned to the caller. ONNX Runtime can still run individual operations on CPU. Measure end-to-end latency and compare outputs with CPU on your target devices.

## Measure an ONNX graph

Use `acceleration.benchmark` on a worker thread to compare the CPU and advertised providers on the target device. Choose `embed` for the MiniLM graph or `vision.classify` for MobileNet. This opt-in diagnostic requires a trusted local graph file and a writable private scratch directory. It uses synthetic inputs and removes temporary traces after profiling.

```ts
import { executeLocal } from '@local-intelligence/core';

const stats = await executeLocal({
  op: 'acceleration.benchmark',
  modelPath: mobileNetDirectory + '/mobilenet.onnx',
  workload: 'vision.classify',
  scratchPath: appCacheDirectory,
});
const labels = await executeLocal({
  op: 'vision.classify', modelPath: mobileNetDirectory, imagePath,
  acceleration: stats.recommended,
});
```

Each successful result reports session load time, median graph time over five warm runs, raw output cosine similarity to CPU and kernel counts from a separate profiling session. A fused subgraph can count as a single kernel. An empty map means placement could not be verified. The recommendation requires a measured non-CPU kernel, cosine of at least 0.999 and a median more than 5% faster than CPU. Otherwise it returns CPU. The SDK keeps the first compatible provider policy for `auto`. To require a provider, apply `recommended` explicitly.

### Reuse measurements

After running the benchmark in this checkout, set `acceleration: 'measured'` on an embedding, routing or classification request in the same process. Use the same graph and `intraOpNumThreads` setting. The next session tries the recommended accelerator, falling back to CPU if unavailable or unable to open the graph. CPU is also used before calibration and for graphs with no matching result. QNN still needs explicit selection.

The runtime remembers up to 16 accelerator choices in memory. It checks canonical path, file length, modification time and thread setting when opening the graph. It stores no user inputs. Existing sessions keep their provider until unloaded. After changing weights, unload the old session and repeat the benchmark. Use `acceleration.probe` with `measured` and the graph file path to check the selected provider.

Timing excludes file decoding, preprocessing and cold load. Verify task quality, energy use and end-to-end latency with representative inputs before deploying. Repeat when the graph, runtime or device changes. MobileNet reuses one session per process and replaces it on a path or policy change. Use `unload` to release idle sessions.

## Accelerate GGUF generation

Build with `LI_MOBILE_GGUF=vulkan` for 64-bit Android, `LI_MOBILE_GGUF=metal` for physical iOS devices, or the Rust SDK's `metal` feature on macOS. Set `ggufAcceleration` on GGUF chat, structured output, tool and generated RAG requests. Use `auto` to try the compiled GPU backend with CPU fallback. Set `vulkan` or `metal` to require successful GPU placement. CPU is the default. Check `gguf.probe` for the actual provider, offloaded layers and any fallback reason before benchmarking.

```json
{"op":"gguf.probe","modelPath":"/models/instruct.gguf","ggufAcceleration":"auto"}
```

See [Android Vulkan](../rust/mobile/README.md#vulkan-on-android) and [Metal setup and diagnostics](../rust/mobile/README.md#metal-on-apple-devices) for device flags, layer placement and fallback reasons. When combining hybrid retrieval and a GGUF generator, `acceleration` controls the ONNX models and `ggufAcceleration` controls generation.

## Qualcomm HTP on dedicated NPU hardware

Use `"acceleration":"qnn"` with a Qualcomm [QNN execution provider](https://onnxruntime.ai/docs/execution-providers/QNN-ExecutionProvider.html) build of ONNX Runtime that advertises QNN and supports API 20. This requires an ARM64 Android, Windows or Linux target with matching Qualcomm HTP libraries, firmware and a compatible graph. The stock CPU distribution does not supply these components. Package the vendor libraries in a trusted native library directory, subject to their distribution terms. The SDK selects only `libQnnHtp.so` or `QnnHtp.dll`, disables CPU fallback and keeps graph I/O quantization on the accelerator. No backend path is accepted from a request.

1. Check `{"op":"acceleration.providers"}` for `qnn`.
2. Run `{"op":"acceleration.probe","acceleration":"qnn","modelPath":"/app/model-qdq.onnx"}`. Use a supported fixed-shape quantized model. Registration, library or unsupported graph failures should stop the request.
3. For the supported benchmark shapes, run `acceleration.benchmark` and check for nonzero `QNNExecutionProvider` kernels, agreement with CPU and measured latency before choosing QNN. The diagnostic enumerates providers, while ordinary `auto` inference skips QNN.

Provider policy tests run on any host. Physical Snapdragon placement and speed require a separate hardware run.

### Verify an operator-supplied Android graph

Use an authorized physical ARM64 test device. Prepare a trusted local JNI directory with a single `arm64-v8a/` subdirectory containing a QNN-enabled `libonnxruntime.so`, `libQnnHtp.so` and all other required vendor `.so` files. Use regular files. The operator provides compatible firmware, runtime dependencies and HTP support for the device. The repository does not distribute those binaries.

Set `LI_QNN_JNI_DIR` only for the instrumentation build. It replaces the stock debug runtime with the local libraries in the test APK. Release builds retain the usual ONNX Runtime dependency. Keep vendor test APKs private. From a checkout with the [Android prerequisites](tests/README.md#android-preparation) and cached build dependencies, run the following commands.

```sh
LI_QNN_JNI_DIR=/trusted/qnn/jniLibs apps/playground/android/gradlew \
  -p sdks/android --offline assembleDebugAndroidTest
adb -s "$ANDROID_SERIAL" install -r \
  sdks/android/build/outputs/apk/androidTest/debug/local-intelligence-debug-androidTest.apk
python3 sdks/tests/android-hardware.py --serial "$ANDROID_SERIAL" \
  --policy qnn --workload vision.classify --qnn-graph /trusted/classifier-qdq.onnx \
  --output qnn-report.json
```

Use one standalone ONNX graph with embedded weights that runs on both CPU and QNN. The benchmark supports two fixed input signatures.

| Workload | Input | Output |
| --- | --- | --- |
| `vision.classify` | One float32 tensor `[1,3,224,224]` | One float32 tensor `[1,1000]` |
| `embed` | Three int64 tensors `[1,16]` named `input_ids`, `attention_mask` and `token_type_ids` | Float32 `last_hidden_state` of shape `[1,16,384]` |

The runner stages only the supplied graph and a configuration in the test app's private directory. It compares host and device SHA-256 digests and checks for a 64-bit ARM process, advertised QNN support and a successful explicit QNN probe. It rejects missing or mixed kernel placement, nonpositive median timings and CPU cosine agreement below 0.999. The CPU and QNN profile sessions must each record at least one node for their own provider and no nodes for other providers. Failed device checks return a nonzero exit status and retain the diagnostic report when the device returned one.

The report includes raw benchmark results and the ratio of CPU to QNN median latency over five timed runs after warmup. A ratio above one means QNN was faster on this fixture. Verified placement may still be slower. This fixed-input check does not measure task accuracy, sustained performance or battery use. Run `python3 sdks/tests/android_qnn_test.py` to exercise the host verifier without a device.

### Speculative decoding for GGUF

With the Rust `chat` feature, use `gguf.speculative` for greedy prompt lookup. This is most useful to test on repeated text such as structured lists and document edits. It uses the same local GGUF, chat template and optional adapter as `chat`. No draft model or additional weights are needed.

```json
{"op":"gguf.speculative","modelPath":"/models/chat.gguf","prompt":"Repeat exactly: red green blue red green blue red green blue.","maxTokens":32,"draftTokens":4,"ggufAcceleration":"cpu"}
```

The runtime looks for a recent matching sequence of two to five tokens in the last 1,024 committed tokens. It proposes up to `draftTokens` following tokens (1–8, default 4). The target model verifies proposals in one batch. Only verified text reaches the callback. A mismatch removes the rejected suffix from the KV cache. Use ordinary `chat` for architectures that cannot remove a partial sequence. Context and cancellation follow the same limits as GGUF chat. Sampling constraints and multimodal inputs are outside this operation.

The response contains `text`, the number of generated tokens (`generated`), total draft tokens submitted (`proposed`), matched draft tokens (`accepted`) and target decode calls after prefill (`rounds`). Discarded proposals still count towards `proposed`. A high acceptance ratio alone cannot establish a latency improvement. Compare actual elapsed time and output against `chat` with the same weights, prompt, device and settings. Batch-dependent numerical differences can change close token choices.

With `LI_CHAT_MODEL` pointing to the SmolLM2 135M Instruct Q4_K_M fixture, run the focused CPU comparisons from the repository root.

```sh
cargo test --manifest-path rust/Cargo.toml -p local-intelligence --features chat --release --lib speculative -- --include-ignored --nocapture
cargo test --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features chat --release --lib speculative -- --include-ignored
```
