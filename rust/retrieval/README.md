# Local retrieval

Use the typed Rust `VectorStore` and `Rag` APIs directly, or send one JSON request per call to `dispatch`. Each `dispatch` call opens and closes a persistent SQLite file, so supply a writable `databasePath`. The two indexes can share a file with distinct table names.

- Vector requests require `modelId` and `embeddingDimensions`. Optional settings are `tableName` (default `vector_index`), `revision` and `preprocessing`. Operations include `vector.upsert` with `entries`, `vector.search` with `embedding`, `vector.get` and `vector.remove` with `id`, `vector.stats` and `vector.clear`.
- RAG requests use the default table `rag_index`. Use `rag.index` with `id`, `text`, optional `metadata` and `chunkSize`, `rag.remove` with `id`, or `rag.retrieve` and `rag.answer` with `question`, optional `limit`, `minSimilarity` and `maxContextChars`. The standalone crate returns numbered extracts. `answer_with` accepts a generator. The SDK also supports a local `modelPath` when built with chat and retrieval.

## Mobile connections

Each React Native core module owns a `Retrieval` instance. Its `dispatch_in(request, directory)` method resolves relative database names under the app’s existing database directory. Absolute paths and `:memory:` are preserved.

Call `vector.open` or `rag.open` with the database path and index configuration. Supply the returned numeric `handle` in subsequent requests in place of that configuration. Sending `{"op":"close","handle":0}` releases handle 0. Dropping the module releases all remaining connections. Each `:memory:` index has its own connection and loses its data on close.

## Encrypted indexes

For private indexes, pass an object as `databasePath` to `document.ingest`, RAG or vector operations. A string still selects ordinary SQLite. Older native builds that require a string will reject the object. Use an application-controlled directory and a fresh 32-byte random key stored in the platform keychain or keystore. Supply it as 64 hexadecimal digits. Keep keys out of logs, source control and analytics, including logs of complete requests.

```ts
// keyHex comes from the application's secure storage.
const databasePath = { encryptedPath: '/private/app/review.li', keyHex };
execute({ op: 'document.ingest', databasePath, id: 'ref', reviewedPages });
const result = execute({
  op: 'rag.answer', databasePath, answerMode: 'strict',
  question: 'What is the renewal fee?',
});
const counts = execute({ op: 'rag.stats', databasePath });
```

The same location works with React Native's `new Rag({ databasePath })` and `new VectorStore({ databasePath, modelId, embeddingDimensions })`. Only one encrypted handle can open a file at a time. Close it before accessing the same file via another handle or a one-shot SDK call. Keep the adjacent empty `.li-lock` file in place. A failed save invalidates the handle. Close and reopen it to read the last persisted snapshot.

- `rag.stats` returns `tableName`, `documents` and `chunks`. `rag.remove` deletes one document. `rag.clear` clears the chosen table's passages and retrieval data. The React Native methods are `getStats()`, `remove(id)` and `clear()`. Vector indexes have corresponding operations.
- To migrate an existing database, call `execute({ op: 'rag.backup', databasePath: oldPath, destination: { encryptedPath: newPath, keyHex } })`. The equivalent `vector.backup` copies the same **whole database**, including other tables. The destination must be new. For key rotation, pass the old encrypted location as the source and a fresh key for the destination.
- Verify the new index before switching paths. The original, its journals and previous backups remain intact. Migration does not erase old plaintext. Keep the key available for as long as any copy is needed.

Encrypted snapshots default to 64 MiB of SQLite pages. To change the budget for a specific file, pass an integer `maxSizeMiB` from 1 to 256 alongside `encryptedPath` and `keyHex`. For example, `{ encryptedPath, keyHex, maxSizeMiB: 96 }` allows 96 MiB. Supply it on every open, including each side of a backup that needs a larger budget. The budget is local to the request and does not change the file format. An oversized file fails to open until the caller supplies enough capacity.

Increase the limit only on hosts with enough memory. It keeps the database, journal and temporary tables in memory, authenticates the entire file on open, and atomically replaces an AES-256-GCM snapshot after each write. Each save uses a fresh random nonce with `ring`. Allow memory for several copies and batch vector updates. Authentication failures stop the request. This protects the stored database only. It cannot protect source files, application memory or logs, prevent rollback to an older valid snapshot, or recover a lost key.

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

### Review a paraphrase after an abstention

With a hybrid index, use a second request to find a likely sentence. Preserve the original strict result. This is useful when the reader can decide whether the source supports the question.

```json
{
  "op": "rag.retrieve",
  "databasePath": "guide.sqlite",
  "question": "Can I bring my bike at no charge on Saturdays?",
  "reviewSentences": true,
  "hybrid": {
    "modelPath": "/models/minilm-onnx",
    "rerankerPath": "/models/ms-marco"
  }
}
```

The top-level `reviewSentences` option requires a local reranker and only applies to `rag.retrieve`. Each hit retains the passage text, document ID, chunk, metadata and passage score. `review.quote` is a highlighted substring of `text`. Its `startIndex` and `endIndex` count UTF-16 units from the start of the returned passage. The end is exclusive. Display the surrounding text so the reader can see exceptions and competing claims.

