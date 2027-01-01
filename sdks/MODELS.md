# Manage models across SDKs

## One-command setup

If your registry still serves an earlier version, use the [verified GitHub release downloads](RELEASE-DOWNLOADS.md).

The pinned packages below support `demo`, `list` and `setup documents`. For `--check-runtime`, `chat-auto`, the larger chat models and the `voice` profile, build the CLI from this checkout. For example, run `python3 -m pip install './rust/sdk[onnx]'` from the repository root in a virtual environment with Rust installed.

Choose Node.js 22+ or Python with uv on a [supported desktop](README.md). These commands fetch the CLI and prepare the same document profile. Use one of them.

```sh
npx --yes @local-intelligence/sdk@0.2.1 setup documents --root ./models
uvx --from 'local-intelligence-sdk[onnx]==0.2.1' local-intelligence setup documents --root ./models
```

To keep the CLI and Python bindings in your own environment, install `python3 -m pip install 'local-intelligence-sdk[onnx]==0.2.1'`. This extra installs ONNX Runtime. The Python package finds the library unless you set `ORT_DYLIB_PATH` yourself. For Node projects use `npm install @local-intelligence/sdk@0.2.1` and run `./node_modules/.bin/local-intelligence`. Node inference still needs a compatible runtime library. Setup and the model-free demo work without one.

- `local-intelligence demo` runs a strict query against two temporary pages and prints the supporting quote.
- `local-intelligence doctor` in a source build checks the native engines and catalog eligibility offline.
- `local-intelligence list` shows installed SDK catalog entries, operations and sizes.
- `local-intelligence setup documents --dry-run` lists the pinned OCR, PII and MiniLM packages (153 MB total). Use `defaults` for all seven defaults, or an operation such as `translate` for just one.
- `local-intelligence setup documents --offline --root ./models` checks the existing files without network access. Use an installed CLI offline since a package runner may need network access first.
- Add `--check-runtime` to setup or offline verification to open each verified model, one at a time, then release it. For example, run `local-intelligence setup documents --offline --check-runtime`. A missing runtime or incompatible graph fails the command and leaves the files in place. The returned status describes the files after setup, so `loaded` stays false. This checks engine startup and does not run inference. Use the Python `[onnx]` extra or set `ORT_DYLIB_PATH` to a trusted ONNX Runtime library for Node.js. This check is unavailable during `--dry-run`.

## Download from Hugging Face

Build the Python or Node CLI from this checkout for the `hf` command. It works with public model repositories that allow anonymous downloads. Run it with just the repository name to see available files, sizes and the resolved commit. Add exact file paths to download a selection. This example installs the two files needed by `embed` (23.2 MB).

```sh
local-intelligence hf Xenova/all-MiniLM-L6-v2
local-intelligence hf Xenova/all-MiniLM-L6-v2 onnx/model_quantized.onnx vocab.txt \
  --revision 751bff37182d3f1213fa05d7196b954e230abad9 --root ./models --max-bytes 24000000
local-intelligence hf Xenova/all-MiniLM-L6-v2 onnx/model_quantized.onnx vocab.txt \
  --revision 751bff37182d3f1213fa05d7196b954e230abad9 --root ./models --offline
```

- Use `--dry-run` with selected files to fetch metadata only. The default revision is `main`. Supply a branch, tag or full commit with `--revision`. To reproduce a plan, use its returned commit. The byte limit applies to the combined size before any weights transfer.
- Use `--offline` with the full commit, same root and same file selection to verify against the local receipt. File order does not matter. Each commit and selection gets its own `hf-…` directory. Repeating an online download checks Hub metadata and verifies existing files before reusing them.
- The installer puts files side by side, so `onnx/model_quantized.onnx` becomes `model_quantized.onnx`. Select files with distinct basenames. Supported path components use ASCII letters, digits, periods, hyphens and underscores, with no leading or trailing period.

The shared SDK accepts the same request through `execute` or React Native Core’s `executeLocal`. Set `mode` to `plan` for metadata (omit `files` to browse), `download` to install or `verify` to check offline.

```json
{
  "op": "model.huggingface",
  "mode": "download",
  "repoId": "Xenova/all-MiniLM-L6-v2",
  "revision": "751bff37182d3f1213fa05d7196b954e230abad9",
  "files": ["onnx/model_quantized.onnx", "vocab.txt"],
  "maxDownloadBytes": 24000000,
  "modelRoot": "./models"
}
```

Pass the returned `modelPath` to inference. It points to the file for a single GGUF download and to the package directory otherwise. For example, in Node.js use `execute({ op: 'embed', modelPath: result.modelPath, text: 'Hello' })` after checking `result.verified`. GGUF chat requires a [GGUF-enabled build](INFERENCE.md). Custom downloads leave the catalog and default models unchanged.

