# Retrieval and PII accuracy

See [all 15 rounds of local evidence verification](holdout/consistent/README.md), [the candidate recovery study](holdout/consistent/recovery.md), [local extractive reader and blind evaluations](holdout/extractive/README.md), [600-question evidence verification experiment](holdout/verification/README.md), [semantic QA checks](holdout/semantics/README.md) and [review of exposed fragments](holdout/reliability/README.md) for the current results. The [earlier model comparison](holdout/models/coverage.md) measures the tradeoff between balanced and high-recall masking.

The [runner](evaluate.py) measures the public Rust SDK through its [JSONL driver](../../rust/sdk/examples/parity.rs). It sends the original documents and questions through the SDK. Python reads the labels and scores the returned IDs and spans. No generated answers, network services or mocked predictions participate in scoring.

Earlier checks include the [English regression set](strict/README.md) and the [synthetic regression and evaluation reports](holdout/README.md) covering contradictory passages, simulated OCR errors, multilingual questions and masking.

For [learned sentence review and privacy detection](holdout/models/README.md), see the new independent evaluation, the training split and the replay commands. The PII figures on this page describe the original BERT and rule policies without the optional private-span model.

## SciFact results

These SciFact measurements predate the change to prefer sentence boundaries in hybrid indexes. Rebuilding an index can change the ranking.

On all 5,183 papers and 300 test claims, default hybrid search found a labeled paper in the first five passages for 216 claims. Lexical search did so for 143. Neural reranking raised the count to 219, but reduced first-position recall and mean reciprocal rank compared with default hybrid search.

| SDK mode      | Recall@1 | Recall@5 | Hit@5 | MRR@5 | Abstentions |
| ------------- | -------: | -------: | ----: | ----: | ----------: |
| Lexical       |    0.299 |    0.469 | 0.477 | 0.368 |     0 / 300 |
| Hybrid        |    0.568 |    0.693 | 0.720 | 0.642 |     5 / 300 |
| Cross-encoder |    0.526 |    0.704 | 0.730 | 0.617 |     5 / 300 |

For this corpus, start with default hybrid search when the first passage matters. The cross-encoder gained 1.17 percentage points in recall@5. Three more claims with a hit is a small difference, and the ordering reversed on the smaller index below. These scores measure evidence retrieval only.

## Reproduce

The scorer tests run offline with only Python's standard library. Run `python3 -m unittest discover -s benchmarks/accuracy` from the repository root.

For the full evaluation, use Python 3.11, curl and the Rust toolchain. The following commands target macOS arm64 with ONNX Runtime 1.20.1. On other platforms, point `ORT_DYLIB_PATH` at the matching native ONNX Runtime library.

```sh
python3.11 -m venv tmp/accuracy/venv
. tmp/accuracy/venv/bin/activate
python -m pip install duckdb==1.4.4 onnxruntime==1.20.1
export ORT_DYLIB_PATH="$(python -c 'from pathlib import Path; import onnxruntime as ort; print(Path(ort.__file__).parent / "capi/libonnxruntime.1.20.1.dylib")')"
cargo build --locked -j 2 --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features full --example parity
python -m unittest discover -s benchmarks/accuracy
python benchmarks/accuracy/evaluate.py fetch
python benchmarks/accuracy/evaluate.py run > tmp/accuracy/results.json
```

Only `fetch` downloads datasets and weights. Both `verify` and `run` check SHA-256 digests offline and fail on missing or changed assets. If an existing file fails verification, inspect it before moving it aside. The runner never replaces an existing mismatched file. Add `--suite pii`, `--suite retrieval` or `--suite prefix` to each command for a smaller run. The retrieval suite includes the prefix test. Progress goes to stderr. Allow time to embed all 5,183 papers on CPU.

