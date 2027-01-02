# Which models should we test next?

Start with Qwen2.5 0.5B for GGUF chat. The [managed catalogue](../../sdks/MODELS.md#use-a-managed-gguf-file) already pins the weights. The [closed-set tool test](../accuracy/tools/README.md#closed-set-results) recorded 154/240 correct selections, compared with 116/240 for SmolLM2 135M. Qwen missed every refund request. That limits the case for changing defaults. These were Mac and emulator tests.

## Proposed acceptance criteria

1. **Distribution.** Record the publisher, immutable revision, exact quantisation, SHA-256 and size for every file. Review the terms for the original checkpoint, conversion, tokenizer, voice, projector and evaluation data. Include required notices. Keep gated candidates out of unattended downloads pending review.
2. **Quality.** Freeze cases before selecting a model. Compare against the current baseline on identical inputs. Report total and per-category results, including unsupported requests, errors and empty responses. A candidate for default must match or improve the baseline on the primary metric and pass the failure checks below.
3. **Memory.** For each OS, record the lowest tested physical RAM tier that passes, the app's idle footprint, peak during load and generation, and memory after unloading. Record context length, image size or audio window, backend and app build. Report an unknown minimum until measured. Neither a download size nor host RSS establishes a phone requirement.
4. **Device behaviour.** Test an offline release build on a physical iPhone and Android phone per advertised tier. Require three successful load, run, cancel, unload and reload cycles, no memory termination or thermal safety stop, and a 60-second baseline followed by 180 seconds of sustained work. Verify CPU fallback, record effective placement and test the app's memory-pressure path. Keep failed attempts with the successful runs.

## Candidate assessment

| Candidate and terms to review | Current evidence and next quality check | Device requirement to test |
| --- | --- | --- |
| [Qwen2.5 0.5B Instruct GGUF](https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct-GGUF), Apache 2.0 | Opt-in Q4_K_M, 491 MB. Compare held-out chat correctness, tool macro F1 and false calls against SmolLM2. Require no increase in false calls. | GGUF-enabled arm64 builds, CPU and Metal or Vulkan. Measure short and long contexts. |
| [Gemma 3 1B IT](https://huggingface.co/google/gemma-3-1b-it), Gemma terms | Candidate only. Select a pinned conversion after review. Use the same chat and refusal checks as Qwen. | Verify template, end tokens and peak memory at the same context length as Qwen. |
| [Llama 3.2 1B Instruct](https://huggingface.co/meta-llama/Llama-3.2-1B-Instruct), Llama 3.2 terms | Candidate only. Review access and attribution before choosing a conversion. Test each proposed language separately. | Check tokenisation, cancellation and repeated CPU loads before offload. |
| [Whisper tiny.en](https://huggingface.co/openai/whisper-tiny.en), Apache 2.0 on this card | Needs a compatible decoder. Compare corpus WER against Wav2Vec2 on clean, noisy and accented English. Require no speech on silence fixtures. | Include decoder cache and audio buffers in the peak. Measure real-time factor with fixed clip lengths. |
| [Kokoro 82M v1](../../sdks/models/audio/README.md), Apache 2.0 export | Existing INT8 and UINT8 packages. Use blinded listening for intelligibility and pronunciation on the same voice and text. Reject silent or clipped output. | Measure time to first audio, real-time factor and peak memory for each voice and quantisation. |
| [SmolVLM 256M Instruct](../../sdks/VISUAL.md), Apache 2.0 | Existing opt-in Q8 model and projector test. Measure exact answers on fixed images and false object claims on negative controls. | Require a vision-enabled build and matching projector. Include decoded images and projector in the peak. |

These are evaluation proposals. None of these entries has a verified phone RAM minimum from this suite.

## Engineering order

- **P0** Ship reproducible mobile GGUF packages with offline loading and cancellation tests. Publish the exact model and device evidence alongside the catalogue.
- **P1** Use sustained runs and quality checks to select CPU, GPU or NPU with fallback. Validate MLX across Apple bindings and LiteRT-LM and QNN on supported Android hardware. Measure KV and prompt cache hits separately from fresh contexts, then test eviction and automatic unloading under memory pressure.
- **P2** Evaluate speculative decoding and additional low-bit engines once the baseline is reproducible. Report changed weights, draft-model overhead and quality separately.
