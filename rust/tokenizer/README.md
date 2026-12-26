# Shared WordPiece tokenizer

This crate prepares BERT-style model inputs for PII, sentiment and Android MiniLM. It uses vocabulary line numbers as IDs, lowercases words, splits punctuation, applies greedy WordPiece segmentation and pads to the requested length. Each continuation token spans its full original word. Offsets are half-open UTF-16 ranges for React Native, Kotlin and Swift's `NSString`. Special tokens and padding have offsets of `-1`.

```rust
use local_intelligence_tokenizer::WordPieceTokenizer;

let tokenizer = WordPieceTokenizer::from_file("vocab.txt")?;
let sentiment = tokenizer.tokenize("A useful result.", 512, true)?;
let pii = tokenizer.tokenize_strict("Call John.", 512)?;
```

Use `tokenize_strict` when silently dropping part of the text is unsafe. The regular method sets `truncated` and reserves space for the final separator. A 512-slot BERT input with special tokens fits 510 content tokens. React Native PII uses the strict path on both platforms.

The loader rejects duplicate entries and missing `[PAD]`, `[UNK]`, `[CLS]` or `[SEP]` tokens. The word length limit is 200 UTF-16 code units, consistent with Android. Longer words become one unknown token. Rust splits subwords at Unicode scalar boundaries and preserves original UTF-16 offsets. Swift's legacy segmentation uses extended grapheme clusters, so unusual decomposed text can differ.

## Verification

Run from the repository root.

```sh
cargo test --manifest-path rust/tokenizer/Cargo.toml --all-features
```

On macOS, install Swift, a JDK, the Kotlin CLI and a desktop JNA 5.17 jar. The parity check generates UniFFI bindings, compares IDs, masks, spans and token counts against the legacy Swift and Kotlin implementations kept as test fixtures. It uses a small fixture and any existing local model vocabularies in `dist/benchmarks`.

```sh
JNA_JAR=/path/to/jna-5.17.0.jar rust/tokenizer/parity/check.sh
```

See [mobile builds](../mobile/README.md) for the default iOS and Android integration.
