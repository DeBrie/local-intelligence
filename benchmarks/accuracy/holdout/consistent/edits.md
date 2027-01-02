# Checking disputed evidence one word at a time

**All three rounds reached 90% exact. All three failed the unsupported-answer limit.** The reader declined 26, 22 and 24 supported questions in G, H and I respectively. Every returned answer on a supported question cited the correct source. The reader also answered 7, 15 and 14 unsupported questions where the limit was two per round. Each round used different notes, so the results cannot isolate the effect of this profile relative to A–F.

| Collection | Light | Indirect | Exact | Wrong source | Unsupported | Round passed |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| [Animals](animals/documents.json) | 48/50 | 43/50 | 91/100 | 0 | 2/100 | |
| [Trades](trades/documents.json) | 47/50 | 41/50 | 88/100 | 0 | 2/100 | |
| [Fieldwork](fieldwork/documents.json) | 48/50 | 47/50 | 95/100 | 0 | 3/100 | |
| **[Round G](g.json)** | 143/150 | 131/150 | **274/300 (91.3%)** | 0 | **7/300 (2.33%)** | No |
| [Apparel](apparel/documents.json) | 47/50 | 45/50 | 92/100 | 0 | 5/100 | |
| [Observatories](observatories/documents.json) | 49/50 | 45/50 | 94/100 | 0 | 7/100 | |
| [Recycling](recycling/documents.json) | 48/50 | 44/50 | 92/100 | 0 | 3/100 | |
| **[Round H](h.json)** | 144/150 | 134/150 | **278/300 (92.7%)** | 0 | **15/300 (5.00%)** | No |
| [Registry](registry/documents.json) | 49/50 | 48/50 | 97/100 | 0 | 7/100 | |
| [Trekking](trekking/documents.json) | 48/50 | 45/50 | 93/100 | 0 | 4/100 | |
| [Electronics](electronics/documents.json) | 42/50 | 44/50 | 86/100 | 0 | 3/100 | |
| **[Round I](i.json)** | 139/150 | 137/150 | **276/300 (92.0%)** | 0 | **14/300 (4.67%)** | No |

## What the errors show

After the run, three additional agents each inspected one round’s false approvals against the paired sentence. For instance, Fieldwork row 65 asks about sampling intervals in time. The note says every 500 metres. Apparel row 5 asks how much velvet was used. The order quantity alone cannot establish usage. Registry row 61 asks how long exhibits are kept. The stated retention period applies to receipts.

The reviewers found no clearly answerable cases. They flagged ambiguity in Fieldwork 101 (visitor direction), Observatories 119 (location specificity) and Registry 109 (appointment timing). This review used the paired sentence, which need not be the sentence the model selected. We kept every original label and score. Even discounting those three possible ambiguities would leave each round over the limit.

See the [next three rounds](disputes.md) for a separate experiment on disputed evidence.

## Blind protocol

Nine independent agents wrote the [nine collections](verification-sha256.json) in separate contexts. Each wrote 50 fictional English notes with two facts on one page. There is a light paraphrase of the first fact and an indirect question about the second fact. Each has a similar unsupported question. Three more agents reviewed the wording before scoring. They adjusted [121 questions](verification-review.json) without changing the order, labels or supporting facts. Indices start at zero in each collection.

We fixed all 1,800 inputs in commit `47072d7` and the [reader and classifier hashes](verification-reader.json) in `0dcb7fe`. Each question is answered separately. The [runner](../../consistent_run.py) verifies the manifests and checks for duplicates against the earlier series, then sorts questions by a hash of the question alone. No labels or expected answers enter inference. Each collection has its own index. The [scorer](../../consistent.py) requires a verbatim numbered sentence, source ID and page on supported questions. Any response on an unsupported question counts as an error. Each round requires at least 270 exact and at most two unsupported answers. The [first run](verification-run.txt) includes all three rounds.

These are synthetic questions from agents using the same underlying model. The documents are short, the order of the two facts is fixed and the authors worked under a common brief. A pass would describe only these samples. It would not establish a population error rate, independence across questions, or reliability on real customer documents, multilingual files or long documents.

## How the experimental reader works

