# Strict document answers

This offline regression benchmark asks 44 hand-written English questions about five synthetic documents covering a lease, museum, device manual, rail service and subscription plans. It exercises the [strict answer mode](../../../rust/retrieval/README.md#strict-answers-with-verbatim-citations) of the native Rust SDK. The fixture and labels are public development examples.

## Results

The [measured run](results.json) answered 17 of 18 answerable questions correctly (94.4%) and abstained on all 26 questions without sufficient evidence. Every returned quote matched both its cited source and the expected evidence.

| Expected behavior | Questions | Correct answers | Abstentions | Unsupported answers |
| --- | ---: | ---: | ---: | ---: |
| Answer from the document | 18 | 17 | 1 | 0 |
| Abstain on masked text | 6 | 0 | 6 | 0 |
| Abstain on missing numerical or time details | 9 | 0 | 9 | 0 |
| Abstain on missing information | 5 | 0 | 5 | 0 |
| Abstain when terms refer to different facts | 6 | 0 | 6 | 0 |

All 17 citations matched the source document, page, chunk and verbatim text. Two regression cases previously produced misleading answers. The filter mistook a guidebook price for an archive fee and an exit number for a seat count. The current run abstained on both. All six redactions produced the `masked` reason.

The [previous run](before.json) missed the color of a switch. Strict mode now accepts “blue” when it describes the switch. It still abstains on a question about lost luggage because the page refers to a lost property desk. See [fresh questions and the privacy audit](../holdout/README.md) for testing across other documents.

## Reproduce

From the repository root, use Python 3.10+ and a built Rust SDK driver. The offline build requires cached Cargo dependencies. No model files or downloaded datasets are needed.

```sh
cargo build --offline --locked --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features full --example parity
python3 benchmarks/accuracy/strict/strict_qa.py --check
python3 -m unittest discover -s benchmarks/accuracy/strict
```

Use `--driver PATH` for another build. Omit `--check` to print the measured JSON alone. The comparison fails on any changed counts or failure examples, including improvements. Review those decisions before replacing the baseline.

## Scoring and limits

[The fixture](cases.json) labels each question with a category. Positive rows also specify the one accepted document ID, one-based page and exact sentence. All other rows require abstention. Each run ingests all reviewed pages into one temporary SQLite database, with one chunk per page, then requests lexical `rag.answer` using `answerMode: "strict"` and default limits. The driver performs no generation, embedding or reranking.

A valid abstention has `no_match`, a null answer and zero sources. Every returned answer must reproduce its numbered sources exactly. Citation fidelity checks the quote against the designated page and chunk of the indexed document. Support additionally requires every quote to match the labeled evidence for that question. A quote on an unanswerable item is always unsupported, even when perfectly copied.

These examples test known failure modes of a conservative word filter. They do not measure performance on real documents, OCR errors, contradictory passages, long chunks, other languages or neural retrieval. The small, hand-written sample cannot establish a general error rate.
