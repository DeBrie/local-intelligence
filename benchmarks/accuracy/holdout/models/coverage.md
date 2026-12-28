# Paraphrase answers and private text

The [latest question evaluation](../semantics/README.md) separates blind results from regression scores. The [privacy review](../reliability/README.md) investigates incomplete annotations and measures changes to public text.

Independent authors wrote six sets of English questions and four sets of messages without reading the implementation or other examples. All examples are synthetic. Each directory includes a `baseline-*.json` report from the earlier local SDK and current results. The model weights stayed fixed. The reports measure local CPU inference.

## Answers

Strict mode checks the requested detail and its scope in one source sentence. It now handles more ways to describe loans, transfers, storage, schedules, notices, prices and refunds. It checks which party performs the action. For instance, a lending statement does not identify the lender as the recipient.

| Questions and current reports | Strict before | Strict now | Unsupported declined | Exact first search highlight | Additional correct recommendations after abstention |
| --- | ---: | ---: | ---: | ---: | ---: |
| [One](fresh-one/documents.json) · [report](fresh-one/semantic.json) | 1/36 | 8/36 | 36/36 | 29/36 | 1 |
| [Two](fresh-two/documents.json) · [report](fresh-two/semantic.json) | 0/30 | 6/30 | 30/30 | 24/30 | 1 |
| [Three](fresh-three/documents.json) · [report](fresh-three/semantic.json) | 0/40 | 9/40 | 40/40 | 36/40 | 4 |
| [Confirmation](confirmation-blind/documents.json) · [report](confirmation-blind/semantic.json) | 1/36 | 6/36 | 36/36 | 33/36 | 4 |
| [Control](qa-control/documents.json) · [report](qa-control/semantic.json) | 1/40 | 10/40 | 40/40 | 24/40 | 0 |
| [Final questions](qa-blind/documents.json) · [report](qa-blind/semantic.json) | 5/40 | 12/40 | 40/40 | 36/40 | 4 |

The current strict matcher answered **51/222** supported questions, up from 8 at the start and 45 in the preceding run. Every quote matched the annotated document, page and sentence. All 222 unsupported questions were declined. The last set scored 5/40 on its blind run and 12/40 on regression. All six sets have informed development.

Separate local search found the correct passage in the first three results for 221/222 supported questions. It also returned passages for every unsupported question. A person needs to check these results. Neither the highlight nor the recommendation produces an automatic answer.

The earlier reviewer recommended 31 correct and eight unsupported highlights. We used those errors to check for mismatched subjects, opposite actions, changes of plan and missing options. In particular, an address alone can score highly for a location question without mentioning its subject. The updated reviewer retained all 31 correct recommendations and removed the eight unsupported ones on replay. Fourteen correct recommendations still followed a strict abstention after the latest changes. **The final question set informed review changes** after three unsupported recommendations in its first run. The [baseline](qa-blind/baseline-semantic.json) records those errors.

