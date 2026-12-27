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

## Hybrid search with the SDK

Add `hybrid` to **both** the index request and each query to use a local [MiniLM ONNX directory](../../sdks/models/language/README.md) with the SDK’s `retrieval,language` features or `full`. Send these as two separate requests. No chat model or network is required.

```json
{"op":"rag.index","databasePath":"guide.sqlite","id":"rail","text":"Bicycles travel free on weekend trains.","metadata":{"page":2},"hybrid":{"modelPath":"/models/minilm-onnx"}}
```

```json
{"op":"rag.answer","databasePath":"guide.sqlite","question":"Can I bring my bike at no charge on Saturdays?","hybrid":{"modelPath":"/models/minilm-onnx","rerank":true}}
```

The example returns the numbered passage with document ID `rail` and page 2. `rag.retrieve` returns the passages directly. To generate a response, set a **top-level** chat `modelPath` or `modelRoot` on `rag.answer`. `hybrid.modelPath` always refers to the embedding model. When no evidence survives filtering, the answer is `no_match` and generation is skipped.

- SQLite FTS5 BM25 and sqlite-vec cosine search each contribute up to `max(20, 4 × limit)` candidates. Reciprocal rank fusion combines their ranks with a smoothing constant of 60. Dense scoring scans the indexed vectors.
- By default the second pass uses deterministic reranking. It combines relevance (65%), query-term coverage (20%) and normalized fusion rank (15%). Set `rerank: false` for fusion alone. It uses no additional neural model.
- `similarity` reports relevance, the larger of embedding cosine and term-frequency cosine scaled by query-term coverage. The SDK filters on this value before forming the final context. `minSimilarity` defaults to 0.45 for hybrid requests, zero for ordinary retrieval. Tune it on representative questions including ones without answers. Scores are not probabilities.
- Hybrid indexing caps `chunkSize` at 240 Unicode code points to stay within the portable MiniLM input limit. Queries longer than 254 WordPiece tokens are rejected. `limit` and `maxContextChars` still bound the final results.
- Index every document with the same model. To upgrade a lexical index, submit the original documents again with `hybrid`. Hybrid queries reject missing vectors or a different model fingerprint. For a different model, rebuild into another table. Ordinary lexical queries work on either index.
- Replacing or removing a document updates its passages, term postings, vectors and full-text index atomically. Use `rag.remove` without `hybrid`. A lexical-only replacement drops the old vectors, so reindex that document with `hybrid` before searching in hybrid mode. The database contains source text and metadata.
- Rust applications supplying their own encoder may pass a `Hybrid` session to `dispatch_with`. Use a stable fingerprint specific to the weights and preprocessing. Storage-only `dispatch` has no encoder and rejects hybrid requests.

With ONNX Runtime configured and `LI_MINILM` pointing to the model directory, run the real-model check from the repository root.

```sh
cargo test --locked --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features language,retrieval --lib hybrid::tests:: -- --include-ignored
```

### Optional neural reranking

To score each question and passage together, add `hybrid.rerankerPath` when calling `rag.retrieve` or `rag.answer`. This is a query-only option. Index with the original embedding model as above. Switching rerankers does not require rebuilding an index.

```json
{
  "op": "rag.answer",
  "databasePath": "guide.sqlite",
  "question": "Can I bring my bike at no charge on Saturdays?",
  "limit": 1,
  "acceleration": "auto",
  "hybrid": {
    "modelPath": "/models/minilm-onnx",
    "rerankerPath": "/models/ms-marco"
  }
}
```

