# Constrained chat, tools and hardware selection

These features are available in SDK 0.2.1 and React Native 0.4.0. The shared SDK's `full` feature includes the ONNX chat engine, hybrid retrieval and [document import](DOCUMENTS.md). Add the Rust `chat` feature for llama.cpp on hosts or follow the [mobile GGUF build guide](../rust/mobile/README.md#optional-gguf-chat). Check `{"op":"device"}` for `gguf: true` before offering GGUF files.

Use the shared execution API with an installed `modelRoot`, an explicit SmolLM2 ONNX directory or a local GGUF file as `modelPath`. Supply only one location. Install weights before going offline. The SDK uses the GGUF's embedded chat template unless you supply a supported `chatTemplate` override.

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

- Give each tool a distinct, nonempty description. Omit `toolChoice` or use `auto`. The router returns `null` on ties, weak similarity or an insufficient lead over the runner-up. With one tool only the similarity cutoff applies.
- Both thresholds accept values from 0 to 1. Defaults are 0.45 minimum cosine similarity and 0.05 minimum lead. The example uses stricter settings to reduce false selections. Scores are uncalibrated. Measure how often supported and unsupported requests are accepted on a separate development set before deploying.
- If the selected tool takes no arguments, the response contains its name and `arguments: {}`. Otherwise supply a top-level chat `modelPath` or `modelRoot` in addition to the encoder. The generator can only supply arguments conforming to the selected schema. An encoder failure raises an error and never falls back to unrestricted selection.
- Only the most recent catalog's description vectors are cached in the encoder session. Unloading the session clears them. The router rejects inputs that exceed the encoder's sequence limit.

See [routing accuracy and abstention rates](../benchmarks/accuracy/tools/README.md). Even the stricter policy selected a tool for 45 unsupported requests. Keep authorization and confirmation in the application.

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

Each successful result reports session load time, median graph time over five warm runs, raw output cosine similarity to CPU and kernel counts from a separate profiling session. A fused subgraph can count as a single kernel. An empty map means placement could not be verified. The recommendation requires a measured non-CPU kernel, cosine of at least 0.999 and a median more than 5% faster than CPU. Otherwise it returns CPU. The SDK keeps the first compatible provider policy for `auto`. Apply `recommended` explicitly to use the measured result.

Timing excludes file decoding, preprocessing and cold load. Verify task quality, energy use and end-to-end latency with representative inputs before deploying. Repeat when the graph, runtime or device changes. MobileNet reuses one session per process and replaces it on a path or policy change. Use `unload` to release idle sessions.

## Accelerate GGUF generation

Build with `LI_MOBILE_GGUF=vulkan` for 64-bit Android, `LI_MOBILE_GGUF=metal` for physical iOS devices, or the Rust SDK's `metal` feature on macOS. Set `ggufAcceleration` on GGUF chat, structured output, tool and generated RAG requests. Use `auto` to try the compiled GPU backend with CPU fallback. Set `vulkan` or `metal` to require successful GPU placement. CPU is the default. Check `gguf.probe` for the actual provider, offloaded layers and any fallback reason before benchmarking.

```json
{"op":"gguf.probe","modelPath":"/models/instruct.gguf","ggufAcceleration":"auto"}
```

See [Android Vulkan](../rust/mobile/README.md#vulkan-on-android) and [Metal setup and diagnostics](../rust/mobile/README.md#metal-on-apple-devices) for device flags, layer placement and fallback reasons. When combining hybrid retrieval and a GGUF generator, `acceleration` controls the ONNX models and `ggufAcceleration` controls generation.
