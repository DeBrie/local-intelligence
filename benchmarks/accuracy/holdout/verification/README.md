# Can an extractive reader verify a retrieved sentence?

See the [follow-up experiment](../extractive/README.md) for a trained local reader and fresh independent questions.

**The experimental filter returned the exact sentence for 80 of 300 supported questions and answered 3 of 300 unsupported questions.** The target is at least 180 correct answers and at most two unsupported answers on a set this size. The more permissive threshold reached 150 correct but produced 13 unsupported answers. Keep strict abstentions visible when offering the [optional reviewer](../../../../sdks/examples/private_documents/README.md).

## First run on independently written questions

Three agents worked separately without the implementation, earlier examples or each other's questions. Each wrote 50 English notes with two statements, one light paraphrase of the first statement, one indirect question about the second and a close unsupported alternative for each. All 600 question strings are distinct. These are synthetic data. Some scenarios resemble earlier material, including a library lending sewing machines. These results cannot predict performance on customer data or across languages.

The baseline uses strict lexical answers on main at `fbdd63f`. The experiments below retain strict responses and simulate returning **one complete source sentence** after an abstention when the model score exceeds its frozen threshold. A match requires the annotated document ID, page and exact sentence. No method returned an incorrect citation on a supported question. The experiment gives no credit for a retrieved passage, phrase or generated answer.

| Decision rule | Exact / 300 | Light / 150 | Indirect / 150 | Unsupported answers / 300 |
| --- | ---: | ---: | ---: | ---: |
| Strict baseline | 17 (5.7%) | 17 | 0 | 0 |
| Strict plus QNLI and reader | 30 (10.0%) | 29 | 1 | 0 |
| Also require the combined entailment score | 80 (26.7%) | 73 | 7 | 3 (1.0%) |
| Same models at the coverage threshold | 150 (50.0%) | 116 | 34 | 13 (4.3%) |

| Source set | Gold sentence in first three / 100 | Strict exact | Combined exact | Combined unsupported / 100 |
| --- | ---: | ---: | ---: | ---: |
| [Public services](services/documents.json) | 100 | 4 | 26 | 2 |
| [Business](business/documents.json) | 100 | 4 | 30 | 1 |
| [Healthcare operations](operations/documents.json) | 97 | 9 | 24 | 0 |

The first three candidates contained the gold sentence for 297 of 300 positives. Ranking always returned candidates for negatives too. In one successful case the reader connected a question about challenging a laundry bill to a five-working-day dispute window. The three unsupported questions asked about the boundary **between individual plots**, **total** seating capacity and the **remaining balance**. Their paired statements described a boundary between age groups, seats per table and money already paid. Future verification should check the requested quantity and scope explicitly before quoting. These sets now serve as regression cases.

## How the experiment works

[verification.py](../../verification.py) builds a separate in-memory matrix for each set, splitting on whitespace after sentence punctuation. It computes cosine similarity from mean-pooled multilingual MiniLM embeddings. For each of the top three sentences it adds the ELECTRA QNLI logit to the best RoBERTa contiguous span score minus its no-answer score. Spans contain at most 32 tokens from the sentence. DeBERTa compares the winning sentence to the original question followed by the proposed phrase. Its entailment logit minus the larger of contradiction and neutral is added to the winning score. This is a heuristic. The question and phrase can be ambiguous and the score is not a probability.

The [thresholds](thresholds.json) were frozen before opening the three sets. Development used 800 positives and 800 negatives from [General, Natural, X, Y, P, Q, T and Scope](../semantics/README.md). For both risk thresholds we excluded the sixth highest negative score and everything below it. The coverage experiment excluded the 481st highest correctly sourced positive score and below, targeting 480 of 800 from the model alone. Strict answers take priority in all three simulations. The [first run](results.json) records zero-based question indices, including unsupported answers and wrong citations. Replays use identical inputs. The 300 negatives provide limited precision near 1%.

The SDK's assisted reviewer uses the same scoring code on up to three search hits from the encrypted collection. It skips likely masks and incomplete sentences. Its search space differs from the full-note matrix above. **The reported numbers describe the experiment.** The reviewer only offers an unverified highlight and never converts a search result into a strict answer. No question aliases, generation, OCR or PII masking were used in this measurement. All annotated notes are single-page.

## Offline replay

Use the Python SDK from this checkout on an arm64 Mac. The run used Python 3.13, NumPy 2.6.0, tokenizers 0.22.2 and ONNX Runtime 1.32.0 with two CPU threads. Review each checkpoint and its terms before provisioning. In each subdirectory of `$MODELS`, place that revision's `tokenizer.json` and the named graph from `onnx/` directly alongside each other. The [loader](../../../../rust/sdk/python/local_intelligence_sdk/evidence.py) verifies both hashes. No models or customer documents are in the report.

| Directory and pinned revision | Graph |
| --- | --- |
| [paraphrase-multilingual-MiniLM-L12-v2](https://huggingface.co/Xenova/paraphrase-multilingual-MiniLM-L12-v2/tree/2c4055b12046f11709e9df2c122e59ffbdc2f900) | `model_int8.onnx` |
| [qnli-electra-base](https://huggingface.co/cross-encoder/qnli-electra-base/tree/c7dea87c98b2269a935686c31336e97e837cbbeb) | `model_qint8_arm64.onnx` |
| [roberta-base-squad2-ONNX](https://huggingface.co/onnx-community/roberta-base-squad2-ONNX/tree/6d1aeed784b6386659454d3be72de76fad8b73db) | `model_int8.onnx` |
| [nli-deberta-v3-small](https://huggingface.co/cross-encoder/nli-deberta-v3-small/tree/fa2804872c3b4bd748f38c0185cc85775361e735) | `model_qint8_arm64.onnx` |

From the repository root in an isolated Python environment, install dependencies before disconnecting. The two replay commands do not update snapshots.

```sh
python -m pip install './rust/sdk[evidence]' numpy==2.6.0 tokenizers==0.22.2 onnxruntime==1.32.0
python benchmarks/accuracy/verification.py "$MODELS" --calibrate --check
python benchmarks/accuracy/verification.py "$MODELS" --check
python -m unittest discover -s benchmarks/accuracy
```
