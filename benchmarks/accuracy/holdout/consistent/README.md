# Local evidence verification across 15 blind rounds

**The consistency target remains open.** No round met both thresholds. We require at least 270 exact citations and at most two unsupported answers in each of three consecutive rounds with one frozen reader. A round with three unsupported answers is exactly 1% and fails. We count every fresh round and never combine results to decide a pass.

| Round | Reader | Exact / 300 | Unsupported / 300 | Both targets |
| --- | --- | ---: | ---: | --- |
| [A](a.json) | Contextual | 256 (85.3%) | 2 (0.67%) | No |
| [B](b.json) | Contextual | 254 (84.7%) | 2 (0.67%) | No |
| [C](c.json) | Contextual | 228 (76.0%) | 6 (2.00%) | No |
| [D](d.json) | Extended | 267 (89.0%) | 4 (1.33%) | No |
| [E](e.json) | Extended | 265 (88.3%) | 8 (2.67%) | No |
| [F](f.json) | Extended | 270 (90.0%) | 5 (1.67%) | No |
| [G](g.json) | Edits | 274 (91.3%) | 7 (2.33%) | No |
| [H](h.json) | Edits | 278 (92.7%) | 15 (5.00%) | No |
| [I](i.json) | Edits | 276 (92.0%) | 14 (4.67%) | No |
| [J](j.json) | Disputes | 266 (88.7%) | 2 (0.67%) | No |
| [K](k.json) | Disputes | 269 (89.7%) | 3 (1.00%) | No |
| [L](l.json) | Disputes | 261 (87.0%) | 4 (1.33%) | No |
| [M](m.json) | Recovery | 263 (87.7%) | 11 (3.67%) | No |
| [N](n.json) | Recovery | 270 (90.0%) | 8 (2.67%) | No |
| [O](o.json) | Recovery | 253 (84.3%) | 14 (4.67%) | No |

The five series used different questions, so a change in scores can reflect difficulty as well as model behavior. Each collection contains short, fictional English notes written by a separate agent under a common brief. The measurements describe these samples only.

- The first six rounds tested the contextual and extended profiles.
- [Rounds G–I](edits.md) tested an opt-in SDK classifier for changes in question wording.
- [Rounds J–L](disputes.md) added a second opinion from internal verifier states in the benchmark.
- [Rounds M–O](recovery.md) checked the strongest result when the span reader discarded every candidate. The report separates new answers from ordinary decisions on the same questions.

## Earlier findings from rounds A–F

**None of the six rounds met both requirements.** Round F reached 90% exact, but five unsupported answers exceeded its limit of two. Rounds A and B stayed under 1% unsupported and both missed the coverage target. Only Hospitality passed both checks at the individual collection level, where a single unsupported answer would be 1%. Both profiles remain experimental and opt-in.

Across 3,600 questions the reader never quoted the wrong source for a supported question. It still answered 27 questions with no supporting evidence. For example, Conservation row 19 asks how often a camera needs its memory card changed. The note says a single charge lasts nine nights. Battery life cannot establish storage capacity.

## First series

Across the three rounds the reader declined 162 supported questions, including 141 indirect ones. All returned sentences on supported questions matched the correct document and page.

| Round and collection | Light | Indirect | Exact | Wrong source | Unsupported | Round passed |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| [Harbor](harbor/documents.json) | 49/50 | 39/50 | 88/100 | 0 | 0/100 | |
| [Housing](housing/documents.json) | 48/50 | 33/50 | 81/100 | 0 | 1/100 | |
| [Arts](arts/documents.json) | 48/50 | 39/50 | 87/100 | 0 | 1/100 | |
| **[Round A](a.json)** | 145/150 | 111/150 | **256/300 (85.3%)** | 0 | **2/300 (0.67%)** | No |
| [Garden](garden/documents.json) | 48/50 | 31/50 | 79/100 | 0 | 2/100 | |
| [Insurance](insurance/documents.json) | 48/50 | 38/50 | 86/100 | 0 | 0/100 | |
| [Library](library/documents.json) | 48/50 | 41/50 | 89/100 | 0 | 0/100 | |
| **[Round B](b.json)** | 144/150 | 110/150 | **254/300 (84.7%)** | 0 | **2/300 (0.67%)** | No |
| [Utilities](utilities/documents.json) | 44/50 | 25/50 | 69/100 | 0 | 0/100 | |
| [Workshops](workshops/documents.json) | 47/50 | 28/50 | 75/100 | 0 | 5/100 | |
| [Campus](campus/documents.json) | 49/50 | 35/50 | 84/100 | 0 | 1/100 | |
| **[Round C](c.json)** | 140/150 | 88/150 | **228/300 (76.0%)** | 0 | **6/300 (2.00%)** | No |

