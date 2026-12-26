# @local-intelligence/semantic-search

On-device semantic search and text embeddings for React Native. Build vector search without cloud dependencies.

## Installation

```bash
npm install @local-intelligence/semantic-search @local-intelligence/core @op-engineering/op-sqlite
```

## Features

- **On-device embeddings** - Generate vectors locally
- **Semantic search** - Find similar content by meaning
- **Index management** - Create and query vector indexes
- **iOS**: NLEmbedding (512-dim)
- **Android**: MiniLM-L6-v2 TFLite (384-dim)

Enable `"op-sqlite": { "sqliteVec": true }` in your app’s package.json and rebuild native dependencies.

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
