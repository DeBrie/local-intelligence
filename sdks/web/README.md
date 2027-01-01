# Local Intelligence for browsers

The browser SDK runs chat, semantic search, speech recognition and synthesis, image classification and visual questions on the user's device. It exports JavaScript modules and TypeScript declarations. The package contains no model weights. You choose how to verify, store and load the assets. The examples below assume a bundled browser app with local model files and runtime assets.

## Install the local package

Build from the repository root. The package check installs the tarball in an empty, temporary project and checks the JavaScript imports and TypeScript declarations.

```sh
npm install --prefix sdks/web --no-package-lock --ignore-scripts
node sdks/web/verify-package.cjs
```

In the consuming application, install the resulting file and its runtime peer dependency.

```sh
npm install /path/to/local-intelligence/sdks/web/dist/local-intelligence-web-0.2.0.tgz onnxruntime-web@1.23.2
```

Serve the matching ONNX Runtime Web `.mjs` and `.wasm` assets from your own origin. For offline startup, cache the application, runtime and model files with a service worker, or read model bytes from local storage. The VLM example uses an additional local runtime. Initial loading still needs access to the configured local assets. Once sessions are ready, inference needs no network.

```js
import * as runtime from 'onnxruntime-web/webgpu';
import * as sdk from '@local-intelligence/web';

runtime.env.wasm.wasmPaths = new URL('/ort/', location.href).href;
runtime.env.wasm.numThreads = 1;
const options = { runtime, provider: 'auto' };

async function asset(name) {
  const response = await fetch('/models/' + name);
  if (!response.ok) throw new Error('Model file unavailable');
  return response;
}
const bytes = async (name) => new Uint8Array(await (await asset(name)).arrayBuffer());
const json = async (name) => (await asset(name)).json();
const text = async (name) => (await asset(name)).text();
```

Use `provider: 'wasm'` for a consistent CPU baseline. `auto` attempts WebGPU when exposed by the browser, falling back to WASM on session creation or a failed graph run. Explicit `webgpu` propagates failure. The `provider` property reports session configuration, not per-kernel placement. Individual operators can still execute on CPU. Run long computations in a worker to keep the UI responsive. Await each operation before mutating an index or closing its session.

## Chat and citations

Supply the cached SmolLM2-Instruct 135M or 360M ONNX graph and tokenizer, plus the MiniLM graph and vocabulary. The directory names here follow the SDK model catalog. You can provision the 135M graph and MiniLM with `local-intelligence setup chat` and `local-intelligence setup embed` on a development host.

```js
const base = 'smollm2-135m-instruct-int8/';
const chat = await sdk.openChat(await bytes(base + 'model_quantized.onnx'), await json(base + 'tokenizer.json'), options);
const index = await sdk.openMiniLM(await bytes('minilm-onnx/model_quantized.onnx'), await text('minilm-onnx/vocab.txt'), options);
const controller = new AbortController();
try {
  await index.upsert('guide-page-2', 'The capital of France is Paris.');
  const quote = await index.answer('What is the capital of France?');
  console.log(quote.answer, quote.sources);

  const reply = await index.answer('What is the capital of France?', {
    chat,
    limit: 1,
    minScore: 0.45,
    maxTokens: 24,
    signal: controller.signal,
    onCitation: ({ marker, id, text }) => console.log(marker, id, text),
    onDelta: (delta) => console.log(delta),
  });
  if (reply.status === 'ok') console.log(reply.evidence, reply.sources);
} finally {
  await index.close();
  await chat.close();
}
```

Use `chat.generate(prompt, options)` directly for standalone chat. A conversation can start with a system message, continue with user and assistant messages, and must end with a user message. Greedy decoding accepts up to 4,096 output tokens within an 8,192-token context. Each generation has its own key/value cache. Call `controller.abort()` or return `false` from `onDelta` to stop. Cancellation raises `AbortError` at a processing boundary. An in-flight kernel may still finish.