The [first-run log](first-run.txt) records the input manifest and reader file hashes. One invocation of the benchmark runner created a fresh SDK index per collection at commit `fd1ad99`. No round was discarded.

### Errors worth checking

In Workshops row 19, a guest wants to give up a booking. The corresponding note describes how a different guest claims an available place. In Garden row 61 the question asks about selling an item to a shop. The note describes the shop selling it. These are near matches with a different direction of action. The index needs to distinguish who does what before it can safely increase coverage.

## Follow-up with a revised decision rule

After A, B and C missed the target, we froze another [nine collections](followup-sha256.json) in commit `f757b3d`. Nine additional agents each wrote one set in separate contexts. Three further agents checked them before inference. They corrected 21 questions, keeping the labels and citations fixed. The zero-based indices were Rail 6, 82 and 150, Markets 48, Sports 74, 75, 107 and 168, Theatre 6, 94, 132 and 144, Clinic 34 and 46, Forestry 10, Archives 86 and 162, Hospitality 190 and Conservation 118, 126 and 194. The same validation checks apply, including a comparison with the first series.

### What changed

The optional `profile="extended"` reuses the same model scores. It preserves the original acceptance rule. A candidate in the intermediate band with a positive first vote gets an additional chance. Cap the support margin at 1.5, add 0.04 times the reader margin and subtract 0.6 times the amount by which the second margin falls below −1. Require that sum to exceed 0.9. Rank candidates by the larger of the two margins above their respective thresholds. This can recover a valid answer when a paraphrase leads to a weak objection. It can also let a false premise through.

Across the six earlier development domains, the revised rule returned 518/600 exact answers with five unsupported answers in a cached replay. We explored a further check that drafted a short answer or named a mismatch, then asked whether the evidence supported it. Both prompt variants voted against every candidate in a 137-pair diagnostic. Scoring the initial missing-evidence token was also unreliable across domains. Both SDK profiles return only verbatim quotes or an abstention.

| Development collection | Contextual exact | Extended exact | Unsupported in each |
| --- | ---: | ---: | ---: |
| Business | 87 | 89 | 0 |
| Finance | 82 | 84 | 1 |
| Manufacturing | 86 | 91 | 1 |
| Operations | 87 | 89 | 0 |
| Public services | 78 | 81 | 0 |
| Rental | 78 | 84 | 3 |

The table shows why an overall rate can be misleading. Rental alone accounts for three out of five false approvals. On these cached candidates, lowering the common final cutoff enough to get 540 correct answers would also admit at least 17 unsupported answers for the contextual rule and 18 for the extended rule. These exploratory development results do not estimate performance on new documents.

The [follow-up log](followup-run.txt) records the first run on D, E and F. The code at commit `56e743f` stayed fixed for all three. No questions were removed or relabeled after inference. The two series use different questions, so a change in scores cannot be attributed to the change in decision rule alone.

