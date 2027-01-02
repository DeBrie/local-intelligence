# A second opinion on disputed evidence

**No round met both requirements.** Round J stayed within the error budget but fell four answers short. Round K missed each cutoff by one. Its three unsupported answers equal exactly 1%. Round L missed both targets. All returned sentences on supported questions matched the correct source. The reader declined 34, 31 and 39 supported questions in the three rounds.

| Collection | Light | Indirect | Exact | Wrong source | Unsupported | Round passed |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| [Fleet](fleet/documents.json) | 48/50 | 40/50 | 88/100 | 0 | 0/100 | |
| [Grocers](grocers/documents.json) | 47/50 | 41/50 | 88/100 | 0 | 2/100 | |
| [Planning](planning/documents.json) | 50/50 | 40/50 | 90/100 | 0 | 0/100 | |
| **[Round J](j.json)** | 145/150 | 121/150 | **266/300 (88.7%)** | 0 | **2/300 (0.67%)** | No |
| [Jewellery](jewellery/documents.json) | 44/50 | 42/50 | 86/100 | 0 | 0/100 | |
| [Post](post/documents.json) | 49/50 | 39/50 | 88/100 | 0 | 0/100 | |
| [Collections](collections/documents.json) | 50/50 | 45/50 | 95/100 | 0 | 3/100 | |
| **[Round K](k.json)** | 143/150 | 126/150 | **269/300 (89.7%)** | 0 | **3/300 (1.00%)** | No |
| [Museums](museums/documents.json) | 43/50 | 39/50 | 82/100 | 0 | 1/100 | |
| [Coworking](coworking/documents.json) | 47/50 | 44/50 | 91/100 | 0 | 2/100 | |
| [Farming](farming/documents.json) | 50/50 | 38/50 | 88/100 | 0 | 1/100 | |
| **[Round L](l.json)** | 140/150 | 121/150 | **261/300 (87.0%)** | 0 | **4/300 (1.33%)** | No |

## Blind protocol

Nine additional authors worked in independent agent contexts. Each wrote 50 new two-sentence English notes, a light and an indirect question per note, and one near miss per supported question. Three separate reviewers [corrected 73 questions](alternative-review.json) before scoring. The lists give zero-based indices. Commit `13cccef` fixes the [nine collections](alternative-sha256.json). Commit `ee1509e` fixes the [code, inputs and classifier hashes](alternative-reader.json) used in the [first run](alternative-run.txt).

