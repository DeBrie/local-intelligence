# Strict answers and privacy evaluation

See the [new strict answer evaluation](semantics/README.md) for blind results and the [privacy review](reliability/README.md) for changes in public masking. The [learned-model evaluation](models/README.md) compares strict answers, sentence recommendations and entity sensitivity on additional independent sets. The earlier results below describe strict mode, passage search and masking without the new models. Some earlier examples now contribute to model training.

## Paraphrases and unstructured text

Agents wrote the following synthetic examples independently of the implementation. Each suite pairs questions with a separate set of messages for the privacy check. The reports include missed answers and partially masked values. First runs used successive builds. The first four suites informed changes. The final question set was held back for the first run. Subsequent changes used all five sets as regression examples.

### Answers and review highlights

Strict mode checks for explicit support before quoting a sentence. The [separate review option](../../../rust/retrieval/README.md#review-a-paraphrase-after-an-abstention) uses local MiniLM and MS MARCO models. For each hit the scorer verifies the original page, a literal excerpt and UTF-16 offsets. A correct highlight has to match the full labeled sentence, document and page. The passage columns only require that the hit contains that sentence.

| Questions | First strict quotes | Current strict quotes | Unsupported declined | Exact first highlight | Correct first passage | Correct passage in top three |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [Indirect](indirect/documents.json) | [0/32](indirect/first-pass.json) | [1/32](indirect/results.json) | 28/28 | [19/32](indirect/retrieval.json) | 26/32 | 30/32 |
| [Conversational](conversational/documents.json) | [1/36](conversational/first-pass.json) | [11/36](conversational/results.json) | 28/28 | [32/36](conversational/retrieval.json) | 35/36 | 36/36 |
| [Narrative](narrative/documents.json) | [1/40](narrative/first-pass.json) | [8/40](narrative/results.json) | 30/30 | [37/40](narrative/retrieval.json) | 40/40 | 40/40 |
| [Everyday and indirect](qa-confirmation/documents.json) | [8/40](qa-confirmation/first-pass.json) | [19/40](qa-confirmation/results.json) | 32/32 | [40/40](qa-confirmation/retrieval.json) | 40/40 | 40/40 |
| [Final questions](sealed/documents.json) | [1/24](sealed/first-pass.json) | [7/24](sealed/results.json) | 18/18 | [16/24](sealed/retrieval.json) | 22/24 | 23/24 |

The strict filter recognizes more ways to ask about schedules, obligations, fees and deadlines. It checks the subject, action and scope of the claim. It still misses most freely worded questions. On the last set it declined 17 supported questions and every unsupported question. No unsupported quote passed the checks across these five sets.

Across all five sets strict mode returned 46/172 correct answers, up from 10/172 before changes. Search found the correct passage in the first three hits for 169/172 questions and highlighted the exact sentence first for 144/172. Review also returned hits for **all 136 unsupported questions**. On the last set 14 of 18 unsupported questions even had a nonnegative top passage score. Display the passage with its surrounding context. Keep the abstention visible and require someone to check the requested detail. Reindex older hybrid sources to use the sentence boundaries evaluated here.

### Enhanced masking in conversations

| Messages | Before changes | First whole values masked | Current whole values masked | Public values intact | Controls altered |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Indirect](indirect/masking.json) | [28/40](indirect/before.json) | [29/40](indirect/first-pass.json) | [40/40](indirect/results.json) | 68/74 | 4/15 |
| [Conversational](conversational/masking.json) | [24/45](conversational/before.json) | [30/45](conversational/first-pass.json) | [45/45](conversational/results.json) | 74/84 | 2/20 |
| [Narrative](narrative/masking.json) | [27/44](narrative/before.json) | [33/44](narrative/first-pass.json) | [44/44](narrative/results.json) | 60/60 | 1/20 |
| [Everyday and indirect](qa-confirmation/masking.json) | [28/47](qa-confirmation/before.json) | [38/47](qa-confirmation/first-pass.json) | [47/47](qa-confirmation/results.json) | 130/137 | 5/20 |
| [Final questions](sealed/masking.json) | [23/39](sealed/before.json) | [24/39](sealed/first-pass.json) | [39/39](sealed/results.json) | 58/62 | 3/10 |

