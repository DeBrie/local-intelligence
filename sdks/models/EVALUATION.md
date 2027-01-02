# Model evidence and selection

Use [compatibility](../MODELS.md#budget-for-working-memory) to screen individual packages. These are engineering checks for choosing a mobile model. No row establishes a measured minimum RAM requirement or a general quality ranking.

| Candidate and terms to review | Available evidence | Decision and next quality check |
| --- | --- | --- |
| [SmolLM2 135M Q4_K_M conversion](https://huggingface.co/bartowski/SmolLM2-135M-Instruct-GGUF), Apache 2.0 | 116/240 on [six Banking77 intents](../../benchmarks/accuracy/tools/README.md#closed-set-results) on Mac CPU and Android emulator Vulkan | Opt-in GGUF smoke fixture. Keep INT8 as the portable default. |
| [Qwen2.5 0.5B Q4_K_M](https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct-GGUF) and [Qwen3 0.6B Q8_0](https://huggingface.co/Qwen/Qwen3-0.6B-GGUF), Apache 2.0 | Qwen2.5 scored 154/240 in that test, including 0/40 refunds. Qwen3 has a [generation test](../../rust/sdk/src/models.rs) only. | Opt-in GGUF. Report per-intent recall, abstention and unsupported calls before using either to route actions. |
| [Gemma 3 1B IT](https://huggingface.co/google/gemma-3-1b-it), Gemma terms | Gated source. No reviewed conversion or device run in this inventory. | Exclude from automatic installation. Review access, usage terms and conversion provenance. Evaluate the same held-out intents and chat prompts. |
| [Llama 3.2 1B Instruct](https://huggingface.co/meta-llama/Llama-3.2-1B-Instruct), Llama 3.2 Community License | No pinned package or device run. A llama.cpp build alone proves no checkpoint compatibility. | Exclude pending licence, attribution and acceptable-use review. Check chat templates, stop tokens and held-out prompts. |
| [Whisper tiny.en](https://huggingface.co/openai/whisper-tiny.en), model card lists Apache 2.0 | The [current English transcriber](audio/README.md) is Wav2Vec2. No verified Whisper decoder package or word error rate here. | Candidate only. Pin the export and tokenizer. Compare word error rate on identical clean, noisy and silent clips. Count hallucinated words during silence separately. |
| [Kokoro 82M](https://huggingface.co/hexgrad/Kokoro-82M), Apache 2.0 | [INT8 and UINT8](audio/README.md) share four voices. [Parity checks](../tests/parity.py) include a short transcription round trip. | Keep INT8 as the speech default. Check listener-rated intelligibility and errors on names, numbers and dates per voice before switching. |
| [SmolVLM 256M](https://huggingface.co/HuggingFaceTB/SmolVLM-256M-Instruct), Apache 2.0 | The [paired Q8_0 test](../tests/gguf.py) checks one animal image, streaming and cancellation. | Opt-in with a matching projector. Compare held-out object, counting and absent-object questions and report hallucination rates. |

## Before changing a default

1. Pin the publisher or converter revision and every file's size and digest. Review the exact conversion, tokenizer, voice and projector terms separately. Preserve applicable licences, attribution and notices. See the [CDN audit](CDN-LICENSES.md).
2. Freeze prompts, labels, splits and decoding settings before comparing. Record sample counts and results by task and subgroup. Require at least the incumbent's held-out accuracy and no increase in false calls or word error rate for the intended task. Keep missing or inconclusive results opt-in.
3. On the lowest supported physical iPhone and Android configuration, use a release build, check the selected provider and repeat cold load, generation, cancellation and unload. Measure the application's peak memory at the declared context and input limits under pressure. Require completion within the app budget without process termination. Record sustained throughput, battery change and thermal state separately. A simulator can validate packaging only.

To check the catalogue offline, run `python3 -B sdks/models/test_cdn.py`. For the two new GGUF packages use a local copy of the exact [pinned files](../../rust/sdk/src/catalog.json).

```sh
export LI_SMOLLM_GGUF="$PWD/dist/benchmarks/smollm2-135m-instruct-q4_k_m.gguf"
cargo test --manifest-path rust/Cargo.toml --locked -p local-intelligence-sdk --lib verify_local_smollm_gguf -- --ignored
```

The test corrupts a temporary copy and checks that verification rejects it. For image inference, follow the [native vision test](../VISUAL.md#ask-about-an-image-with-the-native-sdk). It verifies the matching projector and model, loads the decoder and checks the streamed answer and unload.