The [scoring protocol](README.md#how-the-blind-rounds-work) and thresholds are unchanged. Each round must return at least 270 exact citations and at most two answers on unsupported questions. An exact citation includes the full numbered sentence, source ID and page. The runner checks uniqueness against previous rounds and orders queries by the hash of the question alone. The evaluator passes only approved documents and question strings to a local worker. Answers never depend on finding a companion question.

The agents used the same underlying model and brief. Each group of three domains had one reviewer. Indirect questions still target the second sentence. These correlations and the short synthetic documents limit what the results say about other questions. A different reader ran on each series. Comparing series cannot separate changes in reader behavior from differences in difficulty. Once scored, all collections become regression data.

## How the second opinion works

This is a [benchmark experiment](../../probe_reader.py) on Apple silicon. It uses the SDK’s page-aware retrieval, RoBERTa reranking and [edit classifier](edits.md). It adds a small linear classifier, called a probe, that reads [internal verifier states](../../probe.py) already computed by the local model. The probe does not generate an answer.

1. For each candidate, collect three positions in the fixed suffix after blocks 18, 22, 26, 29 and 32. The positions are the end of the user turn, the opening thinking marker and the last token before the vote. Normalize each hidden vector by its root mean square.
2. Sum the 15 projections and a bias specific to the forward verifier’s half-point margin band. The [training code](../../train_disputes.py) fits a ridge regression to supported and unsupported examples, balancing classes within each band. Five groups of retired domains provide out-of-fold predictions for scaling. The model then refits on all 27 retired domains. The 2,587 disputed examples include 2,179 supported questions and 408 paired near misses.
3. Keep the existing automatic decisions at forward margins of at least 4.5 or at most −2. In between, reject a premise margin below −4. Also reject if premise is below 2, the probe is below 0.5 and the edit peak exceeds `support + 2 × (1 + probe)`. This catches suspicious wording when other signals are weak.
4. Otherwise start with the edit rule. For an eligible recovery with premise at least −2, a probe over 1 can substitute for a positive comparison vote. For a remaining decline with −4 ≤ premise < −2, positive direct support and risk at most 3.70, a probe over 1 requires a positive comparison, and a weaker probe requires peak at most 3.5 and a vote exceeding the peak. For a challenged approval with strong probe and positive support, require a positive vote. Other challenged approvals still require a vote covering the peak. A recovered answer adds at most 0.1 to the acceptance threshold for ranking.

These thresholds were chosen empirically. A very confident but incorrect forward vote can still bypass review. The score bands create discontinuities. The reader retries some near-boundary decisions individually, but low-precision rounding and batch composition can still affect outcomes.

## Development evidence

We used six [historical collections](development.csv) and then examined the failures from [G–I](edits.md) to select the rule. All results in this section influenced development. None counts as a fresh test.

| Historical replay | Exact out of 600 | Unsupported out of 600 | Passing triples out of 20 |
| --- | ---: | ---: | ---: |
| Token checks with short comparisons | 544 | 2 | 16 |
| Add recovery with the probe and comparison | 557 | 2 | 20 |
| Also reject conflicts between the probe and edit peak | 546 | 2 | 16 |

We accepted the loss of historical coverage because false approvals were frequent in G–I. In a separate diagnostic, we paired each of the 36 unsupported questions answered in G–I with the source sentence for its supported counterpart. The new rejection condition flagged 23 of those 36 pairs. An additional prompt contrasting examples of genuine paraphrases and substitutions caught three more, at the cost of two more correct answers on the controls and additional model work. We omitted it. The diagnostic used different batches and paired sentences, without rerunning retrieval. It cannot show how many false approvals would occur across all questions or whether another passage would replace a rejected candidate.

The historical replay uses the original cached candidate list. Two wrong passages omitted from the table could behave differently under a new rule. The [regression test](../../test_probe.py) checks the aggregate decisions on the retained rows with the SDK and NumPy installed. Recalibration, the choice of thresholds and overlapping domain triples all limit the value of historical pass counts.

## What information do the extra checks add?

The [historical upper bound](README.md#what-can-changing-the-thresholds-achieve) was 522/600 exact at four unsupported when decisions could only increase with the three original margins. Including negative risk, negative peak, probe and comparison as four additional scores raises that bound to 579/600 on the same cached rows. With zero unsupported, the respective upper bounds are 400 and 557.

These are optimal decisions made with the labels visible. Adding axes makes it easier for such a rule to separate the historical examples. It provides no guarantee that a rule learned without the evaluation labels can approach that result. The oracle also uses all comparison votes even when a live reader would skip them. Reproduce the calculation with `python benchmarks/accuracy/verification_bounds.py`.

A single weighted sum with nonnegative weights on the seven oriented signals has a tighter limit. At two unsupported answers, it cannot exceed 268 exact on Finance, Makers and Rental, or 267 on Finance, Operations and Rental. The check finds pairs of positive examples whose average scores are dominated by an average of rejected negatives. At least one of the positives must fail a linear threshold. Counting disjoint pairs gives a lower bound on misses for every choice of two allowed errors. The search uses a subset of pairs, so these bounds need not be tight. They apply only to the cached rows and this family of rules.

## Reproduction

Run the saved reports without installing the model. The target check exits with status 1 if any round misses either requirement.

```sh
python benchmarks/accuracy/consistent_run.py --series alternative --summary
python benchmarks/accuracy/consistent_run.py --series alternative --summary --require-target
python -m unittest discover -s benchmarks/accuracy
```

For inference, complete the [edit reader setup](edits.md#reproduction), including both adapters. In the same Python environment, train the probe and replay the recorded row IDs.

```sh
export HF_HUB_OFFLINE=1
python benchmarks/accuracy/train_disputes.py "$MODELS"
python benchmarks/accuracy/consistent_run.py "$MODELS" --series alternative --check
```

The trainer writes `roberta-base-squad2/disputes-v1.f32` once. The file contains 61,440 little-endian float32 coefficients followed by 13 intercepts. For the reported fit, the token and probe trainers shared locally cached forward passes. We reproduced the probe weights from that cache and verified the extracted states on 32 samples. We did not repeat the full cache generation. The hash can change across hardware or library versions. Omit `--check` to evaluate a different fit. Do not treat reruns as fresh evidence.