| Round and collection | Light | Indirect | Exact | Wrong source | Unsupported | Round passed |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| [Rail](rail/documents.json) | 48/50 | 40/50 | 88/100 | 0 | 1/100 | |
| [Markets](markets/documents.json) | 49/50 | 45/50 | 94/100 | 0 | 1/100 | |
| [Sports](sports/documents.json) | 49/50 | 36/50 | 85/100 | 0 | 2/100 | |
| **[Round D](d.json)** | 146/150 | 121/150 | **267/300 (89.0%)** | 0 | **4/300 (1.33%)** | No |
| [Theatre](theatre/documents.json) | 47/50 | 47/50 | 94/100 | 0 | 3/100 | |
| [Clinic](clinic/documents.json) | 44/50 | 39/50 | 83/100 | 0 | 2/100 | |
| [Forestry](forestry/documents.json) | 47/50 | 41/50 | 88/100 | 0 | 3/100 | |
| **[Round E](e.json)** | 138/150 | 127/150 | **265/300 (88.3%)** | 0 | **8/300 (2.67%)** | No |
| [Archives](archives/documents.json) | 49/50 | 41/50 | 90/100 | 0 | 1/100 | |
| [Hospitality](hospitality/documents.json) | 47/50 | 44/50 | 91/100 | 0 | 0/100 | |
| [Conservation](conservation/documents.json) | 48/50 | 41/50 | 89/100 | 0 | 4/100 | |
| **[Round F](f.json)** | 144/150 | 126/150 | **270/300 (90.0%)** | 0 | **5/300 (1.67%)** | No |

### Where the reader still fails

Of the 98 supported questions declined in D–F, 76 were indirect. For all 17 false approvals in those rounds, the reader correctly answered the matching supported question. The difference can be a single word. Theatre row 77 asks about collecting a picnic hamper, while the source gives a deadline for selling one. Clinic row 57 asks about a spare key when the note mentions only the key. An accurate citation does not resolve these distinctions.

## Retrieval and verification in the first series

The [reader](../../../../rust/sdk/python/local_intelligence_sdk/_contextual.py) uses the same hashed MiniLM encoder and locally trained RoBERTa adapter as the [previous experiment](../extractive/README.md). It adds page context to ranking and uses a 4-bit Qwen3.5 9B model for verification. The local language model scores two tokens. It cannot supply any of the quoted text.

1. For each eligible sentence, compute the cosine similarity to the question for both the sentence and its page. Count shared distinct words between question and page and divide by the largest overlap in the collection, with a minimum denominator of one. Keep the top five sentences by the sum of both cosines and 0.1 times normalized overlap.
2. Run the reader on the question and each sentence. Discard nonfinite margins and margins below −10. Rank by the reader margin plus 30 times sentence cosine, 10 times page cosine and three times normalized overlap. Verify up to two candidates within eight points of the best.
3. Score the Yes minus No logit margin on whether the sentence answers every detail of the question. Decline candidates at or below −2. A margin of at least 4.5 stands on its own. For intermediate candidates, reverse the order and ask whether the question assumes anything unsupported. This time a No vote favors acceptance.
4. For these intermediate candidates, add 0.6 times the second margin and 0.04 times the reader margin to the first margin. Choose the highest finite score strictly above 1.07. These are heuristic scores. An unsupported detail can still slip through both checks.

### Development data

The earlier Verification and Extractive sets now count as development data. On those 1,500 supported questions, the correct sentence appeared among the five candidates 1,500 times. This checks retrieval alone. The reranker can discard the needed sentence and either verifier can make a mistake.

We explored score combinations on six earlier domains, Business, Finance, Manufacturing, Operations, Public services and Rental. An exploratory replay from cached candidate scores gave 498/600 exact with five unsupported answers at the chosen cutoff. A cutoff of zero gave 540/600 with 17 unsupported answers. These figures are calibration diagnostics. Candidate filtering order, batch shapes and numerical rounding can differ from the final SDK.

We also tried smaller entailment models, extra verifier examples, classifying the type of mismatch, asking for an offending phrase and comparing token probabilities under faithful and misleading question prompts. Some helped individual domains. None gave a reliable enough improvement across domains to justify the extra inference passes. We kept the prompts and cutoffs fixed throughout each three-round run.

We also fit linear classifiers to internal states from the frozen 9B model on 527 ambiguous candidates from those six development domains. For each held-out domain, the other five supplied both the training examples and the inner validation folds for choosing a classifier and cutoff. Including 133 automatic correct accepts, this returned 514/600 exact answers with eight false approvals. We did not add this classifier to the SDK.

### Development after both blind series

All 27 unsupported answers in A–F were on pairs whose supported question the reader answered exactly. Nineteen were near matches to indirect questions. This suggests testing whether the reader can learn to distinguish a changed detail from a paraphrase.

