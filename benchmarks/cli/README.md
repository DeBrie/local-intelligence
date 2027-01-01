# @local-intelligence/benchmark

Run a small offline retrieval benchmark immediately. Add local weights for chat and transcription, or import a sustained phone run. Each invocation prints one JSON document. Errors go to stderr and return a nonzero exit status.

From a checkout, use Node 22.13+ on macOS or glibc Linux (arm64 or x64). Run the examples from the repository root.

```sh
npm ci --prefix benchmarks/cli --ignore-scripts
node benchmarks/cli/cli.mjs
npm test --prefix benchmarks/cli
```

The public command after an authorised npm release is `npx @local-intelligence/benchmark`. To try that exact command before release, install the tarball locally in an empty project.

```sh
consumer=$(mktemp -d)
npm pack ./benchmarks/cli --pack-destination "$consumer"
(cd "$consumer" && npm install --ignore-scripts ./local-intelligence-benchmark-0.1.0.tgz && npx --offline @local-intelligence/benchmark)
```

The default run uses the pinned Node SDK 0.1.0 to create a temporary SQLite index, query eight short passages and score the first document ID for each question. It removes the index afterwards. This is a smoke test. Use the [public dataset evaluations](https://github.com/DeBrie/local-intelligence/tree/main/benchmarks/accuracy) for generalisation claims.

## GGUF chat on the host

Build the two CPU paths into the same executable with Rust 1.92+, Clang, CMake and a C++ compiler. Supply a trusted local instruction GGUF with an embedded template. No model is included. To reproduce the [Mac smoke runs](https://github.com/DeBrie/local-intelligence/tree/main/benchmarks/cli/evidence), verify [SmolLM2 135M Q4_K_M](https://huggingface.co/bartowski/SmolLM2-135M-Instruct-GGUF/tree/09816acd5d99df7be770d85ea30822623dab342c) first.

```sh
export GGUF=/absolute/path/to/SmolLM2-135M-Instruct-Q4_K_M.gguf
echo "2e8040ceae7815abe0dcb3540b9995eaa1fa0d2ca9e797d0a635ae4433c68c2d  $GGUF" | shasum -a 256 -c -
cargo build --locked --release --manifest-path rust/Cargo.toml \
  -p local-intelligence --features chat --example benchmark_chat
runner=rust/target/release/examples/benchmark_chat
for engine in local llama.cpp
do
  node benchmarks/cli/cli.mjs chat --engine "$engine" --runner "$runner" \
    --model "$GGUF" --quant Q4_K_M --device lab-host-1 \
    --conditions 'plugged in, normal power, cool, otherwise idle' --runs 5 > "$engine.json"
done
node benchmarks/cli/cli.mjs compare local.json llama.cpp.json
```

Use a stable non-identifying label for each physical machine. Set the quantisation label and conditions to the actual values. The CLI hashes the model and runner, records CPU, memory, OS and architecture and checks the labels. It cannot verify the labels or detect unrelated system load. Only run trusted executables. Use the same binary for both engines and save the commit, compiler and build flags with the JSON.

- `local` calls the Rust runtime's `Chat`. `llama.cpp` uses the lockfile's llama-cpp-2 bindings directly. Both use the embedded template, one user turn, greedy decoding, four CPU threads and a fresh context per request. The input matches the Android GGUF test. Each process loads once, runs one excluded warmup, then runs the requested number of serial completions (1–1,000).
- Load time includes backend initialisation and opening mapped weights on the Rust paths. Hashing before launch warms the filesystem cache. First inference may still fault in pages. Peak RSS covers the whole runner process, including warmup, and excludes the CLI parent.
- In current Rust runs (`timing: sampled`), first-token latency ends at the first non-EOG sample. Decode tokens/s uses (sampled tokens − 1) divided by the time between the first and last samples. Earlier reports without that marker timed the first UTF-8 delta through return, which only approximates decode speed. The CLI keeps those reports separate. Single-token responses have no decode rate. The summary gives medians and the number of usable rates.
- `compare` recomputes from raw samples. It rejects different inputs, environments, builds, output digests or token counts. Repeat both orders with cooling between runs. Keep every attempt, disclose failures and report spread across runs before drawing conclusions.

### RunAnywhere on Apple silicon

Install the optional [RunAnywhere packages](https://github.com/RunanywhereAI/runanywhere-sdks) separately after reviewing their terms. Use the same GGUF, host and conditions as above. The adapter depends on the Node bridge shipped in this exact version.

```sh
npm install --prefix ./tmp/ra --ignore-scripts --legacy-peer-deps \
  @runanywhere/electron@0.20.31 @runanywhere/electron-llamacpp@0.20.31
node benchmarks/cli/cli.mjs chat --engine runanywhere --sdk-dir ./tmp/ra \
  --model "$GGUF" --quant Q4_K_M --device lab-host-1 \
  --conditions 'plugged in, normal power, cool, otherwise idle' --runs 5 \
  > runanywhere.json 2> runanywhere.log
```

The adapter registers a local file in a temporary SDK store and requests llama.cpp CPU, four threads, temperature zero, top-k one and repetition penalty one. It times the SDK load after initialisation and import. RSS includes Node. The workload describes requested settings. Unverified effective settings are null in `raw`. On the tested build, the API token count disagreed with the backend log and the output differed. The CLI retains the reported count, withholds decode rate and excludes these runs from matched comparisons. Check the log for actual placement and context. Logs can include local paths.

## Transcription and app size

Prepare [audio fixtures](https://github.com/DeBrie/local-intelligence/tree/main/sdks/models/audio) and an ONNX Runtime library with API 20. Use a UTF-8 reference transcript for the exact clip.

```sh
python3 sdks/models/audio/fetch.py
export ORT_DYLIB_PATH=/absolute/path/to/libonnxruntime.dylib
node benchmarks/cli/cli.mjs transcribe --model dist/parity/audio/asr \
  --audio dist/parity/audio/jfk.wav --reference ./reference.txt
node benchmarks/cli/cli.mjs size ./app-release.apk
```

English Wav2Vec2 word error rate is the minimum edits divided by reference words. Both texts use NFKC, lowercase, apostrophe removal and Unicode word splitting. For a corpus, sum errors and reference words before dividing. Save the runtime version alongside the recorded graph, vocabulary, audio and reference hashes. Reports omit transcripts.

Size is the exact file length in bytes. Compare the same release app with and without each SDK, matching architecture, signing, compression, stripping and bundled assets. Report downloaded model sizes and installed footprint separately.

## Sustained phone runs

Follow the [Android instrumentation](https://github.com/DeBrie/local-intelligence/tree/main/sdks/tests#sustained-android-inference) or [Apple XCTest](https://github.com/DeBrie/local-intelligence/tree/main/benchmarks/energy/apple#physical-measurement) setup first. Use wireless debugging, unplug, fix screen brightness and power mode and cool between runs.

```sh
python3 sdks/tests/android-hardware.py --serial "$ANDROID_SERIAL" --require-physical --workload gguf \
  --gguf "$GGUF" --policy cpu --baseline-seconds 60 --seconds 180 --output android.json
GGUF="$GGUF" GGUF_POLICY=cpu DEVELOPMENT_TEAM="$TEAM_ID" BASELINE_SECONDS=60 LOAD_SECONDS=180 \
  benchmarks/energy/apple/ios.sh --device "$DEVICE_UDID" > iphone.json
node benchmarks/cli/cli.mjs device android.json
node benchmarks/cli/cli.mjs device iphone.json
```

These are independent diagnostics. Both examples use the same GGUF, prompt and 64-token cap. Rebuild the test bundles from this revision with GGUF enabled. Check the SHA-256, actual placement and OS before interpreting results. Run a separate test with `--policy vulkan` or `GGUF_POLICY=metal` on compatible devices.

The first placement probe includes model load. One warmup is excluded. The native `gguf.benchmark` operation times the first sampled token after the session is acquired, and records the interval through the last non-EOG sample. The mobile bridge separately times the first non-whitespace text from request start. Peak RSS covers the process lifetime including warmup, when the OS exposes it.

The importer keeps the original report, rejects simulated and incomplete runs, and shows OS thermal states alongside the change in calls/s between the first and last fifths (Android requests or iOS sampling intervals, at least ten). A slowdown alone cannot establish thermal throttling. Inspect the trace and idle baseline.

Android uses the existing runner's checked whole-device energy or charge counters in mWh. iOS reports coarse battery percentage-point loss. Zero points can hide real discharge. Missing or unreliable readings and phases shorter than 30 seconds give null for battery use. Do not equate battery percentage with energy or attribute whole-system discharge to one library.
