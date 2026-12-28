# Strict answers and private values

All examples are synthetic. The comparison uses the local Rust SDK before and after the changes, the same model weights and CPU inference. Independent authors created the [questions](#strict-answers) and [messages](#messages) without seeing the implementation. The tests measure English. They cannot establish reliability for real customer data, different languages or other model weights.

## Strict answers

The strict matcher now checks who did what, where and when before returning a sentence. A request to perform an action does not establish that it happened. A deadline cannot fill a location slot. Search highlights and reviewer recommendations never count as answers.

| Set | Correct before | Correct after | Unsupported declined after |
| --- | ---: | ---: | ---: |
| [Earlier strict, paraphrase and model regressions](../README.md) | 369/820 | 393/820 | 724/724 |
| [Everyday](everyday/documents.json) | 0/40 | 5/40 | 40/40 |
| [Workplace](workplace/documents.json) | 4/40 | 11/40 | 40/40 |
| [Situations](situations/documents.json) | 2/40 | 12/40 | 40/40 |
| [Blind questions](questions-blind/documents.json) | 4/60 | 8/60 | 60/60 |
| [Blind contrasts](contrast/documents.json) | 1/15 | 5/15 | 45/45 |
| **Total** | **380/1,015** | **434/1,015** | **949/949** |

Every returned quote matched the document, page and exact supporting sentence. None of the original correct answers was lost. See the [baseline](baseline-documents.json) and [current report](documents.json) for the five new sets. The three diagnostic sets informed development, including the Situations set after an initial run showed no gain. The last two sets were withheld from the implementation work. Their first blind evaluation yielded 7 exact answers out of 75, up from 5. They are now regression examples, with 13 exact answers. See the [new independent evaluation](../semantics/README.md) for the results on unseen questions. The [older regressions](../models/coverage.md) include development examples.

## Messages

The SDK used enhanced protection, BERT and the local high-recall private-span model. The evaluator calls both detection and redaction, reconstructs the masked text, checks Unicode offsets and counts even a single exposed UTF-16 unit as a miss. A public phrase only passes if the whole phrase survives.

| Set | Baseline private values hidden | First run | After changes | Public phrases preserved before → after |
| --- | ---: | ---: | ---: | ---: |
| [Everyday](everyday/masking.json) | 40/42 | 40 | 42 | 49 → 49 of 68 |
| [Duties](duties/masking.json) | 39/62 | 44 | 62 | 121 → 123 of 150 |
| [Notes](notes/masking.json) | 48/65 | 56 | 65 | 65 → 66 of 87 |
| [Rosters](rosters/masking.json) | 57/80 | 57 | 80 | 53 → 53 of 70 |
| [Personal](personal/masking.json) | 77/105 | 78 | 105 | 70 → 70 of 84 |
| [Confirmation](confirmation/masking.json) | 34/57 | 51 | 57 | 99 → 107 of 114 |
| [Rates](rates/masking.json) | 20/33 | 23 | 31 | 72 → 72 of 81 |
| [Control](control/masking.json) | 30/44 | 34 | 44 | 49 → 49 of 62 |
| **424 messages** | **345/488** | **383** | **486** | **578 → 589 of 716** |

The [first runs](first-messages.json) used successive builds before each set informed fixes. The last set had 10 incomplete values on its first run, including multiline task lists, low vision and revised pay. All eight sets are now regression tests. Compare the [baseline](baseline-messages.json) with the [final run](messages.json). The number of altered public-only messages fell from 75 to 74 of 166. Unlabelled units masked fell from 2,114 to 2,064. No set lost additional public phrases or had more unlabelled text masked.

**Two partial labels remain.** In Rates rows 23 and 24, the amounts were hidden but “a year” and “per month” remained visible. Confirmation rows 19 and 20 explicitly mark the same types of pay period as public. Both original annotations remain in the raw scores. The live check separately verifies all digits and currency symbols in partially hidden amounts. Applications that also need to hide the period can specify the entire value with `redactTerms`. Inspect the output before sharing. Public phrases and controls are still frequently affected.

## Review of flagged records

Both the original mixed-prose sample and the 1,000 shorter records at offset 24,000 had 23 flagged records. The two additional windows were new checks. All four come from the same Nemotron-PII corpus as the model training data, outside the training windows. They have no overlap in row selection. Similar templates can recur.

| Sample | Raw flagged records before → after | Complete labels hidden before → after | Exposed UTF-16 units before → after | Unlabelled units hidden before → after | Records with reviewed personal disclosures before → after |
| --- | ---: | ---: | ---: | ---: | ---: |
| Short, offset 24,000 | 23 → 22 of 1,000 | 6,245 → 6,246 of 6,276 | 422 → 404 | 17,890 → 17,633 | 1 → 0 |
| Mixed prose | 23 → 17 of 1,250 | 8,761 → 8,770 of 8,791 | 254 → 152 | 24,523 → 24,506 | 8 → 0 |
| 501–900 characters, offset 18,500 | 22 → 18 of 500 | 3,809 → 3,813 of 3,833 | 305 → 244 | 18,793 → 18,372 | 4 → 0 |
| Short, offset 25,000 | 15 → 14 of 500 | 3,187 → 3,188 of 3,209 | 316 → 311 | 9,524 → 9,365 | 1 → 0 |
| **Total** | **83 → 71 of 3,250** | **22,002 → 22,017 of 22,109** | **1,297 → 1,111** | **70,730 → 69,876** | **14 → 0** |

The [baseline](baseline-corpus.json) and [current report](corpus.json) keep all raw annotations. The separate [review ledger](review.json) covers the 107 originally incomplete spans. It identifies zero-based sample rows, original span indices, label types and only the exact previously visible half-open UTF-16 intervals. No corpus text is copied. The review never changes SDK output. A new exposure in the same record, even in a previously reviewed span, remains unresolved unless the exact interval was reviewed as a non-value.

Two independent reviews of the 24,000 sample disagreed about a duty list linked to a worker ID. We chose to protect it. The other 30 incomplete spans in that sample exposed field labels, placeholders, generic wording, response latency or punctuation. The mixed sample contained nine potentially sensitive fragments, including personally linked roles and employment details. The two further samples contained five, including a username and a customer's investment return target. The rules protect all 15. No previously masked annotated unit became visible in the paired comparison.

The remaining raw flags include headings, blank fields, generic roles and word fragments such as “bi” within “birth”. Review judgments are fallible. Masking fewer unlabelled units overall does not mean that every individual record lost less text. Some unlabelled passages also disclosed personal information. The audit cannot detect private values missing from the reference labels.

## Reproduce locally

Use the [offline setup](../models/README.md#initial-setup) and set `PII_DATA` and `LI_ENTITY_MODEL` to the cached corpus directory and private-span model file. The corpus check verifies the pinned assets. The strict run needs only the local SDK parity executable. No command downloads data.

```sh
python3 benchmarks/accuracy/reliability.py documents --check
python3 benchmarks/accuracy/reliability.py messages --jobs 3 --check
python3 benchmarks/accuracy/reliability.py corpus --jobs 3 --check
python3 benchmarks/accuracy/strict/strict_qa.py --check
python3 benchmarks/accuracy/holdout_review.py --suite all --documents-only --check
python3 -m unittest discover -s benchmarks/accuracy
```

For the nine earlier model-based strict sets also run the semantic checks in [the previous report](../models/coverage.md#reproduce-the-strict-results-and-compare-with-historical-masking).