The new Python `edits` profile uses the [same retrieval and reranking](README.md#retrieval-and-verification-in-the-first-series) as `extended`. It adds two checks to the middle band of verifier scores. The high-confidence shortcut and low-score rejection remain in place. The SDK keeps the original strict reader and existing extractive profiles unchanged.

1. The [token classifier](../../../../rust/sdk/python/local_intelligence_sdk/_edits.py) reads the hidden state of each question token after block 24 of the local 9B model. Four linear projections estimate whether the current token changed, the previous token changed, a recent token changed or a change has already occurred anywhere in the prefix.
2. Align the first three projections to each token using offsets 0, 1 and 2, repeating the last token at the end. Take the largest average and add the largest prefix score to obtain `risk`. Subtract the average current-token score from its maximum to obtain `peak`. One conspicuous substitution can raise this peak. All scores are heuristics.
3. Reject if the premise margin is below −1 and risk exceeds 3.70. Otherwise retain the extended rule and allow an additional acceptance if forward support is positive, the premise margin is at least −4 and peak is below 2.86.
4. Ask the same model for a [short comparison](../../../../rust/sdk/python/local_intelligence_sdk/_comparison.py) on selected candidates. The model generates up to 24 tokens, then scores Yes against No. If the extended rule accepted, the premise margin is below −1 and risk is positive, the comparison vote must reach the peak. For a decline with risk at most 3.70, premise at least −2 and either a positive reader or forward margin, a positive vote can recover the answer. Only a source sentence can be returned. Generated comparisons stay inside the worker.

The routing has limitations. Strengthening one signal can trigger stricter review and turn an acceptance into a decline. A confident initial vote can bypass the extra checks. A recovered answer can outrank a direct answer, since comparison votes and direct margins use different scales. The reader retries some borderline cases individually, but batch shape and low-precision rounding can still change a decision or ranking. One-token questions do not supply a baseline for comparison and are declined. Keep the profile opt-in and check each quote against the question.

## Development evidence

The [trainer](../../train_edits.py) uses 2,700 pairs (5,400 questions) from 27 retired domains. Both variants see the same evidence. Token alignment supplies weak supervision, since even an innocent paraphrase can change words. The four logistic classifiers fit 90,822 token states. The six other domains used for the [earlier threshold study](README.md#what-can-changing-the-thresholds-achieve) served as development controls. Their results influenced the rules and cutoffs. The fresh domains are excluded from training.

| Cached development rule | Exact out of 600 | Unsupported out of 600 | Passing triples out of 20 |
| --- | ---: | ---: | ---: |
| Extended | 518 | 5 | 0 |
| Token checks | 541 | 4 | 7 |
| Token checks with a comparison on disputed cases | 549 | 3 | 14 |
| Require the comparison to cover the peak for challenged approvals | 544 | 2 | 16 |

Each triple is one of the 20 ways to choose three of the six development collections. They overlap. Recalibrating just the two token thresholds on the remaining three domains reduced the last result to 10 passing triples. Other rules and thresholds were explored on the same six domains. We also tested a prompt asking whether two situations consistent with the evidence could yield different answers. It allowed too many unsupported answers. The experiments informed selection of one frozen reader for G–I.

The [cached scores](development.csv) include risk, peak and the comparison margin for each retained disputed candidate. Blank fields on automatic answers indicate skipped checks. We measured all comparison votes on the development candidates, then used 61 of them in the selected rule. The [CPU regression](../../../../rust/sdk/tests/test_edits.py) replays the selected decisions. The cache uses earlier retrieval scores and batch shapes. It cannot replace an end-to-end evaluation.

## Reproduction

The archived summary and the input checks require no model files. The target check exits with status 1 if any round fails.

```sh
python benchmarks/accuracy/consistent_run.py --series verification --summary
python benchmarks/accuracy/consistent_run.py --series verification --summary --require-target
python -m unittest discover -s benchmarks/accuracy
```

For inference, follow the [Apple silicon setup](README.md#reproduction) for the contextual extra and the earlier RoBERTa adapter. Use the same pinned local weights and Python 3.13 environment. Train the additional classifier once, then run the checks.

```sh
export HF_HUB_OFFLINE=1
python benchmarks/accuracy/train_edits.py "$MODELS"
python rust/sdk/tests/test_edits.py
python rust/sdk/tests/test_comparison.py
python benchmarks/accuracy/consistent_run.py "$MODELS" --series verification --check
```

Training writes `roberta-base-squad2/edits-v1.f64` only if absent. This file contains four columns of 4,096 little-endian float64 weights and one intercept row. The fit uses about 1.5 GB of temporary storage in addition to the model files. The SDK accepts locally trained finite coefficients of the expected size. The benchmark's `--check` requires the frozen reader and coefficient hashes and compares every scored row ID. Floating-point variation across machines can change the hash. To evaluate another fit as a regression, omit `--check`.

To use the reader on a small in-memory set of approved notes, use `profile="edits"` in the [ExtractiveIndex example](README.md#using-the-local-reader). This is separate from the encrypted workspace. No additional downloads or hosted inference occur when answering.
