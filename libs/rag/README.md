# @local-intelligence/rag

Index text, retrieve matching passages and answer questions offline. Retrieval uses cosine similarity over normalized term frequencies, with English stop words removed. It matches words, so synonyms without shared terms can yield no match.

```bash
npm install @local-intelligence/core @local-intelligence/rag
```

No separate vector database or embedding model is required.

Core includes the Rust storage engine and SQLite. Run `pod install` in the iOS folder and rebuild the native app. When upgrading, remove any manual SQLite driver configuration used solely for Local Intelligence.

Keep the same `databasePath` to reopen an existing index. Relative names resolve under the app’s databases directory on Android and Library on iOS, or the configured iOS app group container. Absolute paths are accepted. Use `:memory:` for an isolated index that disappears on `close()`.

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
