# Portable chat

Use [device-aware setup](../../MODELS.md#choose-a-chat-model-for-the-device) to select between SmolLM2 Instruct INT8 models with 135M and 360M parameters. A 1.7B model is available by explicit ID. They share the tokenizer and 8,192-token context. The 360M model uses 80 KiB of attention cache per token. The 1.7B model uses 384 KiB per token, with both old and new caches held during generation. The instructions below exercise the compact fixture.

Build with the Rust SDK's `portable-chat` feature, or use `full`. This backend runs the [SmolLM2-135M-Instruct](https://huggingface.co/HuggingFaceTB/SmolLM2-135M-Instruct) quantized ONNX graph on the CPU. The model card lists Apache 2.0. Run the following command at the repository root with Python 3 and curl to install about 133 MiB from the [Local Intelligence CDN](https://cdn.localintelligence.dev/models/smollm2-135m-instruct-int8/latest/metadata.json). Keep LICENSE.txt and NOTICE.txt when redistributing the model.

```sh
python3 sdks/models/chat/fetch.py
```

The script verifies the SHA-256 digests of [the pinned graph and tokenizer](https://huggingface.co/HuggingFaceTB/SmolLM2-135M-Instruct/tree/12fd25f77366fa6b3b4b768ec3050bf629380bac). Keep `model_quantized.onnx` and `tokenizer.json` together. Set `modelPath` to that directory, using an absolute app-private path on mobile. No download occurs during a request.

```json
{
  "op": "chat",
  "modelPath": "dist/parity/chat",
  "prompt": "What is the capital of France?",
  "maxTokens": 7,
  "intraOpNumThreads": 2
}
```

The response is a JSON string. With streaming enabled the synchronous listener receives ordered UTF-8 fragments. Returning false stops decoding with a `Generation cancelled` error. A model session is cached until the model path or thread count changes or an idle session is unloaded. Each call has a fresh attention cache.

The backend implements this specific tokenizer, chat template and model shape. It uses greedy decoding with at most 8,192 tokens including the template and response. Choose a generation budget of 1–4,096 tokens. The input guard limits prompts to 65,536 bytes and individual pre-tokenized pieces to 2,048 bytes. Use shorter contexts to reduce mobile memory usage. The 30-layer attention cache grows by about 45 KiB per token, and a model step holds both the previous and next caches.

Set `ORT_DYLIB_PATH` to an ONNX Runtime library on the host. The following test compares multilingual token IDs to the reference tokenizer and checks generation, UTF-8 streaming, cancellation and unload.

```sh
cargo test --locked --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features portable-chat portable_chat:: -- --include-ignored
```

To run the same generation test against a separately installed 360M or 1.7B model, set `LI_PORTABLE_CHAT_MODEL` to the verified model directory.
