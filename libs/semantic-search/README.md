# @local-intelligence/semantic-search

Find related text even when the words differ. The app generates embeddings on the device and stores the search index in SQLite.

**React Native for iOS and Android** · [Node.js SDK](https://www.npmjs.com/package/@local-intelligence/sdk) · [All Local Intelligence SDKs](https://github.com/DeBrie/local-intelligence#choose-an-sdk)

## Installation

```bash
npm install @local-intelligence/semantic-search @local-intelligence/core
```

Core includes the Rust storage engine and SQLite. Run `pod install` in the iOS folder and rebuild the native app. When upgrading, remove any manual SQLite driver configuration used solely for Local Intelligence.

Keep the same `databasePath` to reopen an existing index. Relative names resolve under the app’s databases directory on Android and Library on iOS, or the configured iOS app group container. Absolute paths are accepted. Use `:memory:` for an isolated index that disappears on `close()`.

## Features

- **On-device embeddings** - Generate vectors locally
- **Semantic search** - Find similar content by meaning
- **Index management** - Create and query vector indexes
- **iOS**: NLEmbedding (512-dim)
- **Android**: MiniLM-L6-v2 TFLite (384-dim)

Rust uses the bundled sqlite-vec extension for cosine search. The first open of a plain SQLite index builds its vector index from the stored embeddings.

## Usage

```typescript
import { initialize, SemanticIndex } from '@local-intelligence/semantic-search';

await initialize();
const index = new SemanticIndex({ databasePath: 'docs.sqlite' });
await index.initialize();
try {
  await index.addBatch([
    { id: '1', text: 'Introduction to AI', metadata: { category: 'tech' } },
    { id: '2', text: 'Cooking recipes' },
  ]);
  const results = await index.search('artificial intelligence basics');
  console.log(results[0]?.similarity);
} finally {
  await index.close();
}
```

The index uses cosine similarity. Existing L2 indexes use exact cosine scoring without rewriting stored data. The `useSemanticSearch` hook initializes the embedding model and closes its database on unmount.

## Platform Note

The built-in English sentence embedding must be available on iOS. Some simulators lack this asset and initialization will reject with `MODEL_NOT_READY`. Use an iOS device with that language resource for verification.

Embeddings are **not compatible across platforms**. Indexes built on iOS cannot be searched from Android and vice versa.

## Platform Support

| Platform | Minimum Version |
| -------- | --------------- |
| iOS      | 15.0            |
| Android  | API 24          |

## License

MIT