All datasets and the temporary SQLite index stay under ignored `tmp/accuracy`. The two MiniLM directories default to `dist/parity/language/minilm` and `dist/parity/language/ms-marco`. Set `LI_MINILM`, `LI_RERANKER`, `LI_MODEL_ROOT` (parent of `bert-small-pii/latest`) or `PARITY` to reuse another installation. The default BERT root is `dist/benchmarks`.

## Missing-evidence stress test

With the first 1,024 papers indexed, 209 claims had no labeled source available. Hybrid and cross-encoder search each abstained on only 21 of those claims (10.0%). Lexical search returned a passage for every claim. A returned passage alone is weak evidence that the question has an answer. The labels are incomplete, so the remaining 188 hybrid responses cannot all be classified as errors.

| Mode          | Recall@5 on 91 claims with labels | MRR@5 | Abstentions with labels | Abstentions without labels |
| ------------- | --------------------------------: | ----: | ----------------------: | -------------------------: |
| Lexical       |                             0.694 | 0.576 |                  0 / 91 |                    0 / 209 |
| Hybrid        |                             0.857 | 0.789 |                  3 / 91 |                   21 / 209 |
| Cross-encoder |                             0.832 | 0.790 |                  3 / 91 |                   21 / 209 |

## Retrieval with an evidence cutoff

