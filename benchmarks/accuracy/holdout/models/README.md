# Initial learned-model evaluation

See [current results and reproduction steps](coverage.md) for the updated SDK. The tables below describe the original model comparison. They use the historical baseline reports.

Three agents wrote separate sets of synthetic English questions and messages without inspecting the implementation or one another's examples. No model was trained on these sets. We used the first two sets to compare candidate privacy models, then evaluated the chosen configuration on **Confirmation**. Keep these cases out of future training. The earlier [regression suites](../README.md) now include training examples.

## Searching for paraphrases

The new classifier estimates whether the top highlighted sentence supports the question. Its only action is to flag a candidate for a person to read. We separately tested the existing strict answer operation. A correct highlight requires the exact sentence, document and page. The [evaluator](../../model_review.py) verifies the passage and UTF-16 range for every hit.

| Questions and reports | Strict correct | Correct passage in first three | Exact first highlight | Correct recommendations | Incorrect recommendations | Unsupported questions |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [Independent](independent/documents.json) · [results](independent/baseline-semantic.json) | 1/40 | 39/40 | 24/40 | 2 | 0 | 40 |
| [Transfer](transfer/documents.json) · [results](transfer/baseline-semantic.json) | 0/32 | 32/32 | 13/32 | 4 | 0 | 32 |
| [Confirmation](confirmation/documents.json) · [results](confirmation/baseline-semantic.json) | 0/30 | 30/30 | 18/30 | 1 | 0 | 30 |

All 102 unsupported questions returned search hits. Strict mode declined all of them and none received a recommendation. All seven recommendations were correct and came after a strict abstention. **Seven recommendations are too few to establish reliable precision on new material.** The classifier left 95 answerable questions without a recommendation. Keep the source available for manual inspection even when the classifier declines.

The [training script](../../learn_semantic.py) used 732 eligible examples from 896 earlier questions. For each question it used MiniLM and MS MARCO followed by logistic regression on passage and sentence scores, competing passages, question and answer features and changes in scores when individual query terms were removed. The target is a correct top highlight. With one previous suite held out in turn, 100 of 103 recommendations were correct at a cutoff of 0.90. Those suites informed feature and cutoff choices. The [initial independent](independent/first-semantic.json) and [transfer](transfer/first-semantic.json) runs used preliminary coefficients. We regenerated weights from the published training script before confirmation. This reduced recommendations on the first two sets from seven to six.

## Redacting unstructured messages

We compared BERT with enhanced rules against the same policy plus the [local sequence model](../../learn_pii.md). One exposed UTF-16 unit fails the entire private value. Overlap with any redaction loses the public phrase. A control is a message without a labeled private value.

| Messages and reports | Private values masked | Messages with leaks | Public phrases intact | Controls changed |
| --- | ---: | ---: | ---: | ---: |
| [Independent](independent/masking.json) · [results](independent/baseline-privacy.json) | 27 → 41 of 50 | 21 → 7 | 76 → 76 of 80 | 3 → 3 of 20 |
| [Transfer](transfer/masking.json) · [results](transfer/baseline-privacy.json) | 31 → 41 of 44 | 13 → 3 | 50 → 48 of 60 | 11 → 12 of 20 |
| [Confirmation](confirmation/masking.json) · [results](confirmation/baseline-privacy.json) | 27 → 39 of 49 | 19 → 9 | 58 → 56 of 60 | 3 → 5 of 20 |

The initial model trained solely on Nemotron-PII covered [37/50](independent/first-privacy.json) and [41/44](transfer/first-privacy.json). We added 310 older conversational examples to training. That improved coverage on the first set, with a small cost on the longer corpus sample below. The confirmation set still had nine leaking messages and five changed controls. Inspect original and masked text locally before sharing.

## Longer corpus checks

The [offline audit](../../audit_pii.py) uses 1,000 records per row. The model did not train on either sample. The short sample uses previously unused records. The long sample is an earlier regression set. The training and evaluation records come from the same synthetic corpus and can share wording. These scores cannot predict performance on customer messages.

| Prose sample | Private values masked | Messages with leaks | Unlabelled units masked |
| --- | ---: | ---: | ---: |
| Short, offset 2,000 · [before](before-prose.json) · [after](combined-prose.json) | 5,911 → 6,392 of 6,466 | 391 → 67 | 4,225 → 4,708 |
| Long, offset 11,500 · [before](../nemotron/enhanced-long-prose-11500.json) · [after](combined-long.json) | 6,703 → 7,743 of 7,891 | 593 → 106 | 8,208 → 9,416 |

The initial corpus-only model left leaks in [66 short records](after-prose.json) and [97 long records](after-long.json). Occupations accounted for 84 of the 148 private values the combined model missed on the long sample. An unlabelled unit can be punctuation, ordinary text or a missed annotation.

## Initial setup

Use the [offline SDK setup](../README.md#reproduce) and the pinned model files listed in [evaluate.py](../../evaluate.py). Set the environment variables below to your existing local files. The semantic model is built into the SDK. Refitting it additionally requires NumPy. The PII trainer requires Python 3.11+, DuckDB, Rust and the cached Parquet file. The tests perform no downloads.

```sh
export LI_MINILM="$PWD/dist/parity/language/minilm"
export LI_RERANKER="$PWD/dist/parity/language/ms-marco"
export LI_ENTITY_MODEL="$PWD/tmp/learn-pii/model.bin"
export PARITY="$PWD/rust/target/debug/examples/parity"
export PII_DATA="$PWD/tmp/accuracy"
cargo build --offline --locked --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features full --example parity
python3 benchmarks/accuracy/learn_pii.py --output "$LI_ENTITY_MODEL"
python3 benchmarks/accuracy/learn_semantic.py --check
# Compare the current SDK against its regression snapshots.
for suite in independent transfer confirmation; do
  python3 benchmarks/accuracy/model_review.py semantic --suite "$suite" --check
  python3 benchmarks/accuracy/model_review.py privacy --suite "$suite" --check
done
```

The earlier prose reports used the original rule set. Use the [current mixed sample](coverage.md) for the revised detector.
