# Tool routing on Banking77

This benchmark measures **which action is selected**. The SDK never executes the action. The six available tools all have empty arguments. The semantic router can decline a request. Separate closed-set tests require a selection. Neither experiment measures argument extraction, multi-step planning or safe automatic execution.

## SDK routing with abstention

The Rust `chat.tools` router embeds the original request and six tool descriptions with local MiniLM on the M4 CPU. It declines requests below the minimum cosine similarity or the minimum lead over the runner-up. Each policy allows the result `null`. The held-out split includes 240 supported examples and 2,840 queries belonging to the other 71 intents. Treat those as unsupported for this six-tool catalog. Some requests in related categories may also resemble an available tool.

| Policy | Similarity / lead | Selected on supported | Correct among those | Abstained on unsupported | Precision across all selections |
| --- | ---: | ---: | ---: | ---: | ---: |
| [Default](semantic.json) | 0.45 / 0.05 | 214/240 | 211/214 | 2,139/2,840 | 211/915 (23.1%) |
| [Cautious](cautious.json) | 0.70 / 0.10 | 145/240 | 145/145 | 2,795/2,840 | 145/190 (76.3%) |
| [Cautious with examples on 1.20.1](examples-1.20.1.json) | 0.70 / 0.10 | 168/240 | 168/168 | 2,829/2,840 | 168/179 (93.9%) |
| [Cautious replay on ONNX Runtime 1.32.0](cautious-1.32.0.json) | 0.70 / 0.10 | 149/240 | 149/149 | 2,797/2,840 | 149/192 (77.6%) |
| [Cautious with examples on 1.32.0](examples.json) | 0.70 / 0.10 | 171/240 | 171/171 | 2,828/2,840 | 171/183 (93.4%) |

Compare rows using the same runtime. Replaying the original cautious configuration with ONNX Runtime 1.20.1 reproduced the stored report exactly. With examples the same runtime reduced unsupported proposals from 45 to 11. The last two rows used ONNX Runtime 1.32.0 on the same M4 CPU. The example run used seven requests for each supported tool and three for each unsupported category, taken in file order from the separate Banking77 training split. No test prompts were supplied as examples. The SDK took the highest similarity within each group and applied the same cautious thresholds across groups. On 1.32.0 it missed 69 supported requests and proposed actions for 12 unsupported requests. This measures a known set of alternative intents. Unknown intents and different traffic mixes can change precision. The extra 255 embeddings increase first-request work and remain cached for the current catalog.

The original cautious policy run left 95 supported requests unanswered and made 45 selections for unsupported queries. The default policy left 26 supported requests unanswered and made 701 selections for unsupported queries. High accuracy on supported selections alone can conceal substantial false-call risk. Use confirmation or human review for consequential actions. Choose thresholds on separate development data representative of your intended traffic.

The JSON field `accuracy` counts abstentions on supported requests as misses. `macroF1` also penalizes selections from the unsupported row as false positives. `accuracyWhenSelected` measures correctness conditional on a supported request receiving a selection. `precisionAcrossAllCalls` includes selections on unsupported requests in the denominator. The router uses the same descriptions as the forced-choice experiment and needs no generative model here.

## Closed-set results

| Model and method | Platform | Correct | Accuracy | Macro F1 |
| --- | --- | ---: | ---: | ---: |
| [MiniLM nearest description](minilm.json) | Mac CPU | 231/240 | 96.25% | 0.962 |
| [Qwen2.5 0.5B Q4_K_M](qwen2.5-0.5b-instruct-q4_k_m.json) | Mac CPU | 154/240 | 64.17% | 0.570 |
| [Qwen2.5 0.5B Q4_K_M](qwen2.5-android-vulkan.json) | Android Vulkan | 154/240 | 64.17% | 0.570 |
| [SmolLM2 135M Q4_K_M](smollm2-135m-instruct-q4_k_m.json) | Mac CPU | 116/240 | 48.33% | 0.423 |
| [SmolLM2 135M Q4_K_M](smollm2-android-vulkan.json) | Android Vulkan | 116/240 | 48.33% | 0.415 |