Choose a trusted publisher and check the model license and engine requirements. The installer checks file sizes and [Hub file identifiers](https://huggingface.co/docs/huggingface_hub/en/package_reference/file_download) (SHA-256 for LFS, Git blob IDs for ordinary files) before publishing the directory. Verification checks file integrity only. It does not establish that a model is safe or compatible with a particular engine.

## Check compatibility before installing

```json
{"op":"model.compatibility","maxDownloadBytes":200000000,"maxWorkingSetMiB":768}
```

Omit the optional byte limit to consider packages of any size. To check one entry, add `modelId`. Each entry has a `compatible` flag and an exclusion reason when unavailable. The report includes the device, detected memory in MiB when available, ONNX providers, GGUF backends, LoRA and native vision chat support. `recommendedChat` selects an eligible default for this device, or returns null. At 200 MB the 135M model fits and the 360M model exceeds the budget. This check loads no model weights. Use `--check-runtime` to verify the installed files and [measure a graph](INFERENCE.md#measure-an-onnx-graph) to confirm provider placement.

### Budget for working memory

In a source build, `maxWorkingSetMiB` is an optional inclusive integer limit for **one** model. It excludes entries with reason `working-set-budget` after the engine, runtime and download checks. At 768 MiB the estimated 496 MiB compact ONNX chat package fits. At 495 MiB it drops out and no default chat remains. GGUF models require explicit selection even when smaller. Use the returned ID when installing. A compatibility request does not set a persistent limit on downloads or inference.

Each package in `model.list`, `model.prepare` plans and compatibility reports includes `sourceUrl`, `verification`, `estimatedWorkingSetMiB` and `memoryEstimateBasis`. The catalogue pins byte counts and SHA-256 per file. `verification` describes that policy. Run `model.verify` to check the local installation and look for `verified: true`. A status lookup checks sizes only.

The estimates use package size rounded up to MiB. ONNX reserves two copies for weight packing, plus 128 MiB of runtime space. Portable chat adds 12 MiB of logits for a 64-token prefill batch and old and new key/value tensors at 1,024 tokens. GGUF chat reserves one copy plus 128 MiB of runtime space and a 256 MiB cache allowance at 1,024 tokens. Vision chat budgets 512 MiB for image work and context instead. Android TFLite uses one copy plus 64 MiB.

These planning estimates have no measured safety margin. Physical RAM reported in `memoryMiB` can exceed the app's available memory. Reserve room for the app, other sessions, longer inputs and GPU buffers. Measure peak usage on each target before setting a production budget. See the [model evidence and acceptance checks](models/EVALUATION.md).

## Prepare packages

All bindings accept the same request. Use `mode` of `plan` for metadata without a directory, `verify` to check local files, or `download` to install missing packages. The last two modes return an array of model status objects. Installation is atomic per package. A retry rechecks earlier packages and will not replace a conflicting directory.

```json
{"op":"model.prepare","profile":"documents","mode":"download","modelRoot":"./models"}
```

Use one writable, app-owned folder as `modelRoot`. Pass the same folder for installation and inference. On mobile, choose persistent app storage. Run downloads, verification, loading and inference on a worker thread. Android hosts need the `android.permission.INTERNET` permission to download models. Hosts running ONNX inference on macOS and Linux need [ONNX Runtime](README.md#what-runs-locally).

## Choose a chat model for the device

Run `local-intelligence setup chat-auto --dry-run` on the target device to see the selected package and size. Remove `--dry-run` to install it. All clients can send the same request.

```json
{"op":"model.prepare","profile":"chat-auto","mode":"download","modelRoot":"./models"}
```

The selector checks available CPU threads and reported memory to choose between 360M and 135M. The 1.7B graph requires explicit selection. Use a smaller package if the app has a tighter memory budget.

| SmolLM2 Instruct INT8 | Selection | Download |
| --- | --- | --- |
| [1.7B](https://huggingface.co/HuggingFaceTB/SmolLM2-1.7B-Instruct/tree/31b70e2e869a7173562077fd711b654946d38674) | Explicit only, tested on a 16 GiB Mac | 1.72 GB |
| [360M](https://huggingface.co/HuggingFaceTB/SmolLM2-360M-Instruct/tree/a10cc1512eabd3dde888204e902eca88bddb4951) | 64-bit, 4 threads, 6 GiB | 367 MB |
| 135M | Other devices, including unknown memory | 139 MB |

These are sizing heuristics. The SDK reads physical memory on Apple platforms and Linux/Android, capped by the root cgroup v2 limit where available. [Host measurements](../benchmarks/perf/portable-chat.md) illustrate latency and accuracy limits. Test the device under realistic memory pressure.

When you supply `modelRoot`, chat and generative answers prefer a 360M installation with the expected file sizes on eligible devices. Otherwise they use the compact installation. Inference never downloads a model. To try 1.7B, run `setup smollm2-1.7b-instruct-int8` and supply the returned `path` as `modelPath`. To prepare a fallback, run `setup chat` or `setup smollm2-360m-instruct-int8`. The `chat` model ID alias, `defaults` profile and React Native CDN cache keep the compact model for compatibility. Pass a specific verified package's `path` as `modelPath` to force a choice. Use its explicit ID to verify, unload or delete it.

## Use a managed GGUF file

These optional packages require a [GGUF-enabled source build](INFERENCE.md). Check `model.compatibility` with the exact ID before downloading. The default chat model and `chat-auto` stay on ONNX.

| Model ID | Publisher revision | Download |
| --- | --- | --- |
| `smollm2-135m-instruct-q4_k_m` | [SmolLM2 135M Instruct, converted by bartowski](https://huggingface.co/bartowski/SmolLM2-135M-Instruct-GGUF/tree/09816acd5d99df7be770d85ea30822623dab342c) | 105 MB |
| `qwen2.5-0.5b-instruct-q4_k_m` | [Qwen2.5 0.5B Instruct](https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct-GGUF/tree/9217f5db79a29953eb74d5343926648285ec7e67) | 491 MB |
| `qwen3-0.6b-q8_0` | [Qwen3 0.6B](https://huggingface.co/Qwen/Qwen3-0.6B-GGUF/tree/23749fefcc72300e3a2ad315e1317431b06b590a) | 639 MB |

```json
{"op":"model.download","modelRoot":"./models","modelId":"qwen3-0.6b-q8_0"}
```

After verification, pass the returned `modelPath` to `chat`. The `path` field identifies the enclosing directory. Qwen3 can include reasoning tags in the raw text. Use the same ID and root with `model.load`, `model.status`, `model.unload` or `model.delete`. Loading explicitly uses CPU. To try GPU placement, pass `ggufAcceleration: "auto"` during inference and check `gguf.probe`.

For [image questions](VISUAL.md#ask-about-an-image-with-the-native-sdk), request `smolvlm-256m-instruct-q8_0` explicitly. Its 279 MB package requires the `vlm` feature and estimates 906 MiB for one request. Download and verify the pair as one unit. Pass both returned paths to `vision.chat` as `modelPath` and `projectorPath`. Loading verifies both files and caches the text decoder. The projector opens for each image, so check an image answer before relying on the package.

## Try a translation

The first download fetches the English-to-Spanish model (about 116 MB). Repeating the request verifies an existing installation locally. Run the following in a Python environment with the updated extension.

```python
import json
from local_intelligence_sdk import execute, models

root = "./models"
print([(m["operation"], m["sizeBytes"]) for m in models("list") if m["isDefault"]])
models("download", "translate", root)
models("load", "translate", root)
try:
    result = execute(json.dumps({
        "op": "translate", "modelRoot": root, "source": "en", "target": "es",
        "text": "Where is the train station?"
    }))
    print(json.loads(result))
finally:
    models("unload", "translate", root)
```

Open that same folder from a second SDK to reuse the installation. In Node.js, run the following from the same directory.

```ts
import { execute, models } from '@local-intelligence/sdk';

const modelRoot = './models';
const model = models('verify', 'translate', modelRoot);
console.log(model.id, model.verified);
console.log(execute({ op: 'translate', modelRoot, source: 'en', target: 'es', text: 'Thank you' }));
```

## Language bindings

Each helper uses the same operation names and accepts a model ID or its default operation such as `chat`, `translate` or `embed`. List the catalog to find the alternative Kokoro UINT8 package. Pass its returned `path` as `modelPath` to select it explicitly.

| Client | Discover packages | Check a package in `root` |
| --- | --- | --- |
| Python | `models("list")` | `models("status", "chat", root)` |
| Node.js | `models('list')` | `models('status', 'chat', root)` |
| React Native core | `await models('list')` | `await models('status', 'chat', root)` |
| Swift | `try Client.models()` | `try Client.models(.status, modelId: "chat", modelRoot: root)` |
| Kotlin and Java | `LocalIntelligence.models("list")` | `LocalIntelligence.models("status", "chat", root)` |
| C# | `Client.Models()` | `Client.Models("status", "chat", root)` |
| C++ | `local_intelligence::models()` | `local_intelligence::models("status", "chat", root)` |
| Rust | `models::manage("list", "", root)` | `models::manage("status", "chat", root)` with `root: &Path` |

The C++ helper returns JSON text. Kotlin and Java return a `JSONArray` or `JSONObject`. All clients also accept the common JSON request through their existing execution API.

```json
{"op":"model.download","modelId":"ocr","modelRoot":"./models"}
```

## Lifecycle and errors

| Action | Behaviour |
| --- | --- |
| `list` | Read the built-in catalog with IDs, sizes, sources, formats, supported platform and default flags. No directory required. |
| `status` | Inspect paths and file sizes. The states are `missing`, `incomplete`, `corrupt` and `ready`. Use `verify` to detect same-size changes. |
| `download` | Fetch only pinned HTTPS assets into a temporary directory, check size and SHA-256, then rename the completed package into place. A conflicting installation raises an error. |
| `verify` | Check every pinned file offline. A successful response includes `verified: true`. |
| `load` | Verify files and prepare the engine. Chat, embeddings, translation, MobileNet classification and BERT cache sessions. PII and sentiment share one slot. Audio, OCR and object detection validate their graphs and release them immediately, so `loaded` stays false. |
| `unload` | Release the selected cached session and retain files on disk. `{"op":"unload"}` releases all idle SDK sessions. |
| `delete` | Release the selected session and remove its catalog files. Unexpected files or symlinks stop deletion. Confirm removal with the user first. |

The `verified` field describes what this call checked. It is not a permanent guarantee about subsequent filesystem changes. Inference never triggers a network request through this API. Only pass trusted application requests, IDs and paths. Keep user documents and generated text in data fields.

The SDK uses each language's usual error channel. Look for `MODEL_UNKNOWN` or `MODEL_INVALID` for invalid input, `MODEL_INTEGRITY` for missing or changed files, `MODEL_PATH` for unsafe entries, `MODEL_BUSY` for overlapping work, `MODEL_DOWNLOAD` for transfer failures `MODEL_IO` for filesystem failures, `MODEL_ENGINE` for engine failures and `MODEL_UNSUPPORTED` for unavailable engines. After an integrity failure, inspect the directory, then explicitly remove and reinstall the affected package if appropriate.

## PII and sentiment in React Native

Both feature packages expose `prepareModel()` in React Native 0.4.0. It configures the feature, reuses local files or installs missing ones, and waits for inference readiness. Without a folder, the features use Core’s React Native cache. To share files with the other SDKs, pass the same app-owned `modelRoot` when you first configure each feature.

```ts
import * as pii from '@local-intelligence/pii';
import * as sentiment from '@local-intelligence/sentiment';

async function run(modelRoot: string) {
  try {
    await pii.prepareModel({ modelRoot });
    const masked = await pii.redact('Contact Jane at jane@example.com');
    await pii.unloadModel();
    await sentiment.prepareModel({ modelRoot });
    const review = await sentiment.analyze('I loved this film!');
    return { text: masked.redactedText, label: review.label };
  } finally {
    await Promise.all([pii.unloadModel(), sentiment.unloadModel()]);
    pii.cleanup();
    sentiment.cleanup();
  }
}
```

- Pass `autoDownload: false` to **each** `prepareModel` call that must work offline. Missing files raise `MODEL_NOT_FOUND`. Regex-only PII configurations need no weights.
- The SDK checks all pinned files before opening a package from `modelRoot`. Pass the same folder string to `models('unload', 'pii', modelRoot)` or `models('delete', 'pii', modelRoot)` to release a matching feature session. Use `getModelStatus()` on the feature for its native session. Core’s `models('status', ...)` reports the standalone engine session.
- The features retain their first configuration. Use `cleanup()` to reset it before switching folders or settings. Use `unloadModel()` to free memory. Sentiment also clears its cached results on unload.
- The original `initialize()` behavior remains available. PII starts a download by default when configured to use ML. Sentiment waits for an explicit download unless `autoDownload: true` is set.

## Compatibility

- PII and sentiment use `<root>/<id>/latest`. The seven portable defaults use `<root>/<id>`. Existing inference paths and custom `modelPath` values continue to work.
- For [image search](VISUAL.md#search-images-by-text-or-another-image), run `local-intelligence setup vision.embed --root ./models` from a source build. This installs both CLIP encoders and the tokenizer in `<root>/clip-vit-base-patch32-int8`.
- Portable `embed` uses `<root>/minilm-onnx` from the pinned Hugging Face revision used by the parity suite. `minilm-l6-v2` is Android TFLite for React Native semantic search. It cannot be loaded by the ONNX engine.
- React Native feature packages use the native cache to retain progress, cancellation, custom mirrors and bundled models. Use `initialize()`, `getModelStatus(id)`, `downloadModel(id)`, `verifyCachedModel(id)` and `deleteModel(id)` for that cache. The Playground lists the applicable CDN packages. The shared `models` helper operates on a caller-supplied root. PII and sentiment can use that root directly. Custom mirrors may differ from the official catalog.
- For a model update, review the [CDN inventory](models/cdn.sha256), manifests and notices. Regenerate the packaged inventory with `python3 sdks/models/catalog.py` and run `python3 -B sdks/models/test_cdn.py`. Never bundle the weights in the SDK.
