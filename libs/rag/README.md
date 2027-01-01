# @local-intelligence/rag

Answer questions offline with passages from your documents. Each result includes the source document ID and any metadata you indexed.

**React Native for iOS and Android** · [Node.js SDK](https://www.npmjs.com/package/@local-intelligence/sdk) · [All Local Intelligence SDKs](https://github.com/DeBrie/local-intelligence#choose-an-sdk)

## Installation

```bash
npm install @local-intelligence/core @local-intelligence/rag
```

Default retrieval uses cosine similarity over normalized term frequencies, with English stop words removed. It matches words, so synonyms without shared terms can yield no match. No separate vector database or embedding model is required.

In 0.4.0, pass `hybrid: { modelPath: '/absolute/path/to/minilm-onnx', rerank: true }` to `new Rag` to combine full-text matches with MiniLM embeddings. Index every document with the same weights and vocabulary before querying. To score the shortlist with a local [cross-encoder](https://github.com/DeBrie/local-intelligence/blob/main/rust/retrieval/README.md#optional-neural-reranking), add `rerankerPath` to the constructor’s `hybrid` options. The wrapper only forwards that directory on queries. Read the resulting `rerankScore` separately from `similarity`. Use an absolute app-private database path to share a persistent index with Core's `document.ingest`. See [hybrid search](https://github.com/DeBrie/local-intelligence/blob/main/rust/retrieval/README.md#hybrid-search-with-the-sdk) and [document review and redaction](https://github.com/DeBrie/local-intelligence/blob/main/sdks/DOCUMENTS.md).

Core includes the Rust storage engine and SQLite. Run `pod install` in the iOS folder and rebuild the native app. When upgrading, remove any manual SQLite driver configuration used solely for Local Intelligence.

Keep the same `databasePath` to reopen an existing index. Relative names resolve under the app’s databases directory on Android and Library on iOS, or the configured iOS app group container. Absolute paths are accepted. Use `:memory:` for an isolated index that disappears on `close()`.

## Usage

```typescript
import { Rag } from '@local-intelligence/rag';

const manual = new Rag({ databasePath: 'manual.sqlite' });
await manual.initialize();
try {
  await manual.index({
    id: 'reset',
    text: 'Press reset for four seconds.',
    metadata: { page: 3 },
  });
  const result = await manual.answer('How do I reset the device?');
  if (result.status === 'ok') {
    console.log(result.answer, result.sources[0].metadata?.page);
  }
} finally {
  await manual.close();
}
```

Pass `{ documentIds: ['reset'] }` to `retrieve` or `answer` to search only those documents before ranking. Omit `documentIds` to search all documents. An empty array matches nothing.

By default, `answer` returns numbered verbatim passages. For generated prose, pass a local generation function. Apps using the optional chat package can pass `generate` directly.

```typescript
import { generate } from '@local-intelligence/chat';
import { Rag } from '@local-intelligence/rag';

const manual = new Rag({
  databasePath: 'manual.sqlite',
  generate,
  modelPath: '/absolute/path/to/local/model.task', // required on Android
});
const controller = new AbortController();
await manual.initialize();
try {
  const result = await manual.answer('How do I reset the device?', {
    limit: 3,
    maxContextChars: 4096,
    onDelta: (delta) => console.log(delta),
    signal: controller.signal, // call controller.abort() from the cancel handler
  });
  console.log(result.sources);
} finally {
  await manual.close();
}
```

`index` atomically replaces a document with the same ID. `remove(id)` deletes its passages. The default table is `rag_index`. Use `chunkSize` (default 800 Unicode code points) to choose passage length. The source text and metadata are stored locally in SQLite.

`retrieve(question, options)` returns matching passages with document ID, zero-based chunk number, text, similarity and metadata. The context budget applies to the combined passage text. Set `minSimilarity` from 0 to 1 to filter weak matches. With no matches, `answer` returns `{ status: 'no_match', answer: null, sources: [] }` and skips generation.

An injected generator receives a prompt containing the retrieved text and question. Use an on-device implementation that respects the supplied abort signal. Check generated claims against the returned sources.

## Reject weak evidence

```ts
const rag = new Rag({
  databasePath: '/files/guide.sqlite',
  hybrid: {
    modelPath: '/files/minilm',
    rerankerPath: '/files/ms-marco',
    minRerankScore: 0,
  },
});
await rag.initialize();
try {
  const result = await rag.answer('Can I take my bike on the train?');
  if (result.status === 'no_match') {
    console.log(result.evidence?.reason);
  }
} finally {
  await rag.close();
}
```

This example assumes an existing hybrid index. The cutoff is a raw logit specific to the cross-encoder. Rejected requests skip the generator and the streaming callback. An accepted answer retains its sources and evidence diagnostics. Test the [coverage tradeoff](https://github.com/DeBrie/local-intelligence/blob/main/benchmarks/accuracy/README.md#retrieval-with-an-evidence-cutoff) on your own questions before choosing a cutoff.

## Review a possible source

With a local hybrid index and reranker, display an optional highlight after a strict abstention.

```ts
const hits = await rag.retrieve(question, { reviewSentences: true });
for (const hit of hits) {
  if (!hit.review) continue;
  const { startIndex, endIndex } = hit.review;
  const quote = hit.text.slice(startIndex, endIndex);
  showSource(hit.id, hit.chunk, hit.text, quote, hit.review.recommended === true);
}
```

With the supported model pair, the first highlight can include a `supportScore` and a `recommended` flag. The optional flag prioritizes a passage for human inspection. An absent flag means no recommendation is available.

Show the full passage alongside the highlight. A search result can be relevant even when it lacks the requested fact. Keep the strict answer unchanged. The highlight's offsets are relative to the passage and its score is a raw cross-encoder logit.

## Quote matching sentences and abstain

Pass `answerMode: 'strict'` to `answer` to receive exact quotes with source references. This mode works without models, bypasses any configured generator and calls `onDelta` once for a successful answer. A rejected request emits no text.

```ts
const rag = new Rag({ databasePath: ':memory:' });
await rag.initialize();
try {
  await rag.index({
    id: 'terms',
    text: 'The service agreement expires on 30 June 2027. The renewal fee is £450.',
    metadata: { page: 2 },
  });
  const result = await rag.answer('When does the service agreement expire?', {
    answerMode: 'strict',
  });
  if (result.status === 'ok') {
    console.log(result.sources[0].text, result.sources[0].metadata?.page);
  } else {
    console.log(result.grounding?.reason);
  }
} finally {
  await rag.close();
}
```

An early termination fee question returns `no_match` on this document. The English filter checks for matching words in the same sentence and skips masked text. It can miss paraphrases or return a topical passage that does not fully answer the question. Review the [matching rules and limits](https://github.com/DeBrie/local-intelligence/blob/main/rust/retrieval/README.md#strict-answers-with-verbatim-citations).

If your application treats running a project as ownership, pass `questionAliases` with `answerMode: 'strict'`. The same option works on a direct `rag.answer` request.

```ts
const result = await rag.answer('Who runs Atlas?', {
  answerMode: 'strict',
  questionAliases: [
    {
      subjects: ['Atlas'],
      patterns: ['Who runs {subject}?'],
      canonical: 'Who is the {subject} project owner?',
    },
  ],
});
```

For this match, `result.grounding?.matchedQuestion` is `Who is the Atlas project owner?`. Quotes keep the original source wording. The rule leaves “Who runs Atlas in May?” unchanged.

### Highlight a phrase for human review

In a source build, optionally add a local question-answering reader to a sentence review. This requires the [evaluated MiniLM and MS MARCO pair](https://github.com/DeBrie/local-intelligence/blob/main/benchmarks/accuracy/README.md), no custom rerank threshold and a hybrid index. Supply the absolute directory containing the reader's `model_quantized.onnx` and `vocab.txt`.

```ts
const [hit] = await rag.retrieve(question, {
  reviewSentences: true,
  reviewModelPath: '/models/reader',
  minSimilarity: 0,
  limit: 3,
});
const hint = hit?.review?.span;
if (hint) showPassage(hit.text, hint.startIndex, hint.endIndex);
```

The optional span is a verbatim substring within the first recommended sentence. The offsets count UTF-16 units from the beginning of the passage and the end is exclusive. Show the surrounding passage and source. A highlighted phrase can be misleading on an unsupported question. Keep the strict answer separate. See [evaluation and reader setup](https://github.com/DeBrie/local-intelligence/blob/main/benchmarks/accuracy/READER.md).