Mac results use the debug Rust driver on Apple M4. Android results use the API 36 ARM64 emulator with host graphics, the release SDK library and the Kotlin test client. Both GGUF models achieved the same total correct count across platforms, with differences in their confusion matrices. Qwen missed all 40 refund requests on both platforms. Testing other descriptions, tool orderings or decision thresholds requires a separate development split to preserve an unbiased test.

## Protocol

Take all 40 held-out queries per intent from [Banking77 by Casanueva et al., PolyAI](https://github.com/PolyAI-LDN/task-specific-datasets/tree/master/banking_data), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The [runner](routing.py) verifies the SHA-256 of the entire test split and the six label counts before invoking the SDK. It uses the original query text. The fixed categories cover card activation, transfer cancellation, PIN changes, lost or stolen cards, refunds and account closure.

- **MiniLM** uses one English description per category. Take the nearest description by dot product of normalized 384-dimensional SDK embeddings. This closed-set classifier always picks a label.
- **GGUF** uses the same descriptions, fixed tool order, embedded template and greedy constrained decoding with a 48-token budget. Each `chat.tools` result must select one of the six names and return empty arguments. Malformed results or partial runs fail evaluation. Android also checks the requested provider before accepting the report.

The aggregate JSON files contain the dataset and weight hashes and a confusion matrix. Rows are ground truth. Columns are predictions. Accuracy divides correct predictions by 240. Macro F1 averages the six per-label F1 scores. A valid structured response can still select the wrong tool. Six of MiniLM's nine mistakes were refund requests routed to transfer cancellation. Require confirmation before performing consequential actions.

## Reproduce

From the repository root, prepare the [MiniLM model and ONNX Runtime](../README.md#reproduce). Use a trusted local instruction GGUF file with the same digest as the report. Keep the downloaded CSV outside version control.

```sh
mkdir -p tmp/accuracy
curl -fL 'https://raw.githubusercontent.com/PolyAI-LDN/task-specific-datasets/57ec275d8078af65b7731c2a98be812d844a6d6b/banking_data/test.csv' -o tmp/accuracy/banking.csv
curl -fL 'https://raw.githubusercontent.com/PolyAI-LDN/task-specific-datasets/57ec275d8078af65b7731c2a98be812d844a6d6b/banking_data/train.csv' -o tmp/accuracy/banking-train.csv
cargo build --locked --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features language,chat --example parity
runner=benchmarks/accuracy/tools/routing.py
driver=rust/target/debug/examples/parity
python3 "$runner" --csv tmp/accuracy/banking.csv --driver "$driver" --method semantic --model dist/parity/language/minilm
python3 "$runner" --csv tmp/accuracy/banking.csv --driver "$driver" --method cautious --model dist/parity/language/minilm
python3 "$runner" --csv tmp/accuracy/banking.csv --train tmp/accuracy/banking-train.csv --driver "$driver" --method examples --model dist/parity/language/minilm
python3 "$runner" --csv tmp/accuracy/banking.csv --driver "$driver" --method embed --model dist/parity/language/minilm
python3 "$runner" --csv tmp/accuracy/banking.csv --driver "$driver" --method chat.tools --model "$LI_CHAT_MODEL"
```

For Android, install the [Vulkan test APK](../../../sdks/tests/README.md#sustained-android-inference). This command stages only the GGUF file and test requests in an isolated app-private directory, runs the Kotlin client and removes the directory afterward. Change the policy to `cpu` to check the Android CPU path.

```sh
python3 "$runner" --csv tmp/accuracy/banking.csv --android-serial "$ANDROID_SERIAL" --policy vulkan --method chat.tools --model "$LI_CHAT_MODEL"
```
