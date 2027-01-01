# Documentation and browser demo

Publish only the `public/` directory, with its files at the same relative URLs. Run the Python 3.10+ build below first. It writes the catalogue, benchmark summaries and three editable ZIPs to the ignored public/downloads directory. Only the app entry point, shared UI, documentation and licence enter each archive. No package install or API server is needed. The host must serve `.mjs` as JavaScript. From the repository root, preview over HTTP with Python 3.

```sh
python3 docs/site/build.py
python3 -m http.server 8020 --directory docs/site/public --bind 127.0.0.1
```

Open [the local preview](http://127.0.0.1:8020/). Check [the explorer](http://127.0.0.1:8020/explore.html) after changes to the apps, model catalogue or M4 results. The [Pages workflow](../../.github/workflows/docs-site.yml) uploads this directory on changes to main. Check that the release versions in the quickstart and model setup commands match the package registries when publishing a new SDK.

## How the demo works

The editable guide lives in JavaScript memory. No analytics, service workers, external assets or uploads are needed. After loading, the page can search while disconnected. Reloading the site requires the host. Use sample data only.

For three short pages (at most 360 UTF-16 units each), each page fits a single SDK chunk. [The browser scorer](public/search.mjs) follows [the Rust lexical scorer](../../rust/retrieval/src/rag.rs), normalizes term counts, ranks by cosine similarity, and returns the first matching page in a tie. Missing shared terms return no match. The browser does not run ONNX, SQLite, strict grounding, PII masking or PDF extraction. The guides show how to use those features in the native SDKs.

## Verification

Check generated downloads and chart values with Python, then run the static checks and search tests with Node.js 22+.

```sh
python3 -m unittest discover -s docs/site
node --test docs/site/*.test.mjs
```

Set `PARITY` to run the native comparison too. This test indexes the sample and edited pages through the SDK in a temporary SQLite database, then checks the page, quote and score for each query. It also runs the reviewed-page and strict query examples in the guides. No model files are needed.

```sh
cargo build --locked --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features full --example parity
PARITY=rust/target/debug/examples/parity node --test docs/site/*.test.mjs
```

For browser checks, try all four suggestions, including Wi-Fi (no match). Browse away and follow the citation back. Edit a page, search for your new terms, restore the sample, and switch between each quickstart. Check keyboard navigation, narrow layouts and offline searches after loading.

For an automated deployed check, install `playwright-core` locally and run `node docs/site/smoke.cjs` with Chrome available. Pass a preview URL as the first argument to test another build. At two viewport widths the test switches the isolated context offline to check queries, citations, edits and reset. It checks language links across a reload, downloads the ZIPs, then goes offline again to test model filtering and benchmark selection.
