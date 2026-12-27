# Physical Apple M4 measurements

The [aggregate report](m4.json) includes the observed battery readings when values changed, together with the original sampling counts. The machine was a battery-powered M4 Mac running macOS 26.6.1. The iPhone simulator was used separately to test the harness. No physical phone measurements are included.

## GGUF inference

| Provider | Layers offloaded | Completed | Requests/s | Median | p95 | First fifth median | Last fifth median |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| CPU | 0 | 113 | 1.88 | 528 ms | 579 ms | 513 ms | 529 ms |
| Metal | 25 | 144 | 2.40 | 401 ms | 492 ms | 410 ms | 400 ms |

Metal reduced median request latency by 24% in this run. Both providers returned 64 bytes on every request. System thermal state stayed nominal. A single minute per provider does not establish sustained performance over a long session.

The [Mac runner](README.md#macos-gguf-chat) used one 30-second baseline, a separate probe and warmup and a 60-second serial loop per provider. The model was Qwen2.5 0.5B Instruct Q4_K_M with a 64-token cap. To reproduce this particular build, omit `--release` in the build command and set `PARITY="$PWD/rust/target/debug/examples/parity"`. The same Metal-enabled driver ran CPU first and Metal second. Both probes initialized the Metal backend, and the first probe included cold shader compilation. Probe time is excluded from warm latency.

### Battery and thermal limits

The Mac was unplugged. Displayed charge moved from 59% to 58% during CPU testing and from 58% to 57% during Metal testing. These one-point changes are too coarse for an efficiency comparison. The gauge reported only two distinct current readings in each load phase and a single value throughout the first baseline. The last Rust tests also overlapped the start of that baseline. The report omits wattage estimates for this pair. No per-request energy or battery-life advantage can be inferred.

## MiniLM inference

The same Mac completed **39,311 embeddings in 90 seconds** on CPU with two intra-op threads, or 437 requests per second. The first call took 125 ms. Warm request latency was 2.15 ms at the median and 2.37 ms at p95. This run used the debug Rust SDK driver with the full feature set, ONNX Runtime 1.20.1 and the quantized MiniLM graph. Each response contained 384 finite values. Thermal state stayed nominal.

| Phase | Duration | Whole-system power estimate | Displayed charge |
| --- | ---: | ---: | --- |
| Idle baseline | 65 s | 11.7 W | 57% |
| Embedding loop | 90 s | 22.4 W | 57% to 55% |

The Mac drew an estimated 0.56 Wh from the battery during the embedding loop. The gauge reported only two distinct current values during the baseline and four during load. These are approximate whole-system readings from one run. Background activity, display power and delayed battery readings contribute to both measurements. Repeat on the target hardware before estimating app energy or battery life.

To reproduce, use the [macOS host setup](README.md#macos-host) with `--features full` and run `BASELINE_SECONDS=65 LOAD_SECONDS=90 benchmarks/energy/apple/mac.sh`.

The [physical Android](../../../sdks/tests/README.md#sustained-android-inference) and [iPhone](README.md#physical-measurement) runners need separate runs on each intended target. Monitor thermal status, repeat from comparable initial conditions and use longer intervals or an external power meter when battery telemetry changes infrequently.