The cross-encoder ranks passages first. Within each hit, it considers up to 12 sentence spans, skips questions and explicit masks, and highlights the highest scoring candidate. A hit without an eligible highlight is omitted. The context budget never truncates a review hit. A configured threshold applies to the passage score. The separate `review.score` is a raw sentence logit. Neither score establishes that the question has an answer. See the [independent evaluations](../../benchmarks/accuracy/holdout/README.md#paraphrases-and-unstructured-text).

With the [pinned MiniLM and MS MARCO models](../../benchmarks/accuracy/evaluate.py), an eligible English query can also return `review.supportScore` and `review.recommended` on the first hit. The optional classifier compares competing passages and performs up to six extra cross-encoder calls to test how individual query terms affect the score. We omit these fields with other model fingerprints or an explicit `minRerankScore`. For the evaluated configuration use `limit: 3` and `minSimilarity: 0`.

Use `recommended === true` to draw a reader's attention to the source. The ranking score is uncalibrated. The recommendation also checks for conflicts in wording and scope. A high score alone is insufficient. Strict mode makes its decision independently. In [six paraphrase sets](../../benchmarks/accuracy/holdout/models/coverage.md), the classifier recommended 14 additional exact highlights after strict abstentions. Earlier runs recommended unsupported passages, including cases where two different actions shared a location. Verify the requested detail in the quote.

Reindex hybrid sources to prefer sentence boundaries at the 240-character limit. A sentence longer than the chunk budget may still split. Review and strict mode skip known fragments. Existing databases retain their original chunk boundaries.

## Limiting retrieval to specific documents

Pass `"documentIds": ["manual-v3", "appendix-v3"]` to
`rag.retrieve` or `rag.answer` to select an exact, case-sensitive set of indexed
document IDs. The filter runs before the lexical and dense candidate limits.
Omitting the field searches the whole table. An empty list matches nothing.
Null, non-array values, non-string elements and blank IDs are invalid.
The caller must resolve the trusted document IDs for the requested revision.
The filter cannot establish provenance or replace authorization checks.
Older builds can silently ignore unknown fields. Pin and test the implementation
and validate returned source IDs before using retrieved evidence.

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
- The filter continues checking eligible sentences in the shortlist after reaching the display limit. It abstains on some conflicting values assigned to the same subject or otherwise identical claims with different numbers or negation. For questions about cost, price or charge, it can flag competing amounts for the same item even when the second passage uses a different price term. It can miss paraphrases, qualifiers and evidence outside the shortlist. It may abstain on equivalent values written differently. See [conflicting clauses and simulated OCR errors](../../benchmarks/accuracy/holdout/README.md).
- For some English questions strict mode matches an action, its participants and the requested detail across changes in voice and word order. For example, “The club lends cameras to volunteers” can support “What can volunteers borrow from the club?” Swapping the lender and borrower changes the claim. See the [independent evaluation](../../benchmarks/accuracy/holdout/semantics/README.md) for coverage and limits.
- Matching uses normalized words, a limited set of inflections and paraphrases, and cues for the expected answer type. For example, a payment deadline alone cannot answer a fee question. A small set of question forms in other languages is supported. The filter does not translate, join facts across sentences, or correct digits in the returned text.
- Reindex existing documents to enable normalized lookup and checks for sentences clipped by chunk boundaries. New indexes store zero-weight lookup terms and boundary flags alongside ordinary term postings. Lexical strict search can use these extra terms at the default zero `minSimilarity`. A positive threshold still requires the original literal score. Ordinary retrieval continues to return full passages. Hybrid search uses its own ranking and checks the same boundary flags before passing text to strict mode.
- Strict mode skips fragments split across indexed chunks. A claim that spans a page break may still look complete on one page. Language, ambiguous references, conditions, unusual OCR damage and conflicting evidence outside the shortlist can all lead to omissions or incorrect support. Review the original source before taking action. An abstention does not establish that the answer is absent.

### Application vocabulary for strict answers

Use `questionAliases` on a strict `rag.answer` request when your application knows that two questions mean the same thing. For example, a project directory may define “runs” as project ownership. Leave out the rule for services where the operator and the owner can differ.

```json
{
  "op": "rag.answer",
  "databasePath": "projects.sqlite",
  "answerMode": "strict",
  "question": "Who runs Atlas?",
  "questionAliases": [{
    "subjects": ["Atlas", "North Star-2"],
    "patterns": ["Who runs {subject}?", "Who is in charge of {subject}?"],
    "canonical": "Who is the {subject} project owner?"
  }]
}
```

The SDK matches the whole question once, ignoring case, whitespace differences and an optional final question mark. Only listed subjects can match. For example, “Who runs Atlas in London?” keeps its original wording. A match sets `grounding.matchedQuestion` to the canonical question, even when no quote qualifies. The same question drives ranking and strict evidence checks. Original text, metadata, thresholds and quote budgets are preserved.

Keep rules in trusted application configuration. The application is responsible for semantic equivalence. The SDK checks evidence for the canonical question and cannot verify that a rewrite preserves intent. A renewal price may differ from an extension price. Only configure that mapping for products where those prices are equivalent.

Supply 1–32 rules, each with 1–16 literal patterns and 1–128 subjects. Each pattern and canonical question must contain exactly one `{subject}` slot and at least one letter outside it. Templates are limited to 256 UTF-8 bytes. Subjects are limited to 128 bytes and must contain a letter or number, with no control characters, braces or question marks. Invalid configurations and simultaneous matches with different canonical questions return errors. Omit the field to use the existing behavior.
Questions over 4096 bytes bypass alias matching.
