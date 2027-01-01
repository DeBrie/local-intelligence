# Native model checks

Start with the [standalone benchmark CLI](cli/README.md) for reproducible runtime comparisons and [model evaluation criteria](cli/MODELS.md). The native app below checks the React Native APIs.

The runner exercises the public package APIs against real models in a dedicated benchmark app. Android and iOS use the same React Native entry point in `native.js`. These are small, hand-written regression samples. Scores apply only to these inputs.

| Suite           | Inputs                                                             | Required score              |
| --------------- | ------------------------------------------------------------------ | --------------------------- |
| PII             | 11 examples with structured identifiers, names, and negative cases | F1 ≥ 0.80                   |
| Sentiment       | 30 positive or negative reviews                                    | Accuracy ≥ 0.88             |
| Semantic search | 20 sentence pairs with similarity ratings                          | Spearman ≥ 0.70             |
| Retrieval       | In-memory vector search and persistent RAG                         | All storage assertions pass |

The runner also checks custom redaction and UTF-16 offsets, batch redaction, rejection of overlong PII inputs, model status, SQLite vector insertion and replacement, nearest-neighbor search, and model unloading. The semantic and full suites include retrieval checks. Running retrieval alone requires no model downloads.

The PII and sentiment suites verify the downloaded files, unload each model and reopen it offline. Use `--bert-root /path/on/device` with `rust` or `all` to also run both features from a [shared SDK folder](../sdks/MODELS.md#pii-and-sentiment-in-react-native) and test targeted release. Stage both complete packages first. Use `--skip-install` with an existing benchmark build and `--report` to write the results to a different file.

For inference speed, memory and app size, use the [native versus Rust comparison](perf/README.md).

Evaluate [retrieval and PII](accuracy/README.md) or [tool selection](accuracy/tools/README.md) on public datasets. Measure sustained performance, thermal state and battery use on [Android](../sdks/tests/README.md#sustained-android-inference) and [Apple devices](energy/apple/README.md).

## Android emulator

Install Node 22.13 or newer, Python 3, curl, JDK 17 and the Android SDK. Follow the [Rust and NDK setup](../rust/mobile/README.md) for a source checkout. Gradle builds the shared Rust library for Android. Set `ANDROID_HOME` and start one emulator. Set `ANDROID_SERIAL` if multiple targets are connected.

```sh
npm ci
npm run benchmark
# Or pick a single suite
npm run benchmark:pii
npm run benchmark:sentiment
npm run benchmark:semantic
python3 benchmarks/run.py retrieval
```

Allow several minutes and space for the Android build and model downloads. The runner serves only the selected artifacts over loopback on port 19872 via adb reverse. All models, including the external ONNX weights, come from `cdn.localintelligence.dev`. No artifacts are uploaded by the local runner.

## iOS simulator

Follow the [iOS setup](../rust/mobile/README.md#ios), boot a simulator, then run these commands from the repository root. Set `SIMULATOR_UDID` if multiple simulators are booted.

```sh
(cd apps/playground/ios && xcodebuild -workspace Playground.xcworkspace \
  -scheme Playground -configuration Debug -sdk iphonesimulator \
  -destination 'generic/platform=iOS Simulator' -derivedDataPath ../../../dist/ios \
  ARCHS="$(uname -m)" ONLY_ACTIVE_ARCH=YES ENABLE_DEBUG_DYLIB=NO build)
python3 benchmarks/run.py rust --ios-app dist/ios/Build/Products/Debug-iphonesimulator/Playground.app
```

The runner copies the simulator build, bundles `native.js` and signs the copy under `org.localintelligence.benchmark`. The normal Playground app and its model cache are left intact. The `rust` suite checks PII, sentiment and retrieval. The `semantic` and `all` suites also require the English sentence embedding model from Apple, which can be unavailable on simulators.

## Results and cached runs

Both platforms accept `--cached` to reuse the existing files under `dist/benchmarks` without fetching model assets. Run the `retrieval` suite alone for a model-free test. Results go to `benchmarks/results/`. A failed runtime check or missed minimum score exits nonzero. The Android benchmark workflow runs on relevant changes and weekly, and saves the JSON results.
