# Documentation and browser playground

Build from the repository root with Node.js 22+, Python 3.9+, npm, Bash, curl, tar and shasum. The first build downloads the browser runtimes and model fixtures. Allow several GB of temporary space. Only publish `dist/site` (about 635 MiB). The host must serve `.mjs` as JavaScript and `.wasm` as WebAssembly. Use HTTPS or loopback for microphone access.

```sh
npm install --prefix sdks/web --no-package-lock --ignore-scripts
bash sdks/web/prepare-extras.sh --download
python3 -B docs/site/build.py --test-fixtures
python3 -m http.server 8036 --directory dist/site --bind 127.0.0.1
```

Open [the preview](http://127.0.0.1:8036/). Rerun the build command after edits. Omit `--test-fixtures` to skip fetching the test image and recording. The [Pages workflow](../../.github/workflows/docs-site.yml) stages the [web SDK](../../sdks/web/README.md), same-origin runtime files and verified model assets. It runs the browser tests before publishing changes to main. Check the [Pages limits](https://docs.github.com/en/pages/getting-started-with-github-pages/github-pages-limits) when adding models or planning traffic. Model downloads count towards bandwidth.

## How the playground works

The page starts without model weights. Each model demo loads its own worker after an explicit download. Model size and progress cover the selected weights, tokenizers, voice and supporting model files in decimal MB. Runtime scripts and WASM are extra. The browser may cache static assets. Once ready, the current demo runs offline. Switching demos, cancelling or unloading terminates the worker and discards chat history. Reloading the site requires the host. Text, audio and files stay in the tab. Use sample data.

| Demo | Model files | What the measurement covers |
| --- | ---: | --- |
| Chat | 139 MB | SmolLM2 output tokens per second including prompt processing. Keeps two previous exchanges as context. |
| Private documents | 23 MB | MiniLM embeddings per second including the question. Review a UTF-8 text or Markdown file up to 64 KiB, then search the edited text for up to two verbatim passages. Similarity alone cannot verify an answer. |
| PII protection | None | Local pattern scan time. It may miss identifiers or flag harmless text. Review manually. |
| Voice | 330 MB | Seconds for Wav2Vec2 transcription, SmolLM2 response and Kokoro synthesis. Speak English for up to ten seconds. Includes the 2.8 MB pronunciation dictionary. |
| Vision | 263 MB | Seconds for SmolVLM to process one image and answer. |
| Benchmark | 23 MB | One untimed warm-up, then 20 MiniLM embeddings. Reports throughput, median and nearest-rank p95 latency. |

The default is single-threaded WASM. Benchmark can try WebGPU with automatic fallback. The provider is the SDK session setting. Individual kernels may run elsewhere. The loader samples the allocated ONNX WASM heap after setup and each inference. It excludes GPU allocations and other browser memory. PII shows an approximate page JS heap where supported. Small models can give incorrect answers.

The English voice demo uses the pinned [HeadTTS English G2P module](https://github.com/met4citizen/HeadTTS/tree/30e7a4ff5b4d9773fa018c0e9b2e6916c3162741) (MIT) and its CMUdict 0.7b data (BSD, notice retained in the dictionary). Only source modules and the English dictionary are staged; no eSpeak binary is shipped. The dictionary loads before the voice demo is ready. Pronunciation of unfamiliar words and abbreviations is approximate; very long words or numbers are rejected rather than silently mispronounced.

## Lexical search

The original editable guide works offline after the page loads. Each of its three short pages fits one SDK chunk. [The browser scorer](public/search.mjs) follows [the Rust lexical scorer](../../rust/retrieval/src/rag.rs), normalizes term counts, ranks by cosine similarity, and returns the first matching page in a tie. Missing shared terms return no match. The native guides cover strict grounding, SQLite and PDF extraction.

## Verification

Run the static checks and search tests with Node.js 22+.

```sh
node --test docs/site/*.test.mjs
```

Set `PARITY` to run the native comparison too. This test indexes the sample and edited pages through the SDK in a temporary SQLite database, then checks the page, quote and score for each query. It also runs the reviewed-page and strict query examples in the guides. No model files are needed.

```sh
cargo build --locked --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features full --example parity
PARITY=rust/target/debug/examples/parity node --test docs/site/*.test.mjs
```

For browser checks, try all four suggestions, including Wi-Fi (no match). Browse away and follow the citation back. Edit a page, search for your new terms, restore the sample, and switch between each quickstart. Check keyboard navigation, narrow layouts and offline searches after loading.

With Chrome installed and the preview running, check both demos offline.

```sh
node docs/site/smoke.cjs http://127.0.0.1:8036/
node docs/site/playground.test.cjs
```

The playground test switches the browser offline after loading each model. It uses a simulated microphone with a speech fixture and an image from the SDK tests. These inputs remain outside the publish directory. The tests also check narrow layouts, explicit model loading, streaming, edited redactions and same-origin requests.
