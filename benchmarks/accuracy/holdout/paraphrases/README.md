# Strict answers on independently written questions

See the [latest semantic evaluation](../semantics/README.md) for new independent questions. The first-run results below are historical. The replay column uses the current local SDK.

Strict mode now checks more ways of expressing who did something, when and where it happened, how many items were involved and how long a rule applies. It still returns a quoted sentence or declines the question. It uses the local retrieval crate, with no model downloads or changes to the weights.

**On the final two independent sets, the original build answered 9 of 200 supported questions and the revised build answered 11. Both declined all 200 unsupported questions.** This small gain was confined to one set. The revised build still missed 189 supported questions. Use search to inspect the evidence when strict mode declines a question.

## How the questions were used

Separate authors created synthetic English documents and questions without access to the implementation or each other's examples. Each document has two supported questions and two nearby unsupported ones. None of the 2,360 questions repeats a question from the 1,964 earlier cases. Each set is indexed separately. A correct answer requires the annotated document, page and complete verbatim sentence. A recommendation or search hit never counts.

The [baseline](baseline.json) uses the local SDK before this round. The [first results](first.json) record the initial build tested on each set. A and B were diagnostics. C through N were held back in successive rounds. Once a result informed development, that set became a regression test. The [replay](results.json) uses the same current binary on every set. First results are from different builds, so they do not estimate the performance of one fixed release.

| Sets | Supported | Baseline exact | First exact | Replay exact | Unsupported declined on first run | Unsupported declined on replay |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [A](a/documents.json) and [B](b/documents.json) · diagnostics | 120 | 5 | 5 | 13 | 120/120 | 120/120 |
| [C](c/documents.json) and [D](d/documents.json) · everyday instructions | 120 | 2 | 2 | 5 | 120/120 | 120/120 |
| [E](e/documents.json), [F](f/documents.json) and [G](g/documents.json) · policies and factual lookups | 240 | 22 | 24 | 35 | 240/240 | 240/240 |
| [H](h/documents.json), [I](i/documents.json) and [J](j/documents.json) · factual, policy and targeted questions | 300 | 29 | 45 | 59 | 298/300 | 300/300 |
| [K](k/documents.json) and [L](l/documents.json) · mixed and lighter rewordings | 200 | 18 | 17 | 21 | 200/200 | 200/200 |
| [M](m/documents.json) and [N](n/documents.json) · final confirmation | 200 | 9 | 11 | 19 | 200/200 | 200/200 |
| **All sets** | **1,180** | **85** | **104** | **152** | **1,178/1,180** | **1,180/1,180** |

Across the successive blind runs C through N, exact answers increased from 80 to 99 of 1,060. The largest gain was on J, which deliberately tested the supported question types and kept the participants and qualifiers explicit. It rose from 17 to 30 of 100 on first use. More extensive paraphrases, substitutions that require background knowledge, and questions combining several facts still frequently lead to abstention.

Two unsupported questions on H received answers on both the baseline and the first run. In both cases the number described objects, while the question asked how many people performed the action. On K the baseline also cut a supporting sentence short at a clock abbreviation. The first revised build abstained there and lost a separate answer that mentioned both a survey year and a quantity. The replay fixes all four cases. It also rejects times that only apply to a different group.

## Regression checks

The [earlier sets](../reliability/README.md) rose from 421 to 434 exact answers out of 1,015. Across all sets the current SDK returned **586 exact answers out of 2,195 supported questions**, up from 506. It declined **2,129 of 2,129 unsupported questions**. No previously correct answer was lost. These are regression results after development.

The [32 count pairs](counts.json) are separate checks. Each sentence is indexed alone. The baseline gave 20 correct answers and incorrectly answered 11 of the paired unsupported questions. The final build answered all 32 supported questions and declined all 32 unsupported ones. The [Rust regression tests](../../../../rust/retrieval/tests/slots.rs) also include 64 adversarial negatives, covering conditional claims, deadlines mistaken for people, subject reversal and other scope errors.

## Run locally

With the workspace dependencies already cached, run from the repository root.

```sh
cargo build --offline --locked --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features full --example parity
cargo test --offline --locked --manifest-path rust/Cargo.toml -p local-intelligence-retrieval --tests
python3 benchmarks/accuracy/paraphrases.py --check
python3 -m unittest discover -s benchmarks/accuracy
```

Use `--driver` to select a different local parity executable. The live check verifies citation fidelity, every unsupported question, retention of each previously correct answer, the count pairs and the full replay snapshot. The earlier checks have [separate reproduction steps](../reliability/README.md#reproduce-locally).