`index.answer` defaults to numbered verbatim passages, a score threshold of 0.45 and at most three results. Insufficient similarity yields `no_match`, null text and no sources. With a chat model, `answer` contains a generated draft and `evidence` contains separately numbered passages. The optional `onCitation` callback receives each source with its marker before the first text delta. Return false or abort the signal to cancel. Citation `[1]` refers to `sources[0]`. Similarity alone does not establish factual support. Review the retrieved text before relying on a generated answer. The native strict evidence filter and SQLite persistence are outside this package.

`index.embed(text)` returns a normalized 384-element Float32Array. Split inputs into passages of at most 256 WordPiece tokens including special tokens. `search(query, {limit, minScore})` ranks by cosine similarity. Use `remove(id)` or `clear()` to delete entries. Closing the session clears the in-memory index.

## Private documents and PII review

These helpers work without a model. `detectPII(text)` returns non-overlapping candidate spans with UTF-16 offsets suitable for `text.slice(start, end)`. `redactPII(text)` also returns a masked draft. The local patterns cover common email addresses, phone numbers, US Social Security number formats, checksum-valid card numbers and IPv4 addresses. Expect false positives and missed identifiers, including names. Always let a person check and edit the draft. Detection and redaction inputs are limited to 65,536 UTF-16 units. Approved text passed to `documentPassages` can contain up to 131,072 UTF-16 units to allow for redaction markers and edits.

`reviewDocument(file)` accepts a non-empty UTF-8 Blob up to 64 KiB, including plain text and Markdown. It returns `source`, `text` (masked) and `findings`. Keep the original in the review UI. Only pass explicitly approved text to the index. Render untrusted excerpts as text. PDF, OCR and rich document formats require separate extraction.

```js
const draft = await sdk.reviewDocument(file);
editor.value = draft.text;

// Call this from the approval action with a dedicated MiniLM session.
async function searchReviewed(index, question) {
  index.clear();
  try {
    for (const { id, text } of sdk.documentPassages(editor.value)) {
      await index.upsert(id, text);
    }
    return await index.answer(question, { limit: 2 });
  } finally {
    index.clear();
  }
}
```

`documentPassages` splits paragraphs into numbered passages sized for the MiniLM tokenizer. The IDs are passage numbers, independent of printed page numbers. The [playground](../../docs/site/README.md) shows the complete flow.

## Audio and a spoken conversation

