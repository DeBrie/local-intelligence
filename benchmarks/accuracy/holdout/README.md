# Strict answers and privacy evaluation

## What the independent tests showed

On the last [60 new questions](round-g/documents.json), strict mode returned **18 correct quotes from 36 answerable questions**. It declined all 24 unsupported requests. It handled 11 of 12 straightforward questions, 4 of 6 with simulated OCR noise and 3 of 6 multilingual questions. It declined all 12 free paraphrases. See the [first run](round-g/first-pass.json) for every decision that differed from the labels.

The separate [privacy confirmation](confirmation/masking.json) contains 50 records with 52 private values, 91 public fields and 15 records free of private data. Enhanced protection fully masked [50/52 on the first run](confirmation/first-pass.json), up from [39/52](confirmation/before.json). It preserved 71/91 public fields and altered 5/15 controls. The two misses involved an identifier separated from its label and a date in a correction request. After addressing these cases the [regression run](confirmation/results.json) covered 52/52 and preserved 71/91. Only the first run measures the blind result for that build.

These are synthetic examples. Each new set came from a different agent working from the scoring format without access to previous examples, outcomes or implementation. No external human reviewers or customer documents were involved. No model was trained on the examples. Cases A through G informed subsequent changes to the answer filter or the masking rules. The final document run used G before its labels were reviewed. The privacy confirmation followed G. Its two misses informed the latest masking fixes. We held back another [1,000 records](../README.md#whole-value-privacy-audit) until those fixes were frozen. We simulated OCR errors by altering the input text. These checks do not measure camera performance.

## Use retrieval to review indirect questions

When strict mode declines a question, the user can still inspect relevant passages using a separate [hybrid retrieval](../../../rust/retrieval/README.md#hybrid-search-with-the-sdk) request against an index built with the same embedding model. Use the result as a search hit. Keep the original abstention and do not treat search hits as verified answers.

| Free paraphrases | Correct passage ranked first | In first three | Unsupported queries that also returned a passage |
| --- | ---: | ---: | ---: |
| [F](round-f/retrieval.json) | 8/10 | 9/10 | 8/8 |
| [G](round-g/retrieval.json) | 11/12 | 11/12 | 6/6 |

The [passage check](../review_passages.py) uses MiniLM and the MS MARCO cross-encoder with a minimum similarity of zero. It checks the document, page and presence of the exact gold sentence. On F, two unsupported queries had a nonnegative top logit while all eight correct first hits had negative logits. Ranking alone cannot establish that a passage answers a question.

## First runs and subsequent regression results

Each row links to a new set of questions and a separate masking file. Each directory also contains a `before.json` baseline for the starting SDK, `first-pass.json` for the build frozen before reviewing those examples, and `results.json` for the current regression. The first-pass columns describe **different builds**. Changes informed by one set were eligible for the next. Reports for A through D predate the separate business option.

| Inputs | First correct answers | First correct abstentions | First whole private values masked, enhanced | Current correct answers | Current correct abstentions | Current whole values masked, enhanced |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [A](round-a/documents.json) · [masks](round-a/masking.json) · [first](round-a/first-pass.json) · [current](round-a/results.json) | 8/32 | 24/24 | 36/46 | 32/32 | 24/24 | 46/46 |
| [B](round-b/documents.json) · [masks](round-b/masking.json) · [first](round-b/first-pass.json) · [current](round-b/results.json) | 18/30 | 20/20 | 36/41 | 30/30 | 20/20 | 41/41 |
| [C](round-c/documents.json) · [masks](round-c/masking.json) · [first](round-c/first-pass.json) · [current](round-c/results.json) | 15/30 | 24/24 | 43/47 | 29/30 | 24/24 | 47/47 |
| [D](round-d/documents.json) · [masks](round-d/masking.json) · [first](round-d/first-pass.json) · [current](round-d/results.json) | 14/42 | 35/35 | 44/56 | 37/42 | 35/35 | 56/56 |
| [E](round-e/documents.json) · [masks](round-e/masking.json) · [first](round-e/first-pass.json) · [current](round-e/results.json) | 20/49 | 40/40 | 48/52 | 28/49 | 40/40 | 52/52 |
| [F](round-f/documents.json) · [masks](round-f/masking.json) · [first](round-f/first-pass.json) · [current](round-f/results.json) | 20/40 | 29/32 | 41/44 | 29/40 | 32/32 | 44/44 |
| [G](round-g/documents.json) · [masks](round-g/masking.json) · [first](round-g/first-pass.json) · [current](round-g/results.json) | 18/36 | 24/24 | 46/54 | 18/36 | 24/24 | 54/54 |

On F, the first three unsupported answers quoted placeholders such as `[REMOVED]` or a translated mask. The current build checks withheld values before quoting or extracting fields. It still skips a corrupted date and many indirect questions. Reindex existing documents for the new term matching and chunk boundary checks.

### Earlier examples

The original [development](development/results.json), [evaluation](evaluation/results.json), [independent](independent/results.json) and [English strict](../strict/results.json) sets are now also regression tests. The earlier independent set improved from [3/18](independent/before.json) to 16/18. Two questions requiring translation remain unanswered. The first [development baseline](development/baseline.json) and [historical evaluation](evaluation/historical.json) remain available.

Across all 588 regression questions, including the English strict set, the initial build returned 94 correct answers and two unsupported answers. The current build returned 265/324 correct answers and abstained on all 264 unsupported questions. Every returned quote matched the labeled text, document, page and chunk. These pooled scores include known failures used in development. They do not estimate performance on fresh questions.

## Privacy tradeoffs

These results pool the 390 development and regression records, excluding the separate confirmation and the [larger labeled dataset](../README.md#whole-value-privacy-audit).

| Policy | Whole private values covered | Public values intact | Secret-free controls altered |
| --- | ---: | ---: | ---: |
| Standard | 129/402 | 423/531 | 46/126 |
| Earlier enhanced | 285/402 | 420/531 | 48/126 |
| Enhanced | 402/402 | 411/531 | 50/126 |
| Contract | 402/402 | 414/531 | 50/126 |
| Business | 402/402 | 453/531 | 39/126 |

Enhanced protection adds masks to model detections. It can cover additional private data at the cost of masking ordinary text. The [contract and business presets](../../../sdks/DOCUMENTS.md#review-contract-dates) selectively retain certain dates and business terms for review. Personal data can still appear under misleading labels. All presets support explicit fields and literal terms. Inspect both omissions and unnecessary masking before sharing any output.

## How the checks work

Each question group uses a temporary SQLite database. The [strict scorer](../strict/README.md#scoring-and-limits) uses lexical retrieval without a chat model. It requires numbered quotes, exact evidence and page-relative provenance. Unanswerable questions include missing evidence, conflicting passages with no authoritative version and corrupt values that would require guessing. A correct abstention has a null answer and no sources. Tests reject unsupported quotes even if someone replaces a snapshot.

The [masking scorer](../holdout_review.py) calls `pii` and `pii.redact` with the same policy and threshold of 0.5. It verifies the returned replacements against the union of overlapping spans and rejects invalid UTF-16 boundaries. One uncovered unit counts as a missed private value. Any overlap loses a public field. Reports list one-based row numbers within groups. Sensitive-value coverage does not measure entity classification. Unlabelled text can contain punctuation and private data omitted by an annotator.

## Reproduce

Run from the repository root with Python 3.11+, cached Cargo dependencies and the [SDK driver](../README.md#reproduce). The model checks use the pinned BERT Small PII files under `dist/benchmarks/bert-small-pii/latest` or a local directory selected with `LI_MODEL_ROOT`. The measurement used macOS arm64, ONNX Runtime 1.24.4, one CPU inference thread per driver and the debug build. The document-only commands require no models.

```sh
cargo build --offline --locked --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features full --example parity
python3 -m unittest discover -s benchmarks/accuracy
python3 -m unittest discover -s benchmarks/accuracy/strict
python3 benchmarks/accuracy/strict/strict_qa.py --check
python3 benchmarks/accuracy/holdout_review.py --suite all --documents-only --check
export ORT_DYLIB_PATH=/opt/homebrew/lib/libonnxruntime.dylib
python3 benchmarks/accuracy/holdout_review.py --suite all --check
```

Use `--suite confirmation` for just the last privacy check. For the optional passage experiment set `LI_MINILM` and `LI_RERANKER` to the two [local model directories](../../../rust/retrieval/README.md#hybrid-search-with-the-sdk) and run `python3 benchmarks/accuracy/review_passages.py --suite round-g --check` or use `round-f`. All checks run offline and leave snapshots unchanged.
