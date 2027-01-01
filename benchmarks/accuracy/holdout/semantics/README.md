# Strict answers on unseen paraphrases

**On the final 200 unseen supported questions, exact answers increased from 7 to 8. Both builds declined all 200 unsupported questions.** The independent authors wrote synthetic English questions without reading the implementation, prior cases or each other's questions. All 3,296 new questions were distinct from each other and the earlier suites. No weights changed. Strict answers still require a supporting sentence. A search hit or a high reranker score never earns credit.

## Results

Each document set contains 50 notes with two self-contained statements each. One paraphrase and one close unsupported question accompany each statement. Each set is indexed separately. A correct answer must match the annotated document, page and entire original sentence. The 48 contrast pairs use one sentence per index to test each reversal in isolation.

| Question set | Supported | Before | First run | Current replay | Unsupported declined on replay |
| --- | ---: | ---: | ---: | ---: | ---: |
| [P](p/documents.json), [Q](q/documents.json) · indirect everyday and factual questions | 200 | 6 | 6 | 8 | 200/200 |
| [R](r/documents.json), [S](s/documents.json) · everyday policies and events | 200 | 1 | 1 | 6 | 200/200 |
| [T](t/documents.json) · varied actions with explicit participants | 100 | 37 | 42 | 52 | 100/100 |
| [U](u/documents.json), [V](v/documents.json), [W](w/documents.json) · processes, services and organizations | 300 | 35 | 39 | 48 | 300/300 |
| [X](x/documents.json), [Y](y/documents.json), [Z](z/documents.json) · light and indirect paraphrases | 300 | 48 | 51 | 52 | 300/300 |
| [Contrasts](contrast.json) · near misses | 48 | 12 | 12 | 15 | 48/48 |
| [Methods](methods/documents.json) | 100 | 3 | 4 | 7 | 100/100 |
| [Mixed](mixed/documents.json) | 100 | 2 | 2 | 2 | 100/100 |
| [Scope](scope/documents.json) | 100 | 35 | 42 | 43 | 100/100 |
| [General](general/documents.json) | 100 | 4 | 4 | 4 | 100/100 |
| [Natural](natural/documents.json) | 100 | 3 | 4 | 4 | 100/100 |
| **All new sets** | **1,648** | **186** | **207** | **241** | **1,648/1,648** |

[Before](baseline.json) records the local full SDK at the start of this round. [First run](first.json) records what each set returned when first opened. P, Q and the contrasts were diagnostics on the original build.

Across the 14 sets held back for first use, the successive builds answered 189 of 1,400 supported questions, up from 168 on the original build. Both gave seven unsupported answers. This comparison combines different builds. The final replay on those same sets yielded 213 exact answers and no unsupported answers. Methods and Mixed produced 6 exact answers out of 200 on first use. Those misses led to extra checks for named implements and time or place qualifiers that change position. Scope tested moved qualifiers. On its first run, four questions with reversed participants were answered and one valid answer about a rescheduled event was lost. The role checks now apply after a leading qualifier, and the five cases pass.

General and Natural were withheld until the last build was frozen. General tests structural paraphrases. Natural includes harder indirect wording. The [current replay](results.json) uses that same build across all sets. Reports list correctly answered questions and incorrect responses. Remaining supported questions were declined.

The original build gave 13 unsupported answers across the new sets. One used a word from a purpose clause as a modifier of the object. Others swapped the participants, the cause and effect, or the beginning and end of an event. On first use there were five false answers on the contrasts, one each on P and R, two on T and four on Scope. The first runs on W and X each lost a previously correct answer about a means or ingredient. The current build recovered both.

Across all new examples, the revised SDK returned 241 exact answers, up from 186. On the [earlier suites](../paraphrases/README.md) it returned 586, up from 560. Together these replays yielded **827 of 3,843 supported answers**, up from 746, and **3,777 of 3,777 correct abstentions**. No previously correct answer was lost. These combined numbers include examples used in development. They are regression results.

## What changed

The latest replay gained five answers on W for staff and facility counts. The questions informed the change, so the first-run scores stay unchanged. Matching requires the same organization, item and qualifications. A per-show staffing level does not establish a total headcount.

The local matcher checks the participants, action, tense, object and requested detail across changes in voice or word order. It recognizes some completed events described by nouns, for example an inspection by a technician. It distinguishes the payer from the payee and a loan from a gift. It checks which task a tool or material was used for. The SDK still quotes the original sentence verbatim.

Coverage varies substantially. Explicit actors and familiar constructions work best. On P and Q the latest build still declined 192 of 200 supported questions. Strict mode frequently misses indirect descriptions, references to another sentence, unfamiliar vocabulary and questions that require background knowledge. Zero observed unsupported answers on these examples does not establish the same precision for other documents or languages.

## Reproduce locally

With cached dependencies, run these commands from the repository root.

```sh
cargo build --offline --locked --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features full --example parity
cargo test --offline --locked --manifest-path rust/Cargo.toml -p local-intelligence-retrieval --tests
python3 benchmarks/accuracy/semantics.py --check
python3 benchmarks/accuracy/paraphrases.py --check
python3 -m unittest discover -s benchmarks/accuracy
```

For each newly answered question in the document sets, the live check also runs seven changes to the evidence, such as making the statement conditional or describing a previous policy. The live check covers 329 such changes for 47 newly answered questions. Separate local runs verified all 182 changes for the 26 gains in the earlier suites. The [driver](../../semantics.py) checks citation fidelity, every unsupported question and retention of each prior correct answer. Pass `--driver` to compare an existing local SDK executable. The [earlier suites](../paraphrases/README.md#run-locally) have separate replay commands.
