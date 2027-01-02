# @local-intelligence/sdk

Run chat, translation, OCR, speech and document search locally in Node.js. This package gives JavaScript and TypeScript apps access to the same Rust runtime that powers Local Intelligence on phones, desktops and servers.

For React Native, install [`@local-intelligence/core`](https://www.npmjs.com/package/@local-intelligence/core). For native Android, iOS, Python, .NET, C++ or Rust, [choose an SDK](https://github.com/DeBrie/local-intelligence#choose-an-sdk).

## Installation

If your registry still serves an earlier version, use the [verified GitHub release downloads](../RELEASE-DOWNLOADS.md).

```sh
npm install @local-intelligence/sdk
```

The npm package includes native addons for macOS and Linux (glibc) on x64 and arm64. Local builds target the build host. The low-level calls are synchronous, so run expensive tasks on a worker thread. The LocalAI client below handles this for you.

## Try the CLI

With a source build, run `npx local-intelligence setup` to choose a model interactively. See [LocalAI and starter apps](https://github.com/DeBrie/local-intelligence/blob/main/sdks/LOCAL-AI.md) for the asynchronous client and examples.

```sh
npx --yes @local-intelligence/sdk@0.2.1 demo
npx --yes @local-intelligence/sdk@0.2.1 setup documents --root ./models
```

The first command returns a strict quote without any models. The second downloads and verifies OCR, PII and embedding models (153 MB). Use `--dry-run` to list packages or `--offline` to verify local files only. [Explore the interactive demo and guides](https://debrie.github.io/local-intelligence/).

With the CLI built from this checkout and `ORT_DYLIB_PATH` configured, run `./node_modules/.bin/local-intelligence setup documents --offline --check-runtime` to check that each installed graph opens. The CLI releases each model before checking the next one.

## Search a document without a model

Save a passage to SQLite and retrieve it with a question. This example runs offline and needs no model files or server.

```ts
import { execute } from '@local-intelligence/sdk';

const databasePath = './manual.sqlite';
execute({
  op: 'rag.index',
  databasePath,
  id: 'guide',
  text: 'Press reset for four seconds.',
});
const result = execute({
  op: 'rag.answer',
  databasePath,
  question: 'How long do I press reset?',
});
console.log(result.answer);
console.log(result.sources[0].id);
```

```text
[1] Press reset for four seconds.
guide
```

## Run a model offline

[Install the models you need](https://github.com/DeBrie/local-intelligence/blob/main/sdks/README.md#install-the-default-models) and set `ORT_DYLIB_PATH` to an ONNX Runtime library with API 20. See the [request examples](https://github.com/DeBrie/local-intelligence/blob/main/rust/README.md#request-examples) and [TypeScript guide](https://github.com/DeBrie/local-intelligence/blob/main/sdks/README.md#typescript) for inference and streaming. Only pass trusted file paths.
