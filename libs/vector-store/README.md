# @local-intelligence/vector-store

Save precomputed embeddings with text and metadata in SQLite. Search by cosine similarity and reopen the same index across app launches.

**React Native for iOS and Android** · [Node.js SDK](https://www.npmjs.com/package/@local-intelligence/sdk) · [All Local Intelligence SDKs](https://github.com/DeBrie/local-intelligence#choose-an-sdk)

## Installation

```bash
npm install @local-intelligence/core @local-intelligence/vector-store
```

Core includes the Rust storage engine and SQLite. Run `pod install` in the iOS folder and rebuild the native app. When upgrading, remove any manual SQLite driver configuration used solely for Local Intelligence.

Keep the same `databasePath` to reopen an existing index. Relative names resolve under the app’s databases directory on Android and Library on iOS, or the configured iOS app group container. Absolute paths are accepted. Use `:memory:` for an isolated index that disappears on `close()`.

## Usage

```typescript
import { VectorStore } from '@local-intelligence/vector-store';

const store = new VectorStore({
  databasePath: 'notes.sqlite',
  modelId: 'example-encoder',
  revision: '1',
  preprocessing: 'lowercase',
  embeddingDimensions: 2,
});

await store.initialize();
try {
  await store.upsert([
    { id: 'a', embedding: [1, 0], text: 'Apples', metadata: { page: 1 } },
    { id: 'b', embedding: [0, 1], text: 'Oranges' },
  ]);
  const matches = await store.search([0.9, 0.1], { limit: 1 });
  console.log(matches[0]?.id); // a
} finally {
  await store.close();
}
```

Use the same model and preprocessing for documents and queries. The store rejects a different model ID, revision, preprocessing identifier or vector width when reopening an index. Supply a revision when available. It defaults to `unversioned` and preprocessing defaults to `default`. Rebuild from source text in a new table when changing models.

- `upsert(entries, { skipDuplicates })` writes one atomic batch and returns `{ added, skipped }`. Existing IDs are replaced by default.
- `search(embedding, { limit, minSimilarity, includeMetadata })` returns cosine-ranked matches. Defaults are 10, 0 and true.
- `getEntry(id)`, `remove(id)`, `getStats()` and `clear()` operate on the selected table. Its default name is `vector_index`.
- SQLite stores document text, vectors and metadata on disk. Choose a database location appropriate for the app's data.

Rust uses the bundled sqlite-vec extension for cosine search. When opening a plain SQLite index for the first time, it builds the vec0 table from the stored embeddings. Legacy L2 tables retain their vectors and use exact cosine scoring. On first open, a legacy index without model information adopts the supplied identity after a width check. Only do this if the original model is known.