The [optional evidence cutoff](../../rust/retrieval/README.md#require-evidence-before-generation) uses the sign boundary of the MS MARCO cross-encoder logit, fixed at zero before evaluation. Run `python benchmarks/accuracy/evidence.py` after the setup and fetch steps. The [aggregate results](evidence.json) use the same checked corpus, indexes, query order and model settings as the original test. Both runs use all 300 claims.

| Measure | Reranking only | With cutoff |
| --- | ---: | ---: |
| 1,024 papers, abstained without a labeled source | 21/209 | 150/209 |
| 1,024 papers, abstained with a labeled source | 3/91 | 32/91 |
| 5,183 papers, abstained | 5/300 | 70/300 |
| 5,183 papers, hit among answered claims | 219/295 | 172/230 |
| 5,183 papers, recall@5 across all claims | 70.4% | 55.1% |

The cutoff is most useful when missing evidence is common and abstaining is acceptable. On the full corpus, the hit rate among answered queries changed little (74.2% to 74.8%) while 65 more claims went unanswered. The score does not establish that a generated answer is correct. Keep the cutoff optional and validate against the application's own distribution.

## Whole-value privacy audit

The [offline audit](audit_pii.py) measures enhanced protection on synthetic Nemotron-PII records. A value counts as hidden only if every annotated UTF-16 unit is masked. Even a single uncovered unit counts against the whole record. Each row below covers 1,000 distinct records.

### Unstructured prose

Each row compares the same input on the build before this round of work and a later build with additional context rules. The first row includes forms and other formats. The last four rows select narrative-like text without looking at the annotations. We used successive builds, so the rows should not be pooled as a single estimate.

| Sample and offset | Whole values hidden before | Whole values hidden after | Records with leaks | Exposed units | Unlabelled units masked |
| --- | ---: | ---: | ---: | ---: | ---: |
| Mixed 25,500 | [5,352/6,194](holdout/nemotron/before-25500.json) | [5,555/6,194](holdout/nemotron/enhanced-25500.json) | 510 → 417 | 8,635 → 6,427 | 4,138 → 4,425 |
| Short prose 8,000 | [5,694/6,517](holdout/nemotron/before-prose.json) | [5,984/6,517](holdout/nemotron/enhanced-prose.json) | 517 → 378 | 8,603 → 5,885 | 3,474 → 3,802 |
| Short prose 16,000 | [5,731/6,623](holdout/nemotron/before-prose-16000.json) | [6,017/6,623](holdout/nemotron/enhanced-prose-16000.json) | 514 → 398 | 9,049 → 6,281 | 3,408 → 3,918 |
| Long prose 2,000 | [6,381/7,925](holdout/nemotron/before-long-prose.json) | [6,792/7,925](holdout/nemotron/enhanced-long-prose.json) | 695 → 591 | 15,707 → 11,881 | 6,219 → 7,465 |
| Long prose 11,500 | [6,317/7,891](holdout/nemotron/before-long-prose-11500.json) | [6,703/7,891](holdout/nemotron/enhanced-long-prose-11500.json) | 686 → 593 | 16,935 → 13,155 | 7,227 → 8,208 |

We sorted by `uid` and text within each length range. Mixed and short records contain at most 500 characters. The longer check uses 501–900 characters. For prose we took the first 1,000 distinct texts within the next 7,000 rows with at least 25 words, two sentence endings and at most three lines. We excluded common markup and field delimiters. This heuristic can still include templated text.

We held back the longer sample at 11,500 until the last masking changes. Of 7,891 private values, 1,188 remained at least partly visible, including 249 of 323 occupations, 104 of 1,302 first names and 78 of 156 employment statuses. The detector masked an extra 981 unlabelled units. The earlier samples reflect previous builds. The [smaller conversation tests](holdout/README.md#paraphrases-and-unstructured-text) also track public phrases and messages with no labeled secrets. Unlabelled units in the table can include punctuation or personal information the dataset omitted.

**Review free text locally before sharing it.** A high percentage of covered characters can still leave identifying information in hundreds of records. Use the command below to check the current build on the last sample.

### Earlier mixed samples

These snapshots compare the builds from the earlier [privacy review](holdout/README.md#what-the-independent-tests-showed). The last three columns show the change from that review's baseline.

| Row offset | Earlier whole values hidden | Updated whole values hidden | Records with exposed text | Unlabelled units masked | Annotated text covered |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 5,000 | [4,666/6,150](holdout/nemotron/before-5000.json) | [5,383/6,150](holdout/nemotron/enhanced-5000.json) | 733 → 475 | 2,535 → 4,403 | 79.78% → 89.34% |
| 15,000 | [4,813/6,333](holdout/nemotron/before-15000.json) | [5,548/6,333](holdout/nemotron/enhanced-15000.json) | 752 → 472 | 3,363 → 5,774 | 78.75% → 88.76% |
| 23,000 | [4,610/6,118](holdout/nemotron/before-23000.json) | [5,360/6,118](holdout/nemotron/enhanced-23000.json) | 747 → 480 | 2,643 → 5,026 | 78.93% → 89.04% |

We used the first two samples during development. We held back the last sample until after the [independent privacy confirmation](holdout/README.md#what-the-independent-tests-showed) and its two fixes. On that last sample, **758 values remained at least partially exposed across 480 records**. The updated detector also masked more unlabelled text. Some of this may be punctuation or unannotated personal data.

For example, the last sample contained 271 birth dates and 191 phone numbers. The updated detector covered every one of those values. It covered 43/56 PINs, 784/824 first names and 35/170 occupations. The linked reports break results down by label, including names, credentials, occupation, education and other personal attributes in prose. Coverage ignores the classification of each detected range. Use [explicit fields and terms](../../sdks/DOCUMENTS.md#mask-fields-by-label) for known formats and inspect the output before sharing it. These measurements cannot establish safe unattended redaction.

We ran the [PII protocol](#pii-protocol) with the pinned BERT Small model, threshold 0.5, DuckDB 1.4.4 and ONNX Runtime 1.24.4 on macOS arm64. The offset applies after filtering and sorting. With cached files and the driver from [Reproduce](#reproduce), run the following from the repository root. Set `PII_DATA` if the directory containing `pii.parquet` differs from `tmp/accuracy`. The check runs offline and emits only aggregate counts.

```sh
python3 benchmarks/accuracy/audit_pii.py --long-prose --offset 11500 --check benchmarks/accuracy/holdout/nemotron/enhanced-long-prose-11500.json
```

## Measured PII accuracy

On 1,000 short synthetic records, the SDK correctly classified and located 825 of 1,128 spans in comparable classes. It returned 556 additional predictions in these classes that did not match exactly. Phone numbers had an exact F1 of 0.825. URLs were the weakest category at 0.114.

| Metric                                    | Precision | Recall |    F1 |
| ----------------------------------------- | --------: | -----: | ----: |
| Exact spans across 11 mapped SDK labels   |     0.597 |  0.731 | 0.658 |
| UTF-16 units across all 6,263 annotations |     0.957 |  0.681 | 0.796 |

Masking every returned range would still leave 24,584 of 76,981 annotated UTF-16 units exposed. Test the specific identifiers and formats in your workflow before relying on this detector.

### Enhanced masking

The [PII comparison](protection.json) ran the standard and enhanced detectors at the same model threshold of 0.5. It uses the original 1,000 synthetic Nemotron-PII records and the next 1,000 in the same filtered order. We inspected results while refining the rules, so these are development measurements. These historical counts predate the additional OCR and multilingual field rules. To measure the current build after the fetch step, run `python benchmarks/accuracy/protection.py`.

| Sample | Detector | Exact typed F1 | Masking precision | Annotated text covered | Exposed UTF-16 units |
| --- | --- | ---: | ---: | ---: | ---: |
| First 1,000 | Standard | 65.8% | 95.72% | 68.06% | 24,584 / 76,981 |
| First 1,000 | Enhanced | 79.3% | 95.75% | 79.86% | 15,505 / 76,981 |
| Next 1,000 | Standard | 64.7% | 96.20% | 66.21% | 25,957 / 76,829 |
| Next 1,000 | Enhanced | 78.6% | 96.26% | 80.08% | 15,303 / 76,829 |

The enhanced rows were rerun with ONNX Runtime 1.32.0. Compared with the previous enhanced rules, the new labeled fields covered 2,619 more annotated UTF-16 units across these samples and masked 334 more unannotated units. Exact F1 counts the 11 mapped labels. Masking measures all annotated UTF-16 units regardless of type. Enhanced masking still left about 20% of annotated text exposed on each sample. On the first sample, URL F1 rose from 11.4% to 94.5%. More false positives reduced phone F1 from 82.5% to 70.2% and password F1 from 53.3% to 45.2%. In particular, unlabeled digit strings can resemble phone numbers, and the password rule also protects PINs and API keys. Review both missed values and unnecessary masking on representative data.

[Text redaction](../../sdks/DOCUMENTS.md#protect-a-text-string) with `pii.redact` uses enhanced protection by default. Existing `pii` and document redaction requests opt in with `"piiProtection":"enhanced"`. File requests also require `"redactPII":true`. For a separate local check of birth date masking and business date retention on synthetic forms, see [contract date review](../../sdks/DOCUMENTS.md#review-contract-dates).

## Reference environment

The [aggregate results](results.json) use the debug SDK driver, CPU acceleration, macOS 26.6.1 arm64, ONNX Runtime 1.20.1 and DuckDB 1.4.4. Indexing and full-corpus queries use two ONNX threads. PII and prefix queries use one. The driver accepts one JSON request per line and exits on an SDK error. The runner aborts if the SDK returns an unexpected result shape, if any cross-encoder result lacks a logit, or if the judgment counts change.

## Retrieval protocol

Use every positive judgment in the BEIR SciFact test split, 339 query–paper pairs for 300 claims. Index the title, a newline and the full abstract in string ID order with `rag.index`, MiniLM embeddings and a 240-character chunk limit. Run `rag.answer` without a chat model, requesting five passages on the same database per mode.

| Mode          | Scoring and cutoff                                                                                            |
| ------------- | ------------------------------------------------------------------------------------------------------------- |
| Lexical       | SDK term-frequency cosine with its default zero cutoff                                                        |
| Hybrid        | FTS5 BM25 and MiniLM cosine, reciprocal rank fusion, default heuristic reranking and 0.45 relevance cutoff    |
| Cross-encoder | Hybrid fusion with the 0.45 cutoff and local MS MARCO MiniLM L6 pair scoring over up to 20 surviving passages |

This compares end-to-end SDK settings. The candidate depths, filters and ranking methods differ. A change in quality cannot be attributed solely to the neural scorer.

Recall@k is the fraction of all indexed relevant **papers** found among the first k **passages**, averaged across queries with indexed labels. Duplicate passages consume ranks and cannot earn duplicate credit. Hit@5 counts queries with at least one match. MRR@5 averages the reciprocal rank of the first matching passage, with zero for misses. These passage budgets differ from a BEIR document-ranking leaderboard.

The prefix experiment indexes only the first 1,024 IDs in string order. Of 300 claims, 91 retain at least one labeled paper and 209 lose all labeled papers. For the latter, count how often `rag.answer` returns `no_match`. This is a stress test of missing labeled evidence. SciFact does not exhaustively label every paper and some unlabeled results may be useful. In the full index every claim has an indexed positive, so no true-negative rate can be inferred.

## PII protocol

Use the first 1,000 NVIDIA Nemotron-PII synthetic test records of at most 500 Unicode code points ordered by `uid`, then `text`. The length restriction keeps requests within the BERT input budget without truncation. Run `pii` on each whole record with confidence threshold 0.5. Validate the supplied text spans case-insensitively and convert code-point offsets to the SDK's half-open UTF-16 offsets.

- **Exact typed spans** require both boundaries and the label to match. The [mapping](evaluate.py) aligns age, coordinates, credit/debit cards, email, IPv4 and IPv6, license plates, MAC addresses, passwords, phone numbers, SSNs and URLs with 11 SDK labels. Unmapped labels on both sides are excluded from this metric. All predictions in mapped classes are counted, including predictions overlapping an unmapped annotation.
- **All-type masking** compares the union of every predicted range to the union of all annotated ranges, irrespective of label. A partial match earns credit only for the UTF-16 units it covers. This shows how much annotated content remains exposed even for categories outside the SDK taxonomy.

Precision, recall and F1 use pooled counts across documents. Null means the denominator was zero. Short synthetic records cannot establish production privacy or performance on longer inputs.

## Sources and terms

- [SciFact by Wadden et al.](https://github.com/allenai/scifact) via [BEIR corpus and queries](https://huggingface.co/datasets/BeIR/scifact/tree/b3b5335604bf5ee3c4447671af975ea25143d4f5) and [test judgments](https://huggingface.co/datasets/BeIR/scifact-qrels/tree/2938d17dc3b09882fdb8c12bbbe2e2dc0e75a029). The BEIR cards list CC BY-SA 4.0. The [original license](https://github.com/allenai/scifact/blob/master/LICENSE.md) identifies CC BY 4.0 claims and annotations and ODC-By 1.0 Semantic Scholar S2ORC abstracts.
- [NVIDIA Nemotron-PII](https://huggingface.co/datasets/nvidia/Nemotron-PII/tree/b70ffaf5ff39e079776134c5bf4381f00a9fd1ed), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The selection and label mapping above are specific to this benchmark.
- Models are [all-MiniLM-L6-v2](https://huggingface.co/Xenova/all-MiniLM-L6-v2/tree/751bff37182d3f1213fa05d7196b954e230abad9), [MS MARCO MiniLM L6 v2](https://huggingface.co/Xenova/ms-marco-MiniLM-L-6-v2/tree/a09144355adeed5f58c8ed011d209bf8ee5a1fec) and [Gravitee BERT Small PII](../../sdks/models/CDN-LICENSES.md). The downloader pins the dataset and MiniLM revisions and checks the BERT files against the [repository manifest](../../sdks/models/bert.sha256).

Only aggregate scores are stored here. The repository does not include the source records, weights, generated SQLite files or individual predictions.