After recording both series, we treated all 18 collections as development data. We combined them with Services from Verification and eight Extractive collections, excluding the six development domains in the table above. This gave 2,700 pairs. For each pair we gave the same evidence to both questions, starting from the existing RoBERTa adapter. We optimized a binary classification loss plus a ranking penalty for failing to score the supported question above the changed one. During evaluation each question was still scored independently.

We kept the earlier candidates and verifier scores fixed on the six development domains and replaced only the reader margin in the extended decision rule. The original score was 518 exact and five unsupported out of 600 per class. The four successive training epochs gave 522/5, 508/5, 520/6 and 521/8 exact/unsupported. No epoch met both targets on any of the 20 ways to choose three of the six domains. These overlapping subsets are a sensitivity check on cached predictions. They are not independent trials. We kept this adaptation out of the SDK.

A further classifier tried to recover declined answers using the adapter, verifier votes and token likelihoods. One exploratory setting reached 542/600 exact with five unsupported answers in a pooled development replay. That result cannot meet the per-round requirement on two disjoint rounds of 300. At least one round must contain three or more errors. When we selected the model and cutoff on the other five domains for each held-out domain, the combined result was 531/600 with five unsupported answers. We found no stable candidate to take into another blind series.

### What can changing the thresholds achieve?

On the six historical development collections, even a decision rule allowed to see the labels could accept at most **522/600** supported questions with four unsupported answers. Two disjoint passing rounds would need at least 540 exact and at most four unsupported. This bound applies to rules where increasing any of the three support scores cannot turn an acceptance into a decline. It assumes the same candidates, automatic decisions and numeric scores. It does not cover new verification signals.

| Maximum unsupported | 0 | 1 | 2 | 3 | 4 | 5 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Maximum exact | 400 | 477 | 505 | 514 | 522 | 544 |

If a correct candidate is accepted, an unsupported candidate scoring at least as high on every axis has to be accepted too. The [calculation](../../verification_bounds.py) enumerates all combinations of these unavoidable errors within the budget. Even allowing a different decision rule for each triple, only 9 of the 20 ways to choose three domains could meet both requirements. No triple containing Rental could exceed 267 exact at two errors.

Run `python benchmarks/accuracy/verification_bounds.py` without models. The [development scores](development.csv) use the zero-based question index in Verification (Business and Operations) or Extractive (the other four domains). The columns give the RoBERTa reader margin, the forward verifier margin and the sign-adjusted premise margin. An empty premise score means automatic acceptance. The 658 rows include 133 automatic hits, 449 other correct candidates and 76 unsupported questions. Of the 18 missing positives, 14 were filtered by the reader and four by the forward verifier. Two wrong passages were omitted because a correct candidate for the same question was accepted automatically or scored higher on all three axes.

These margins came from the earlier cached development replay. That replay selected the top two candidates before reader filtering. The SDK filters before taking two, which adds 14 candidates on the cached retrieval scores. None is a correct answer. Recomputing model scores with different batch shapes can change borderline decisions.

## How the blind rounds work

We fixed the [nine datasets](sha256.json) in commit `17590f4` before scoring. Each round uses three separately authored collections of 50 fictional English notes. Each author worked in a separate agent context in the shared workspace. We instructed authors to read only their own files. They received no model code, earlier questions or predictions. Each note has two sentences on one page. A light paraphrase asks about the first and an indirect question asks about the second. Each has a similar question with a missing or changed detail. This fixed sentence order and the limited variety of authors and documents can make the task easier than production search.

Three further agents reviewed the rounds without seeing the model or any predictions. They corrected 28 questions before the lock. The zero-based rows were Harbor 2 and 94, Housing 10, 64, 72, 118, 168 and 194, Arts 15, 18, 31, 120, 142, 154, 186, 196 and 197, Garden 33, 154 and 163, Insurance 162, 180 and 182, Library 78, 84 and 94, Utilities 55 and Campus 162. Workshops had no changes. The [runner](../../consistent_run.py) verifies the hashes, citation text and uniqueness of questions and quotes, including comparisons with the Extractive, Verification, Semantics and Paraphrases fixtures.