The example requires two separate directories. The second contains the English [MS MARCO MiniLM L6 v2 cross-encoder](https://huggingface.co/Xenova/ms-marco-MiniLM-L-6-v2/tree/a09144355adeed5f58c8ed011d209bf8ee5a1fec) exported for ONNX. The SDK reads both files locally, with no automatic download. Check upstream terms before redistributing this optional model. To prepare the tested files separately, run these commands from the repository root.

```sh
export LI_RERANKER="$PWD/dist/parity/language/ms-marco"
mkdir -p "$LI_RERANKER"
(
  set -e
  cd "$LI_RERANKER"
  base='https://huggingface.co/Xenova/ms-marco-MiniLM-L-6-v2/resolve/a09144355adeed5f58c8ed011d209bf8ee5a1fec'
  curl -fsSL "$base/onnx/model_quantized.onnx" -o model_quantized.onnx
  curl -fsSL "$base/vocab.txt" -o vocab.txt
  shasum -a 256 -c <<'HASHES'
e9d8ebf845c413e981c175bfe49a3bfa9b3dcce2a3ba54875ee5df5a58639fbe  model_quantized.onnx
07eced375cec144d27c900241f3e339478dec958f92fddbc551f295c992038a3  vocab.txt
HASHES
)
```

- The SDK takes four times the requested `limit` from the fused results, with a shortlist size between 12 and 32. It scores only candidates that survived `minSimilarity`, up to the shortlist size. A zero result limit or context budget still returns no passages. Neural queries accept a maximum `limit` of 32.
- Each candidate gets a `rerankScore` containing the raw model logit. Higher scores rank first. Scores can be negative and are not probabilities. Original `similarity` values remain available. Equal logits preserve fusion order. Citations, the final limit and the context budget apply after reranking.
- Omit `rerank` or set it to `true` when passing `rerankerPath`. A conflicting flag, missing file, incompatible graph or failed inference returns an error. The SDK does not switch silently to heuristic ranking.
- The model expects dynamic-length int64 `input_ids`, `attention_mask` and `token_type_ids` plus a single float32 `logits` value per pair. Its session uses the request’s `acceleration` and `intraOpNumThreads` policy. A global `unload` request releases the idle reranker.

With `LI_MINILM`, `LI_RERANKER` and ONNX Runtime configured, run both real-model checks serially because they share a cached embedding session.

```sh
cargo test --locked --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features language,retrieval --lib hybrid:: -- --include-ignored --test-threads=1
```

### Require evidence before generation

Set `hybrid.minRerankScore` on a query with `hybrid.rerankerPath`. For example, this request requires a nonnegative MS MARCO logit.

```json
{
  "op": "rag.answer",
  "databasePath": "guide.sqlite",
  "question": "Can I bring my bike for free?",
  "hybrid": {
    "modelPath": "/models/minilm",
    "rerankerPath": "/models/ms-marco",
    "minRerankScore": 0
  }
}
```

The cutoff applies after candidate retrieval. It accepts finite numbers including negative values. A score equal to the cutoff passes. `minSimilarity` remains a separate first-stage filter. A gated query includes only complete passages that fit the context budget. It skips a passage if truncation could remove the evidence that earned its score.

- `rag.retrieve` still returns a list. A rejection yields an empty list.
- `rag.answer` adds `evidence` with `minRerankScore`, `bestRerankScore` and `reason`. The best score is the largest candidate logit before applying the context budget. It is null if there are no candidates.
- The reasons are `accepted`, `no_candidates`, `below_threshold` and `context_too_small`. A rejection returns `status: "no_match"`, `answer: null` and no sources. The SDK skips generation and emits no answer text.
- Omit the cutoff to retain ordinary reranking. A score is model-specific and cannot certify factual support. Test representative answered and unanswered questions on development data before setting a cutoff. See the [measured tradeoff](../../benchmarks/accuracy/README.md#retrieval-with-an-evidence-cutoff).

## Strict answers with verbatim citations

Set `answerMode` to `"strict"` on `rag.answer` when you want to show only matching source text. Try these two requests on the same database. No model is needed.

```json
{"op":"rag.index","databasePath":"terms.sqlite","id":"doc-1","metadata":{"page":2},"text":"The service agreement expires on 30 June 2027. The renewal fee is £450."}
```

```json
{"op":"rag.answer","databasePath":"terms.sqlite","question":"When does the service agreement expire?","answerMode":"strict"}
```

The answer is `[1] The service agreement expires on 30 June 2027.` The quote after `[1]` equals `sources[0].text`. Each source retains the original ID, chunk number, metadata and retrieval scores. Asking about an early termination fee instead produces this result.

```json
{"status":"no_match","answer":null,"sources":[],"grounding":{"reason":"insufficient_evidence"}}
```

- A strict request bypasses chat, including when you supply a model. A stream delivers the final numbered text once or emits nothing on abstention. Omit `answerMode` for the usual full passages or generated response.
- The check works with lexical and hybrid retrieval, including neural reranking. When using `hybrid.minRerankScore`, `evidence.reason` describes the earlier score check. A high score can still yield `no_match`. Use `status` and `grounding.reason` for the final outcome.
- The reasons are `supported` for returned quotes, `masked` for matching text containing `[REDACTED]` or `***`, `context_too_small` when quotes exceed the budget, and `insufficient_evidence` otherwise. Set `limit` to at most 32. The filter examines a bounded shortlist and quotes at most one matching sentence per chunk. Only complete quotes count toward `maxContextChars`.
- This conservative English word filter requires the content words of the question to appear together, with additional words supplying detail. It handles simple plurals and checks common time and quantity cues. It can miss synonyms and answers spanning chunks. Indexed chunks can themselves contain partial sentences. The match does not establish truth or resolve conflicting statements. Display the quotes with their sources for review before taking action.
