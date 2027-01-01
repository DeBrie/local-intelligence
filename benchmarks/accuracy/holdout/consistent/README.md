# Page-aware retrieval on three independent rounds

**None of the three rounds passed both targets.** Rounds A and B stayed under 1% unsupported. Round C missed both thresholds. Across the three rounds the reader declined 162 supported questions, including 141 indirect ones. All returned sentences on supported questions matched the correct document and page.
Each round needs at least 90% exact answers and fewer than 1% answers to unsupported questions. We report each round separately.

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

The [first-run log](first-run.txt) records the input manifest and reader file hashes. All nine collections ran in one invocation of the SDK at commit `fd1ad99`. No round was discarded.

### Errors worth checking

In Workshops row 19, a guest wants to give up a booking. The corresponding note describes how a different guest claims an available place. In Garden row 61 the question asks about selling an item to a shop. The note describes the shop selling it. These are near matches with a different direction of action. The index needs to distinguish who does what before it can safely increase coverage.

## Retrieval and verification

The [reader](../../../../rust/sdk/python/local_intelligence_sdk/_contextual.py) uses the same hashed MiniLM encoder and locally trained RoBERTa adapter as the [previous experiment](../extractive/README.md). It adds page context to ranking and uses a 4-bit Qwen3.5 9B model for verification. The local language model scores two tokens. It cannot supply any of the quoted text.

1. For each eligible sentence, compute the cosine similarity to the question for both the sentence and its page. Count shared distinct words between question and page and divide by the largest overlap in the collection, with a minimum denominator of one. Keep the top five sentences by the sum of both cosines and 0.1 times normalized overlap.
2. Run the reader on the question and each sentence. Discard nonfinite margins and margins below −10. Rank by the reader margin plus 30 times sentence cosine, 10 times page cosine and three times normalized overlap. Verify up to two candidates within eight points of the best.
3. Score the Yes minus No logit margin on whether the sentence answers every detail of the question. Decline candidates at or below −2. A margin of at least 4.5 stands on its own. For intermediate candidates, reverse the order and ask whether the question assumes anything unsupported. This time a No vote favors acceptance.
4. For these intermediate candidates, add 0.6 times the second margin and 0.04 times the reader margin to the first margin. Choose the highest finite score strictly above 1.07. These are heuristic scores. An unsupported detail can still slip through both checks.

### Development data

The earlier Verification and Extractive sets now count as development data. On those 1,500 supported questions, the correct sentence appeared among the five candidates 1,500 times. This checks retrieval alone. The reranker can discard the needed sentence and either verifier can make a mistake.

We explored score combinations on six earlier domains, Business, Finance, Manufacturing, Operations, Public services and Rental. An exploratory replay from cached candidate scores gave 498/600 exact with five unsupported answers at the chosen cutoff. A cutoff of zero gave 540/600 with 17 unsupported answers. These figures are calibration diagnostics. Candidate filtering order, batch shapes and numerical rounding can differ from the final SDK.

We also tried smaller entailment models, extra verifier examples, classifying the type of mismatch, asking for an offending phrase and comparing token probabilities under faithful and misleading question prompts. Some helped individual domains. None gave a reliable enough improvement across domains to justify the extra inference passes. We kept both main prompts and their cutoffs fixed for the blind run.

## How the blind rounds work

We fixed the [nine datasets](sha256.json) in commit `17590f4` before scoring. Each round uses three separately authored collections of 50 fictional English notes. Each author worked in a separate agent context without access to the code, earlier questions, predictions or the other sets. Each note has two sentences on one page. A light paraphrase asks about the first and an indirect question asks about the second. Each has a similar question with a missing or changed detail. This fixed sentence order and the limited variety of authors and documents can make the task easier than production search.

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

The summary and tests need no model files. The target check exits with status 1 if any round falls short.

```sh
python benchmarks/accuracy/consistent_run.py --summary
python benchmarks/accuracy/consistent_run.py --summary --require-target
python -m unittest discover -s benchmarks/accuracy
```

For inference, first follow the [earlier adapter recipe](../extractive/README.md#local-reproduction-on-apple-silicon) through the training step in its own environment. Keep the same MiniLM encoder, RoBERTa reader and adapter. The older 4B model is unnecessary for this profile. Provide `config.json`, `tokenizer.json` and both `model-*-of-00002.safetensors` shards from the pinned [MLX Community Qwen3.5 9B 4-bit checkpoint](https://huggingface.co/mlx-community/Qwen3.5-9B-MLX-4bit/tree/938d8919941c6e7efd3c7150eff7fe9d12afa631) under `$MODELS/Qwen3.5-9B-MLX-4bit`. The loader checks file hashes before loading. No weights are committed or fetched by the reader.

Use a separate Python 3.13 environment for the following commands. The contextual extra supplies its own MLX and tokenizer dependencies, which conflict with the older `mlx` and `evidence` extras. The evaluation ran locally on Apple silicon with 16 GB of shared memory. Run one worker at a time. Different MLX kernels or batch shapes can change borderline decisions.

```sh
python -m pip install './rust/sdk[contextual]' numpy==2.6.0 onnxruntime==1.32.0 mlx-metal==0.33.0
export HF_HUB_OFFLINE=1
python rust/sdk/tests/test_contextual.py
python benchmarks/accuracy/consistent_run.py "$MODELS" --check
```

The replay checks which questions were exact, incorrect, unsupported or declined. It does not compare the text of incorrect answers. To evaluate another version without comparing snapshots, omit `--check`. The runner prints reports to standard output and counts to standard error. Any subsequent runs on these inputs are regressions.