Across the three [earlier model sets](README.md), strict coverage rose from 1/102 to 12/102. One previously correct recommendation was suppressed by the new review checks. Across the [older paraphrase sets](../README.md#paraphrases-and-unstructured-text), strict coverage rose from 34/172 to 46/172. The other 324 supported regression cases stayed at 284 correct. These historical figures include development examples.

## Redaction

All columns use enhanced protection. The first column uses BERT and contextual rules. The other settings add the same [local private-span model](../../learn_pii.md). Each private label fails if even one UTF-16 unit is visible. A public phrase fails if any part is hidden. The scorer checks both the detected positions and the actual masked text.

| Messages and reports | Rules and BERT | Balanced | High recall | Public phrases preserved, balanced / high recall | Public-only messages changed, balanced / high recall |
| --- | ---: | ---: | ---: | ---: | ---: |
| [One](fresh-one/masking.json) · [report](fresh-one/privacy.json) | 47/60 | 60/60 | 60/60 | 63 / 58 of 78 | 7 / 8 of 20 |
| [Two](fresh-two/masking.json) · [report](fresh-two/privacy.json) | 43/44 | 44/44 | 44/44 | 103 / 97 of 109 | 3 / 5 of 20 |
| [Three](fresh-three/masking.json) · [report](fresh-three/privacy.json) | 48/55 | 55/55 | 55/55 | 72 / 69 of 75 | 7 / 12 of 25 |
| [Confirmation](confirmation-blind/masking.json) · [report](confirmation-blind/privacy.json) | 37/44 | 44/44 | 44/44 | 58 / 53 of 60 | 7 / 10 of 20 |

On these 255 messages balanced masking improved from **184/203 to 203/203** private values. It kept 296/322 public phrases intact in both runs. High recall kept 277/322. In the first blind confirmation run, balanced masking exposed part of one badge identifier. High recall already covered all 44 values. The badge fix was made after that run. The earlier three sets now have 143/143 values covered with the balanced model, up from 121/143. Both detectors can miss indirect disclosures and both hide some ordinary text.

## Earlier large privacy checks

These original snapshots predate the review and fixes. The [follow-up](../reliability/README.md) preserves the raw counts and separately tracks every reviewed exposure.

The mixed sample uses 800 short and 450 longer narrative records from separate windows in the local Nemotron-PII file. The selection ignores labels and excludes all training rows. It was used to compare sensitivity settings. The last sample uses a separate block of 1,000 short records without a prose filter. It was scored after fixing the settings. All these records come from the same synthetic corpus as the private-span training data.

| Sample | Complete values hidden | Records with leaks | Exposed private UTF-16 units | Unlabelled UTF-16 units hidden |
| --- | ---: | ---: | ---: | ---: |
| Mixed [original](mixed-baseline.json) | 8,679/8,791 | 82/1,250 | 1,109 | 8,112 |
| Mixed [balanced](mixed-balanced.json) | 8,679/8,791 | 82/1,250 | 1,109 | 8,220 |
| Mixed [high recall](mixed-high.json) | 8,761/8,791 | 23/1,250 | 254 | 24,523 |
| Separate [balanced](unseen-balanced.json) | 6,187/6,276 | 70/1,000 | 1,027 | 5,552 |
| Separate [high recall](unseen-high.json) | 6,245/6,276 | 23/1,000 | 422 | 17,890 |

The separate sample starts at offset 24,000 when ordered by UID and text. High recall reduced the number of leaking records by 67% and masked over three times as much unlabelled text. Eleven of the 31 incomplete values were dates and nine were occupations.

Occupations account for 19 of 30 incomplete values in mixed high recall. Other misses include dates, ages, state abbreviations and personal attributes. Some labels cover generic roles or punctuation. The counts include those labels. Unlabelled units can also include sensitive text missing from the annotations. Review the masked copy locally before sharing or indexing.

## Reproduce the strict results and compare with historical masking

Use the [offline setup](README.md#initial-setup). Set `PII_DATA` to the cached corpus directory. Use the same local ONNX assets, entity model and SDK driver for each command. The semantic checks use the updated snapshots. The privacy commands below print new results for comparison with the historical tables. Run the [current privacy checks](../reliability/README.md#reproduce-locally) to verify the complete new snapshots.

```sh
root=benchmarks/accuracy
for suite in independent transfer confirmation fresh-one fresh-two fresh-three confirmation-blind qa-control qa-blind; do
  python3 "$root/model_review.py" semantic --suite "$suite" --check
  case "$suite" in
    qa-*) continue ;;
  esac
  python3 "$root/model_review.py" privacy --suite "$suite"
done
for sample in mixed unseen; do
  if [ "$sample" = mixed ]; then set -- --mixed-prose; else set -- --offset 24000; fi
  for mode in balanced high; do
    if [ "$mode" = high ]; then set -- "$@" --high-recall; fi
    python3 "$root/audit_pii.py" "$@" --entity-model "$LI_ENTITY_MODEL" --jobs 3
  done
done
```
