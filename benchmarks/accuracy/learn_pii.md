# Local privacy span model

The SDK can supplement its existing BERT detector with a linear-chain conditional random field (CRF). It uses the neighboring words, capitalization, punctuation, character patterns and spacing to locate private text. This is a two-state model for sensitive and ordinary text. It cannot reliably classify the type of personal information.

## Prepare the model offline

Use Python 3.11 or later, DuckDB 1.4.4, Rust and the local `pii.parquet` file pinned by the [accuracy runner](README.md#reproduce). From the repository root, run this command.

```sh
python3 benchmarks/accuracy/learn_pii.py
```

By default the trainer reads `tmp/accuracy/pii.parquet`. Set `PII_DATA` to the directory containing the cached file, or pass `--data /path/to/pii.parquet`. The trainer checks the SHA-256 digest and does not download anything. It requires no GPU, BERT weights or Python ML framework.

The default output is `tmp/learn-pii/model.bin`, in the ignored local workspace. To change the destination use `--output /path/to/model.bin`. Successful training replaces an existing file at the requested output path. Keep the derived model local. Review the [dataset terms](README.md#sources-and-terms) before distributing derived artifacts.

## Use it in the SDK

Set `piiEntityModelPath` to the local binary file on a [PII request](../../sdks/DOCUMENTS.md). Continue supplying the installed BERT directory through `modelRoot`.

```json
{
  "op": "pii.redact",
  "text": "I work as a librarian. The reading room needs more chairs.",
  "modelRoot": "./dist/benchmarks",
  "piiProtection": "enhanced",
  "piiEntityModelPath": "./tmp/learn-pii/model.bin"
}
```

The CRF adds spans to the existing detections. The default `piiEntityMode` is `balanced`. It uses a token threshold of 0.4. To prioritize coverage, pass `"piiEntityMode": "highRecall"` alongside `piiEntityModelPath`. The threshold then starts at 0.1. If the same 512-token window contains two separate runs of tokens at or above 0.4, the threshold falls to 0.01 for that window. This heuristic can hide unrelated public words, especially in dense documents. The mode belongs to the request and does not change the cached weights or the BERT confidence filter. See the [coverage and spillover results](holdout/models/coverage.md). The SDK can leave structural prefixes such as “Staff ID” visible while masking the identifier. It also filters weak isolated predictions on explicit field labels. These filters apply only to the CRF. Other detectors and explicit redaction settings can still mask the same text. See the [follow-up audit](holdout/reliability/README.md). Each CRF region receives the lowest sensitive-token probability before any prefix trimming. This score is uncalibrated. The SDK can merge overlapping detections from different sources. An empty result does not establish that a document is safe to share.

The SDK keeps one cached table of signed 8-bit weights. A version header and trailing SHA-256 checksum detect accidental format or content damage. Load only trusted, app-controlled files. The checksum is stored alongside the data and cannot authenticate a file's origin. The model reads windows of 512 tokens, so contextual clues across a window boundary can be missed. It can also obscure public dates, place names and organizations, or leave sensitive phrases partially visible. Review the original and redacted text locally.

## How the model was developed

The [Python loader](learn_pii.py) uses synthetic Nemotron-PII examples from an upstream test shard. We reserved different subsets for training and evaluation in this project. These results cannot be reported as scores on the untouched upstream benchmark.

| Character count | Ordered by UID and text | Use |
| --- | --- | --- |
| Up to 500 | All rows | Excluded from training |
| 501–900 | First 19,000 rows | Excluded from training |
| 501–900 | Remaining rows | Training and validation pool |
| 901–2,000 | First 12,000 rows | Training and validation pool |
| 901–2,000 | Remaining rows | Excluded from training |
| Above 2,000 | All rows | Excluded from training |

The loader deduplicates texts and verifies the annotated character ranges, then converts them to UTF-8 byte ranges. A deterministic split by source UID assigned 26,024 records to training and 1,313 to development. The [trainer](learn_pii.rs) fits four epochs using sparse AdaGrad. It shares the [feature extraction and forward-backward algorithm](../../rust/sdk/src/pii/learned/sequence.rs) with the SDK. It quantizes the final weights at 16 steps per unit.

The default fit also includes 310 older synthetic messages. We repeat them five times to give conversational examples more weight. The exact list is fixed in `learn_pii.py`. Use `--corpus-only` to reproduce the first variant. The [independent checks](holdout/models/README.md) compare both variants.

On the development partition, the final quantized model alone achieved 97.57% token precision and 97.18% token recall at the selected threshold. It marked every overlapping token in 11,060 of 11,522 annotations. These are development diagnostics with full-record context. They do not measure exact redaction, intervening whitespace or performance on independent customer documents. Different records in the same synthetic corpus can share vocabulary, templates and names. Use independent examples and [whole-value scoring](README.md#whole-value-privacy-audit) to assess masking in actual SDK calls.

On macOS arm64 with Rust 1.92.0 and DuckDB 1.4.4, two local fits produced the same 4,194,344-byte file with SHA-256 `533314186a714345b8b8c7d60ee8fc5be1e15c4d04a458c2eda9753bd24f579c`. Toolchain and floating-point differences can affect the fitted weights on other platforms.