Use the Wav2Vec2 and Kokoro models from the [audio fixtures](https://github.com/DeBrie/local-intelligence/blob/main/sdks/models/audio/README.md). Provide a local English phonemizer through the callback. The playground and browser tests use the pinned MIT HeadTTS English G2P source and BSD CMUdict data (see the [playground notes](../../docs/site/README.md)). Review third-party asset licences and notices when distributing them.

```js
// Example: stage the same pinned English modules, dictionary and adapter
// as docs/site/build.py beside your app. Initialise before going offline.
import { Language } from './headtts/modules/language-en-us.mjs';
import { createEnglishPhonemizer } from './english-phonemizer.mjs';
const phonemize = createEnglishPhonemizer(Language, await text('headtts/dictionaries/en-us.txt'));

const transcriber = await sdk.openTranscriber(await bytes('asr/model_quantized.onnx'), await json('asr/vocab.json'), options);
const prefix = 'kokoro-82m-v1-int8/';
const speech = await sdk.openKokoro(await bytes(prefix + 'model.onnx'), await json(prefix + 'tokenizer.json'), new Float32Array((await bytes(prefix + 'af_heart.bin')).buffer), { ...options, phonemize });
try {
  // Supply a live chat session and mono Float32Array PCM at 16 kHz.
  const turn = await sdk.voiceTurn({ transcriber, chat, speech }, samples, { maxTokens: 48 });
  console.log(turn.transcript.text, turn.reply.text, turn.audio.sampleRate);
} finally {
  await speech.close();
  await transcriber.close();
}
```

`transcriber.transcribe(samples)` takes 25 ms to 30 seconds of speech and returns text with estimated word times. Its optional callback receives words after the window is decoded. `speech.synthesize(text)` accepts up to 510 supported phonemes and returns mono 24 kHz floating point samples. The application owns recording, permission prompts, resampling and playback.

## Images

```js
const classifier = await sdk.openClassifier(await bytes('vision/mobilenet.onnx'), await text('vision/imagenet.txt'), options);
try {
  console.log(await classifier.classify(imageBlob, { limit: 3 }));
} finally {
  await classifier.close();
}
```

Use a local PNG, JPEG or WebP Blob. For download progress, pass an optional `onProgress(file, loaded)` callback to `openVisionLanguage`. It receives cumulative bytes per file from Transformers.js. For visual questions use the optional `@huggingface/transformers@3.8.1` browser bundle and SmolVLM-256M-Instruct q8. Serve its matching runtime files from a separate same-origin directory. The VLM loader rejects remote model IDs or URLs. It expects an origin-relative model folder and local-only runtime settings.

```js
import * as transformers from '@huggingface/transformers';

transformers.env.allowLocalModels = true;
transformers.env.allowRemoteModels = false;
transformers.env.backends.onnx.wasm.wasmPaths = new URL('/tf/', location.href).href;
transformers.env.backends.onnx.wasm.numThreads = 1;
const vlm = await sdk.openVisionLanguage('/models/SmolVLM', {
  transformers,
  provider: 'wasm',
});
try {
  console.log(await vlm.ask(imageBlob, 'What animal is here?', { maxTokens: 24 }));
} finally {
  await vlm.close();
}
```

VLM inference uses one image without high-resolution tiling. It defaults to WASM. Its optional `auto` mode retries model loading on WASM if WebGPU initialization fails. For arbitrary ONNX graphs use `openGraph(bytes, options)`, call `run(feeds)`, dispose your input and output tensors, and close the graph.

## Reproduce browser checks

The test harness serves only local files over loopback and blocks external requests. It disables fetch during inference. Provide the repository's `dist/parity` fixtures for chat, vision, audio and language. The first two setup commands below download test browsers and pinned optional test assets. The latter include the [SmolVLM q8 files](https://huggingface.co/HuggingFaceTB/SmolVLM-256M-Instruct/tree/d039ab0d4b9311b617e8ffec1d06c8464364aeb3/onnx), Transformers.js and the HeadTTS English G2P source/dictionary. Omit `--download` to recheck the cached files offline.

```sh
cd sdks/web
PLAYWRIGHT_BROWSERS_PATH="$PWD/node_modules/.browsers" node node_modules/playwright-core/cli.js install firefox webkit
bash prepare-extras.sh --download
npm test
TASKS=turn,chat,vision,asr,speech,vlm node verify-package.cjs --browser
BROWSERS=chrome,webkit,firefox TASKS=fallback node verify-package.cjs --browser
BROWSERS=firefox,webkit TASKS=chat,vision,asr,speech,vlm node browser.test.cjs
PROVIDER=webgpu TASKS=search,chat,vision node browser.test.cjs
```

Use the default `node browser.test.cjs` for Chrome WASM without optional speech-synthesis and VLM bundles. A real voice turn loads three models into one browser context and can use substantial memory. The tests check example outputs, cancellation and source identity. They do not measure general model quality or guarantee performance on other hardware.

The `fallback` check uses `auto`, intentionally rejects WebGPU session creation when GPU support is exposed and runs MiniLM and SmolLM2 on the actual WASM backend. It aborts the first answer after one delta, then checks a fresh answer for a numbered source, matching streamed text and the expected fact. The three targets are installed Chrome (Chromium), Playwright WebKit and Playwright Firefox. Playwright WebKit tests the engine used by Safari. It does not test Apple's shipping Safari application. Safari WebDriver requires the user's Allow Remote Automation preference.
