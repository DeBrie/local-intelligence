# LocalAI for Node.js and React Native

[Generate an app](../tools/create-local-intelligence-app/README.md) to try these source-build APIs. The high-level client uses the existing Rust requests. Node runs native calls in workers. React Native uses the Core bridge. The lower-level APIs remain available.

## Select and install a model

```ts
import { LocalAI } from '@local-intelligence/sdk';

const ai = await LocalAI.create({
  modelRoot: './models',
  databasePath: './review.sqlite',
  acceleration: 'auto',
  offline: false,
});
const report = await ai.capabilities();
console.log(report.memoryMiB, report.backends, report.recommendedChat);
if (report.recommendedChat) {
  const stop = new AbortController();
  // Connect stop.abort() to a cancel button.
  await ai.setup(await ai.selectChat(), {
    signal: stop.signal,
    onProgress: ({ modelId, stage, bytesDownloaded, totalBytes }) =>
      console.log(modelId, stage, bytesDownloaded, totalBytes),
  });
  try {
    console.log(await ai.chat('What is the capital of France?', { maxTokens: 24 }));
  } finally {
    await ai.unload();
  }
}
```

Outside the starter, set `ORT_DYLIB_PATH` to a trusted ONNX Runtime library before using Node inference. The client defaults to offline mode, `./models` and `./local-intelligence.sqlite` on Node. React Native imports `LocalAI` from `@local-intelligence/core` and needs an absolute, app-owned `modelRoot` plus a database path for indexing. Use the SDK directory format, separate from the React Native feature cache.

- `capabilities()` performs an offline check of CPU, memory, backends and model eligibility. Check each model's `compatible` and `reason` fields. A listed provider may still reject a particular graph.
- `selectChat()` uses the native [memory and CPU policy](MODELS.md#choose-a-chat-model-for-the-device). It prefers an installed eligible model over a new download. Set `maxDownloadBytes` to narrow the recommendation and cap each new package in setup.
- `setup(profile)` verifies files. With `offline: false`, missing packages are downloaded from the pinned catalog. The same applies to first use of `chat()` and `embed()`. Offline mode never initiates a transfer. For a damaged existing directory, inspect it and repair or remove it explicitly. The installer refuses to overwrite unverified files.
- Cancellation affects installation. A verified model may already have been committed when cancellation arrives. Retry the same call to reuse completed packages. The current partial file restarts from zero. For generation cancellation use [streaming chat](../libs/chat/README.md).
- `unload()` releases shared idle sessions across clients and keeps model files. Call it when finished, especially before a Node script exits.

## Review a document before saving

Install the PII model with `ai.setup('pii')` and add `ai.setup('ocr')` for scans, awaiting both calls. Extraction does not fetch models. Keep any originals outside the index. Check each page locally because automatic masking can miss private values.

```ts
const document = await ai.documents.open('/private/contract.pdf', 'ref-042');
const review = await document.redact({ pii: true, protection: 'contract' });

// Supply your own review UI. Return null if the user declines.
const approved = await reviewInApp(review.pages);
if (approved) {
  const saved = await review.index(approved);
  const result = await saved.ask('What is the renewal fee?', { requireEvidence: true });
  if (result.status === 'ok') showQuote(result.answer, result.citations);
  else showNoMatch();
}
```

Calling `review.index()` without edits approves the returned pages. Preserve page order and blank pages. Only approved text goes to SQLite. Use `ai.documents.fromPages(id, pages)` for previously reviewed material. Node generates a random ID if omitted on open. Supply an opaque ID on mobile. Reusing an ID replaces its pages. Reopen with `ai.documents.indexed(id)` and remove with `await saved.remove()`. Removal is not secure erasure. See the [document guide](DOCUMENTS.md) and [encrypted storage](../rust/retrieval/README.md#encrypted-indexes).

Questions are restricted to that ID. By default strict mode returns quotes and page metadata or `no_match`. Indirect wording can lead to abstention. Passing `requireEvidence: false` gives matching passages for review without the strict evidence check.

## React Native hooks

Keep a single client in state and mount the document component once it is ready. Each hook starts work on demand and exposes status and error. The [Expo examples](../tools/create-local-intelligence-app/templates) show how to render results.

```tsx
import { useDocument, type LocalAIClient } from '@local-intelligence/core';
import { useChat } from '@local-intelligence/chat';
import { useTranscription } from '@local-intelligence/transcription';

function useTools(ai: LocalAIClient) {
  const chat = useChat();
  const audio = useTranscription();
  const document = useDocument(ai);
  return { chat, audio, document };
}
```

- Call `chat.send(prompt, { provider: 'sdk', modelPath })` with the installed directory, render `chat.text` as it streams and call `chat.cancel()` to stop. Without a model path, the existing chat hook uses its own default download.
- Call `audio.transcribe('/path/to/recording.wav')` and read `audio.transcript`. Use a 16 kHz mono PCM16 WAV. Pass an explicit model path and SDK provider for preinstalled weights. `audio.cancel()` discards late results. The native file operation may finish in the background.
- Call `document.open(path, id)` or `document.fromPages(id, pages)`. On the next render review `document.review.pages`, then call `document.index(approvedPages)`. Once ready call `document.ask(question)` and read `document.result`. `document.reset()` clears the UI and ignores pending results. It cannot undo a write already submitted.