A different agent wrote [40 additional messages](check-notes/masking.json) after the previous five sets. This final check improved from [16/37 private values masked](check-notes/before.json) to [20/37](check-notes/first-pass.json). The detector preserved 80/89 public phrases and altered 6/10 messages with no labeled secrets. Seventeen messages still exposed sensitive text, including workplace affiliations, amounts, credentials and health details. We kept these messages out of further rule development. The [replay](check-notes/results.json) is separate from the five sets above.

The detector looks for personal context around addresses, work, health and financial disclosures. A code may follow its label in a second sentence when there is a direct reference back to it. All five sets are now masking regression examples. The [larger prose checks](../README.md#unstructured-prose) show why even high coverage on short examples does not establish safe automatic redaction. Review the original alongside the masked copy locally before sharing.

## What the independent tests showed

On the earlier [60 questions in G](round-g/documents.json), strict mode returned **18 correct quotes from 36 answerable questions**. It declined all 24 unsupported requests. It handled 11 of 12 straightforward questions, 4 of 6 with simulated OCR noise and 3 of 6 multilingual questions. It declined all 12 free paraphrases. See the [first run](round-g/first-pass.json) for every decision that differed from the labels.

The separate [privacy confirmation](confirmation/masking.json) contains 50 records with 52 private values, 91 public fields and 15 records free of private data. Enhanced protection fully masked [50/52 on the first run](confirmation/first-pass.json), up from [39/52](confirmation/before.json). It preserved 71/91 public fields and altered 5/15 controls. The two misses involved an identifier separated from its label and a date in a correction request. After addressing these cases the [regression run](confirmation/results.json) covered 52/52 and preserved 71/91. Only the first run measures the blind result for that build.

These are synthetic examples. Independent agents wrote the examples from a scoring format. They did not inspect the implementation or prior results. No external human reviewers or customer documents were involved. No model was trained on the examples. Cases A through G informed subsequent changes to the answer filter or the masking rules. The first document run on G took place before its labels were reviewed. The privacy confirmation followed G. Its two misses informed the next masking fixes. We held back another [1,000 records](../README.md#whole-value-privacy-audit) until those fixes were frozen. We simulated OCR errors by altering the input text. These checks do not measure camera performance.

## Forms with known labels

Two agents independently prepared multilingual forms with a single field per line. The [form check](../form_review.py) compares enhanced masking alone with the same policy plus `redactFields`. We supplied the private labels, never the secret values. On each original page `document.fields` found all requested public fields. The scorer checked every returned value, full line, page and UTF-16 range again after masking.

| Forms | First automatic | First configured | Automatic after fixes | Public values preserved | Public fields cited after masking |
| --- | ---: | ---: | ---: | ---: | ---: |
| [20 development forms](forms/forms.json) | [12/39](forms/first-pass.json) | 39/39 | [39/39](forms/results.json) | 29/40 | 26/40 |
| [24 fresh forms](forms-check/forms.json) | [45/48](forms-check/first-pass.json) | 48/48 | [48/48](forms-check/results.json) | 35/48 | 33/48 |

The first set exposed gaps in automatic recognition of non-English labels. We added exact localized labels before evaluating the second set. Its first run missed an emergency contact and two postal addresses. Both sets are now regression tests. The later label changes did not match any rows in the separate 1,000-record audit at offset 23,000.

On both sets, configured labels covered every private field on the first pass. Both policies also obscured some public values and labels. A missing label prevents citation even if the value is visible. For a known form, [configure private labels](../../../sdks/DOCUMENTS.md#mask-fields-by-label) and check for missing or masked required fields before accepting a result. This assumes the labels and line breaks survive import. Free text, OCR damage and swapped labels require separate review.

## Use retrieval to review indirect questions

When strict mode declines a question, the user can still inspect relevant passages using a separate [hybrid retrieval](../../../rust/retrieval/README.md#hybrid-search-with-the-sdk) request against an index built with the same embedding model. Use the result as a search hit. Keep the original abstention and do not treat search hits as verified answers.

| Free paraphrases | Correct passage ranked first | In first three | Unsupported queries that also returned a passage |
| --- | ---: | ---: | ---: |
| [F](round-f/retrieval.json) | 9/10 | 10/10 | 8/8 |
| [G](round-g/retrieval.json) | 11/12 | 11/12 | 6/6 |

The [passage check](../review_passages.py) uses MiniLM and the MS MARCO cross-encoder with a minimum similarity of zero. It checks the document, page and presence of the exact gold sentence. On F, three unsupported queries had a nonnegative top logit. Only one of nine correct first hits had a nonnegative logit. Ranking alone cannot establish that a passage answers a question.

## First runs and subsequent regression results

Each row links to a new set of questions and a separate masking file. Each directory also contains a `before.json` baseline for the starting SDK, `first-pass.json` for the build frozen before reviewing those examples, and `results.json` for the current regression. The first-pass columns describe **different builds**. Changes informed by one set were eligible for the next. Reports for A through D predate the separate business option.

| Inputs | First correct answers | First correct abstentions | First whole private values masked, enhanced | Current correct answers | Current correct abstentions | Current whole values masked, enhanced |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [A](round-a/documents.json) · [masks](round-a/masking.json) · [first](round-a/first-pass.json) · [current](round-a/results.json) | 8/32 | 24/24 | 36/46 | 32/32 | 24/24 | 46/46 |
| [B](round-b/documents.json) · [masks](round-b/masking.json) · [first](round-b/first-pass.json) · [current](round-b/results.json) | 18/30 | 20/20 | 36/41 | 30/30 | 20/20 | 41/41 |
| [C](round-c/documents.json) · [masks](round-c/masking.json) · [first](round-c/first-pass.json) · [current](round-c/results.json) | 15/30 | 24/24 | 43/47 | 29/30 | 24/24 | 47/47 |
| [D](round-d/documents.json) · [masks](round-d/masking.json) · [first](round-d/first-pass.json) · [current](round-d/results.json) | 14/42 | 35/35 | 44/56 | 37/42 | 35/35 | 56/56 |
| [E](round-e/documents.json) · [masks](round-e/masking.json) · [first](round-e/first-pass.json) · [current](round-e/results.json) | 20/49 | 40/40 | 48/52 | 40/49 | 40/40 | 52/52 |
| [F](round-f/documents.json) · [masks](round-f/masking.json) · [first](round-f/first-pass.json) · [current](round-f/results.json) | 20/40 | 29/32 | 41/44 | 29/40 | 32/32 | 44/44 |
| [G](round-g/documents.json) · [masks](round-g/masking.json) · [first](round-g/first-pass.json) · [current](round-g/results.json) | 18/36 | 24/24 | 46/54 | 25/36 | 24/24 | 54/54 |

On F, the first three unsupported answers quoted placeholders such as `[REMOVED]` or a translated mask. The current build checks withheld values before quoting or extracting fields. It still skips a corrupted date and many indirect questions. Reindex existing documents for the new term matching and chunk boundary checks.

### Earlier examples

The original [development](development/results.json), [evaluation](evaluation/results.json), [independent](independent/results.json) and [English strict](../strict/results.json) sets are now also regression tests. The earlier independent set improved from [3/18](independent/before.json) to 16/18. Two questions requiring translation remain unanswered. The first [development baseline](development/baseline.json) and [historical evaluation](evaluation/historical.json) remain available.

Across the earlier 588 regression questions, including the English strict set, the initial build returned 94 correct answers and two unsupported answers. The current build returned 284/324 correct answers and abstained on all 264 unsupported questions. Every returned quote matched the labeled text, document, page and chunk. These pooled scores include known failures used in development. They do not estimate performance on fresh questions.

## Privacy tradeoffs

These results pool the 390 development and regression records, excluding both privacy-only checks, the five newer suites above and the [larger labeled dataset](../README.md#whole-value-privacy-audit).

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
python3 benchmarks/accuracy/form_review.py --suite forms --check
python3 benchmarks/accuracy/form_review.py --suite forms-check --check
```

Use `holdout_review.py --suite confirmation` for the earlier 50-record privacy check and `--suite check-notes` for the final independent messages. For the optional passage experiment set `LI_MINILM` and `LI_RERANKER` to the two [local model directories](../../../rust/retrieval/README.md#hybrid-search-with-the-sdk) and run `python3 benchmarks/accuracy/review_passages.py --suite round-g --check` or use `round-f`. Choose `--suite sealed` to verify the latest sentence highlights and source offsets. All checks run offline and leave snapshots unchanged.