Each index sees only the approved notes for its collection. The runner orders questions by SHA-256 of their text. The model receives question strings without labels or answer keys. It processes each question independently. The [scorer](../../consistent.py) restores the original order and compares the entire numbered sentence, source ID and page to the gold citation. A wrong quote on a supported question counts against exact coverage. Every answer on an unsupported question counts against the unsupported limit. The saved reports record zero-based question indices in each category. Unlisted questions were declined.

For each of three rounds, we require **at least 270 exact answers out of 300** and **at most two unsupported answers out of 300**. Three unsupported answers would be exactly 1%. A high score on one round cannot offset failure on another. These are sample rates. Questions from a single note or author are correlated. Tests on these synthetic notes cannot establish an error bound for customer data, other languages, longer documents or the encrypted workspace.

## Using the local reader

The optional [contextual profile](../../../../rust/sdk/python/local_intelligence_sdk/_contextual.py) is an in-memory Python experiment on Apple silicon. The existing [extractive profile](../extractive/README.md), native strict answers and review suggestions keep their previous behavior. Caller-approved text and embeddings stay in a dedicated local worker until the context manager closes. Rebuild the index when the approved text or access permissions change. This index does not query the encrypted database.

```python
from pathlib import Path
from local_intelligence_sdk.documents import ReviewedDocument
from local_intelligence_sdk.extractive import ExtractiveIndex

if __name__ == "__main__":
    notes = {"notice": ReviewedDocument(("", "The pool closes at noon on Fridays."))}
    with ExtractiveIndex(Path("models"), notes, profile="contextual") as index:
        for response in index.ask_many(["When does the pool close on Friday?", "What is the entry fee?"]):
            print(response["status"], response["sources"])
```

The same [input limits](../extractive/README.md#ask-over-a-small-set-of-approved-notes) apply. Only complete eligible sentences contribute to page context. Long pages use individual sentence vectors in place of a page vector. The reader cannot combine several facts, resolve competing sources, interpret tables or guarantee resistance to instructions embedded in text. Use trusted notes and check the returned quotes. A real quotation can still support the wrong conclusion.

## Reproduction

The summary and tests need no model files. Each target check exits with status 1 on the published results because at least one round in that series falls short. Run them separately.

```sh
python benchmarks/accuracy/consistent_run.py --summary
python benchmarks/accuracy/consistent_run.py --summary --require-target
python benchmarks/accuracy/consistent_run.py --series followup --summary --require-target
python -m unittest discover -s benchmarks/accuracy
```

For inference, first follow the [earlier adapter recipe](../extractive/README.md#local-reproduction-on-apple-silicon) through the training step in its own environment. Keep the same MiniLM encoder, RoBERTa reader and adapter. The older 4B model is unnecessary for this profile. Provide `config.json`, `tokenizer.json` and both `model-*-of-00002.safetensors` shards from the pinned [MLX Community Qwen3.5 9B 4-bit checkpoint](https://huggingface.co/mlx-community/Qwen3.5-9B-MLX-4bit/tree/938d8919941c6e7efd3c7150eff7fe9d12afa631) under `$MODELS/Qwen3.5-9B-MLX-4bit`. The loader checks file hashes before loading. No weights are committed or fetched by the reader.

Use a separate Python 3.13 environment for the following commands. The contextual extra supplies its own MLX and tokenizer dependencies, which conflict with the older `mlx` and `evidence` extras. The evaluation ran locally on Apple silicon with 16 GB of shared memory. Run one worker at a time. Different MLX kernels or batch shapes can change borderline decisions.

```sh
python -m pip install './rust/sdk[contextual]' numpy==2.6.0 onnxruntime==1.32.0 mlx-metal==0.33.0
export HF_HUB_OFFLINE=1
python rust/sdk/tests/test_contextual.py
python benchmarks/accuracy/consistent_run.py "$MODELS" --check
python benchmarks/accuracy/consistent_run.py "$MODELS" --series followup --check
```

The replay checks which questions were exact, incorrect, unsupported or declined. It does not compare the text of incorrect answers. To evaluate another version without comparing snapshots, omit `--check`. The runner prints reports to standard output and counts to standard error. Any subsequent runs on these inputs are regressions.
