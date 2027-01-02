# Apple M4 smoke runs

These files verify the [benchmark procedure](../README.md#gguf-chat-on-the-host) on one shared 16 GiB Mac. Background load was uncontrolled and request times varied substantially. There was one pass per engine in the order below with no counterbalancing. These observations cannot support a speed ranking or a phone recommendation.

| Raw report | First visible text, median ms | Timed request range, ms | Peak process RSS, MiB |
| --- | ---: | ---: | ---: |
| [Local Intelligence Rust](local.json) | 213.1 | 488–2,782 | 183.0 |
| [Direct llama.cpp via Rust](llama.cpp.json) | 114.8 | 259–2,090 | 189.3 |

Both paths used the same release executable, Rust 1.92.0, llama-cpp-2 0.1.161, four CPU threads and SmolLM2 135M Instruct Q4_K_M. The CLI hashed the weights before each launch. Every warmup and timed call produced the same digest and 64 tokens. Matching output establishes parity for this prompt only. The JSON includes load times, per-request timings and decode rates.

```sh
node benchmarks/cli/cli.mjs compare benchmarks/cli/evidence/local.json benchmarks/cli/evidence/llama.cpp.json
```

The [RunAnywhere 0.20.31 diagnostic](runanywhere.json) used the same weights, prompt, host, CPU request and token cap. Its native log reported four threads, a 2,048-token context and 64 generated tokens on each call. Its public stream reported 62 output tokens each time. The returned text digest differed. Context allocation, cache policy, load boundaries and Node process overhead also differ or remain unverified. Keep these observations separate. The CLI deliberately returns an error when this report is supplied to `compare`.

No physical phone, battery or thermal results are included.

## Native token timestamps

A second run on the same shared Mac used the updated runner. The [Local Intelligence](local-sampled.json) and [direct llama.cpp](llama.cpp-sampled.json) reports record the first and last non-EOG sample before UTF-8 conversion. Both paths produced the same 64 tokens by count and matching text digests across one warmup and five timed requests. Keep this pass separate from the earlier visible-text timings. The order and uncontrolled background load still preclude ranking the engines.

```sh
node benchmarks/cli/cli.mjs compare benchmarks/cli/evidence/local-sampled.json benchmarks/cli/evidence/llama.cpp-sampled.json
```
