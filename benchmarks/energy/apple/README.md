# Apple inference, battery and thermal checks

Use these probes to compare a quiet baseline with sustained MiniLM inference. Both run locally using the same fixed input, CPU execution, two intra-op threads and one request at a time. Each embedding must contain 384 finite numbers. For GGUF chat, use the [iOS](#ios-gguf-chat) or [macOS](#macos-gguf-chat) probe. Run the commands from the repository root with Xcode selected.

See [physical M4 results and measurement limits](results.md).

## Prepare MiniLM

```sh
python3 sdks/models/language/fetch.py
```

This downloads the [language fixtures](../../../sdks/models/language/README.md) once. Both probes use only the verified MiniLM directory, `dist/parity/language/minilm`. Set `MINILM` to an absolute directory containing `model_quantized.onnx` and `vocab.txt` to use an existing copy.

## iOS

Build the [Swift SDK](../../../sdks/tests/README.md#ios-preparation-and-full-comparison) with `sdks/ios/build.sh`, or point `IOS_DIST` to an existing absolute path for `sdks/ios/dist`. The runner creates a temporary Swift package, copies the weights into a test-only resource bundle and runs the EnergyTests in Release mode. It deletes the temporary build and model copy afterward. XCTest logs go to stderr and a single JSON report goes to stdout. Regular package tests skip the sustained benchmark when no fixture configuration is present.

### Physical measurement

Use a paired development iPhone or iPad with a working Xcode signing identity. Select its identifier in Xcode. The following explicit device command signs and runs the XCTest bundle on the selected device. For a battery discharge measurement, use wireless debugging and disconnect charging power.

```sh
DEVELOPMENT_TEAM="$TEAM_ID" benchmarks/energy/apple/ios.sh --device "$DEVICE_UDID" > iphone.json
```

Confirm `environment` is `iOS-device`. Samples include the system thermal state, low power mode, battery percentage when available and battery state (`unplugged`, `charging`, `full` or `unknown`). Monitoring is restored to its previous setting on exit. iOS reports coarse battery levels. A short run can show no percentage change even while consuming energy. No iOS wattage, joules or temperature in degrees are inferred.

### iOS GGUF chat

Build the SDK from this checkout for the native `gguf.benchmark` operation. Set `GGUF` to an absolute path to the same trusted instruction model used on Android. This replaces the MiniLM fixture for this invocation. The runner compares the test bundle's model SHA-256 on the phone with the staged file on the build host. Check that digest against the expected weights before comparing runs.

```sh
LI_MOBILE_GGUF=metal sdks/ios/build.sh
GGUF=/absolute/path/to/instruct.gguf GGUF_POLICY=cpu DEVELOPMENT_TEAM="$TEAM_ID" \
  BASELINE_SECONDS=60 LOAD_SECONDS=180 benchmarks/energy/apple/ios.sh --device "$DEVICE_UDID" > iphone-gguf.json
node benchmarks/cli/cli.mjs device iphone-gguf.json
```

Use `GGUF_POLICY=cpu` (default), `metal` for strict Metal offload on a device, or `auto` to permit CPU fallback. Inspect `placement.provider` and `offloadedLayers`. `loadMs` measures the placement probe after unloading the previous session. Hashing may warm the filesystem cache. The runner times one warmup after the probe and excludes it from sustained throughput. `peakResidentBytes`, when available, is the test process's lifetime high-water RSS including startup, file verification and warmup.

The fixed prompt and 64-token cap match Android. The SDK times the first sampled token (`firstTokenMs`) and interval from the first to last sampled token (`decodeMs`). `generatedTokens` excludes the end token. A one-token completion has zero decode interval. Swift times the first non-whitespace streamed text (`firstVisibleDeltaMs`) and the full streaming call (`latencyMs`) separately. The test checks the stream against the reply and records the output length without saving its text. A long request can delay thermal readings until that call finishes.

### Simulator smoke check

```sh
xcrun simctl list devices booted
benchmarks/energy/apple/ios.sh --simulator "$SIMULATOR_UDID" > simulator.json
```

This checks local model execution and the report format with a one-second baseline and three seconds of load. The test target and script both check the selected environment. Simulator reports contain `environment: "iOS-simulator"`, mark thermal readings unavailable and omit battery and power fields. Exclude them from phone performance and battery comparisons. XCTests also check early stopping, energy calculations, provider placement and streaming metrics. Set `GGUF` and use the CPU policy with a GGUF-enabled simulator build for a chat smoke check.

## macOS host

Build the Rust SDK's JSONL example once. Provide a local ONNX Runtime library with API 20. The default executable is a debug build. Set `PARITY` to the absolute path of a prebuilt executable to test a different configuration.

```sh
cargo build --locked --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features language --example parity
export ORT_DYLIB_PATH=/absolute/path/to/libonnxruntime.dylib
benchmarks/energy/apple/mac.sh > mac.json
```

The Swift probe reads selected AppleSmartBattery properties with IOKit and thermal state with ProcessInfo. It requires no privileged commands. On supported, unplugged Macs, each sample includes battery voltage in millivolts, signed current in milliamps, battery percentage, charging and external power state and an unscaled raw capacity reading. The report omits unavailable fields. Verify `environment` is `macOS-host`.

- `baselineSystemWatts` and `loadSystemWatts` estimate average **whole-system battery discharge** during each phase. Power is the product of voltage and negative discharge current divided by 1,000,000. The probe integrates samples using the trapezoidal rule and elapsed monotonic time. `loadSystemWh` is the resulting watt-hours over the load phase.
- A phase needs at least 30 seconds, uninterrupted discharge and at least one observed change in voltage, current or raw charge. A constant gauge reading or a safety stop suppresses the phase estimate. Charging, external power, missing sensors and invalid values suppress the corresponding energy estimate. Battery telemetry may be averaged, delayed or repeated across samples. Displays, background work and other applications affect both phases. Avoid attributing a power difference solely to the SDK.
- The probe starts the parity process once. The baseline includes the waiting process. Latencies include local JSONL pipe overhead. The Swift iOS test calls the SDK in process. Keep results from these different paths separate.

## macOS GGUF chat

Use one [Metal-enabled parity executable](../../../rust/mobile/README.md#metal-on-apple-devices) and the same instruction-tuned GGUF file for both policies. This workload does not use the ONNX fixtures.

```sh
cargo build --locked --release --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features metal --example parity
export PARITY="$PWD/rust/target/release/examples/parity"
export GGUF=/absolute/path/to/instruct.gguf
benchmarks/energy/apple/mac.sh cpu "$GGUF" > cpu.json
# Let the device return to its starting thermal state before the next run.
benchmarks/energy/apple/mac.sh metal "$GGUF" > metal.json
```

The runner passes `--single-pass` to skip the driver's additional cancellation check. After the baseline it times `gguf.probe` separately in `probeMs`. The requested `policy` must match `placement.provider`, with zero offloaded layers for CPU and at least one for Metal. Fallback or a blank reply fails the run. The same model session serves one `warmup` and all timed `requests`. Each records `latencyMs` and UTF-8 `outputBytes` without storing the reply.

The Android and Mac chat tests both request up to 64 generated tokens for “List all the integers from 1 through 100 in order, one per line.” The cap does not guarantee 64 generated tokens. Check reply lengths before comparing latency or throughput. These runs measure complete responses, without Mac time-to-first-token or token counts.

## Comparing runs

For physical devices and Macs, the defaults are 30 seconds of baseline and 60 seconds of load. Set `BASELINE_SECONDS` (1–120) and `LOAD_SECONDS` (1–600) to change them. Use consistent device, build, model, screen brightness and power settings. Wait for other builds to finish and repeat after cooling. Save the raw JSON and record runtime versions and any competing activity.

The report separates the first inference (`coldMs` including initialization for MiniLM, or `warmup` after the GGUF probe) from subsequent calls. It reports nearest-rank `p50Ms` and `p95Ms`, total successful load calls (`completed`) and wall-clock `callsPerSecond`. Per-call timing excludes Swift output validation. Throughput includes validation and sampling. Each phase has its own elapsed seconds and approximately one reading per second plus the final reading.

Only compare reports with `status: "complete"` and the expected device type. A serious or critical thermal state or a battery reading at or below 10% stops the run on the next sample. In-flight synchronous inference finishes first. Partial reports retain the stop reason and any available samples. On iOS the XCTest also fails when stopped early.
