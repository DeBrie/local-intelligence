# Revisiting a passage discarded by the reader

**None of the three rounds passed.** The extra check recovered four correct answers across the three rounds, all on light paraphrases. It also added one unsupported answer. In Airports row 165 the question asks how late passengers can check their bags. The note gives the earliest check-in time, 18:00. This failure is why the fallback remains a benchmark experiment.

| Collection | Light | Indirect | Exact | Wrong source | Unsupported | Round passed |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| [Dance](dance/documents.json) | 49/50 | 43/50 | 92/100 | 0 | 5/100 | |
| [Mills](mills/documents.json) | 48/50 | 34/50 | 82/100 | 0 | 3/100 | |
| [Printing](printing/documents.json) | 45/50 | 44/50 | 89/100 | 0 | 3/100 | |
| **[Round M](m.json)** | 142/150 | 121/150 | **263/300 (87.7%)** | 0 | **11/300 (3.67%)** | No |
| [Boats](boats/documents.json) | 48/50 | 45/50 | 93/100 | 0 | 5/100 | |
| [Laundry](laundry/documents.json) | 48/50 | 41/50 | 89/100 | 0 | 2/100 | |
| [Daycare](daycare/documents.json) | 47/50 | 41/50 | 88/100 | 0 | 1/100 | |
| **[Round N](n.json)** | 143/150 | 127/150 | **270/300 (90.0%)** | 0 | **8/300 (2.67%)** | No |
| [Airports](airports/documents.json) | 47/50 | 39/50 | 86/100 | 0 | 3/100 | |
| [Flowers](flowers/documents.json) | 47/50 | 39/50 | 86/100 | 0 | 10/100 | |
| [Cinemas](cinemas/documents.json) | 46/50 | 35/50 | 81/100 | 0 | 1/100 | |
| **[Round O](o.json)** | 140/150 | 113/150 | **253/300 (84.3%)** | 0 | **14/300 (4.67%)** | No |

## Effect of the extra check

Only queries that had no surviving candidate can take this path. This makes it possible to measure how many answers the fallback added on the same questions. The [first run](recovery-run.txt) records the zero-based indices for those additions before each collection’s counts. Removing those answers gives the result without the fallback for these batches. It does not require rerunning the earlier model on newly exposed questions.

| Round | Exact before → after | Unsupported before → after | Added exact | Of which indirect | Added wrong source | Added unsupported |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| M | 262 → 263 | 11 → 11 | 1 | 0 | 0 | 0 |
| N | 268 → 270 | 8 → 8 | 2 | 0 | 0 | 0 |
| O | 252 → 253 | 13 → 14 | 1 | 0 | 0 | 1 |

A correct citation still requires the entire numbered sentence, source ID and page. Any answer on an unsupported question counts against the two-answer limit, including a verbatim quote from the right document. We require both at least 270 exact and fewer than three unsupported in **each** round.

## Method

The [recovery reader](../../recovery_reader.py) extends the [dispute experiment](disputes.md) in the benchmark. It leaves the SDK defaults unchanged.

1. Retrieve the best five sentences using page context and sentence similarity. The ordinary reader drops passages with a margin below −10. If any candidate reaches the verifier, its decision is final.
2. When none reaches verification, retrieve the first result again. Recheck that its reader margin is finite and below −10. Masked questions, unusable sentences and skipped contexts cannot use this path.
3. Compute the same verifier margin, token edit risk and probe score as before. Accept the single top sentence only when the forward margin is at least 4.5 or `support + 2 × min(probe, 0.5) − max(risk, −1)` is at least 4.5. The capped contributions require at least 2.5 direct support. This check is stricter on direct support than the general dispute rule but omits the reverse premise check, so a confident mistake can still pass.

We selected this rule using the 27 retired training domains, with token classifiers and the probe refit across five groups of domains. When presented with the paired evidence sentence, this condition accepted 1,248 of 2,700 supported questions and zero of 2,700 near misses. That experiment used paired sentences and informed the rule, so it cannot estimate end-to-end accuracy.

On the six older development collections, 253 questions had all five reader margins below −10. Only 11 had an answer. Retrieval had already ranked the correct sentence first in those 11 cases. We applied the new check to all 253 top results, recovering one Finance, two Public and one Rental answer while declining all 242 unsupported questions. The [cached scores](low-confidence.csv) give domain, zero-based question and sentence indices, maximum reader margin and the three verification signals. The [test](../../test_recovery.py) checks the selected sentence against the original fixture and replays the decisions. Adding those four answers to the historical replay gave 550/600 exact and two unsupported, with all 20 overlapping triples passing. This result motivated a fresh evaluation.

## Blind evaluation and reproduction

Nine more independent agent contexts wrote fictional English notes using the [same brief and scoring protocol](README.md#how-the-blind-rounds-work). Three other agents [corrected 77 questions](recovery-review.json) before inference. Commit `b440a7c` freezes the [nine collections](recovery-sha256.json), the [reader hashes](recovery-reader.json) and the scoring rules. Each collection has its own index. The evaluator shuffles by a digest of the question alone and passes no labels to inference. Authors used the same underlying model and indirect questions always address the second sentence. These sample results cannot establish an error bound for customer data.

The saved results can be checked without models. The second command exits with status 1 if any round falls short.

```sh
python benchmarks/accuracy/consistent_run.py --series recovery --summary
python benchmarks/accuracy/consistent_run.py --series recovery --summary --require-target
python -m unittest discover -s benchmarks/accuracy
```

For inference, complete the [dispute reader setup](disputes.md#reproduction), then run the following command on Apple silicon.

```sh
HF_HUB_OFFLINE=1 python benchmarks/accuracy/consistent_run.py "$MODELS" --series recovery --check
```

The check compares outcome indices and the per-collection indices contributed by the fallback. It does not compare the text of wrong responses. Results may change with batch shape or runtime differences. The recorded scores are from the first run only.
