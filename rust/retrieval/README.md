# Local retrieval

Use the typed Rust `VectorStore` and `Rag` APIs directly, or send one JSON request per call to `dispatch`. Each `dispatch` call opens and closes a persistent SQLite file, so supply a writable `databasePath`. The two indexes can share a file with distinct table names.

- Vector requests require `modelId` and `embeddingDimensions`. Optional settings are `tableName` (default `vector_index`), `revision` and `preprocessing`. Operations include `vector.upsert` with `entries`, `vector.search` with `embedding`, `vector.get` and `vector.remove` with `id`, `vector.stats` and `vector.clear`.
- RAG requests use the default table `rag_index`. Use `rag.index` with `id`, `text`, optional `metadata` and `chunkSize`, `rag.remove` with `id`, or `rag.retrieve` and `rag.answer` with `question`, optional `limit`, `minSimilarity` and `maxContextChars`. The standalone crate returns numbered extracts. `answer_with` accepts a generator. The SDK also supports a local `modelPath` when built with chat and retrieval.

## Mobile connections

Each React Native core module owns a `Retrieval` instance. Its `dispatch_in(request, directory)` method resolves relative database names under the app’s existing database directory. Absolute paths and `:memory:` are preserved.

Call `vector.open` or `rag.open` with the database path and index configuration. Supply the returned numeric `handle` in subsequent requests in place of that configuration. Sending `{"op":"close","handle":0}` releases handle 0. Dropping the module releases all remaining connections. Each `:memory:` index has its own connection and loses its data on close.

## Testing

Run from the repository root with installed npm dependencies and Node 22.13 or later. Jest uses the Rust example in `--stream` mode to exercise the mobile request protocol. It also checks interoperability with stateless requests and seeds legacy databases with Node’s SQLite driver. The tests build the example automatically unless `LI_RETRIEVE_BIN` points to a prebuilt executable.

```sh
cargo test --manifest-path rust/Cargo.toml -p local-intelligence-retrieval
cargo build --manifest-path rust/Cargo.toml -p local-intelligence-retrieval --example retrieve
LI_RETRIEVE_BIN="$PWD/rust/target/debug/examples/retrieve" \
  node_modules/.bin/jest --projects libs/vector-store/jest.config.js libs/rag/jest.config.js libs/semantic-search/jest.config.js --runInBand
```
