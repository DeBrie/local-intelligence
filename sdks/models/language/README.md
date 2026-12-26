# Portable embeddings and translation

Build `local-intelligence-sdk` with the `language` feature or the `full` feature. Run `python3 sdks/models/language/fetch.py` from the repository root to download the quantized ONNX models and tokenizer assets. The script checks SHA-256 hashes and caches about 140 MB under `dist/parity/language`. Runtime inference uses only local files.

On desktop, set `ORT_DYLIB_PATH` to an ONNX Runtime installation with API 20. On mobile, copy each model directory to app-readable storage and pass an absolute path. The examples below use paths relative to the repository root. Process text off the UI thread. The SDK keeps one embedding model and one translation model in memory. An `unload` request releases idle models. Unload before replacing files in place.

## Embeddings

```json
{
  "op": "embed",
  "modelPath": "dist/parity/language/minilm",
  "text": "A cat is looking out of the window."
}
```

The result is a 384-element float array. The implementation uses the shared WordPiece tokenizer, excludes padding, mean pools the final hidden states and L2-normalizes the vector. The maximum length is 256 tokens including the two special tokens. The SDK rejects longer input so you can split it explicitly.

Use a consistent model identity in the vector store, for example `modelId: "all-MiniLM-L6-v2"`, `revision: "751bff37182d3f1213fa05d7196b954e230abad9"`, `preprocessing: "wordpiece-256-mean-l2-v1"`. Re-embed existing documents when changing model, quantization or preprocessing.

The [pinned ONNX export](https://huggingface.co/Xenova/all-MiniLM-L6-v2/tree/751bff37182d3f1213fa05d7196b954e230abad9) of [all-MiniLM-L6-v2](https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2) supplies `model_quantized.onnx` and `vocab.txt`.

## Translation

```json
{
  "op": "translate",
  "modelPath": "dist/parity/language/opus-en-es",
  "source": "en",
  "target": "es",
  "text": "Good morning."
}
```

The example returns the JSON string `"Buenos días."`. The translator runs a SentencePiece tokenizer, an encoder and a greedy decoder. The default `maxTokens` is 128, including the end token. Allowed values range from 1 to 256. Exceeding the input or output budget returns an error. Both language operations reject blank input and text over 16,384 UTF-8 bytes.

The installer downloads [opus-mt-en-es-int8](https://cdn.localintelligence.dev/models/opus-mt-en-es-int8/latest/metadata.json) from the CDN into `dist/parity/language/opus-en-es` (about 116 MB). [Helsinki-NLP OPUS-MT English to Spanish](https://huggingface.co/Helsinki-NLP/opus-mt-en-es/blob/5bc4493d463cf000c1f0b50f8d56886a392ed4ab/README.md) uses Apache 2.0. [Xenova's export](https://huggingface.co/Xenova/opus-mt-en-es/tree/4b002a4c7edd54a7ced58877258b87f7efd3f892) identifies that model and declares no separate license. The CDN packages this 8-bit ONNX conversion under the original [Apache 2.0 terms](https://www.apache.org/licenses/LICENSE-2.0) for converted object files. Keep `LICENSE.txt` and `NOTICE.txt` with redistributed files and document any changes.

For another language pair, supply a compatible bilingual Marian model directory with these files.

- `config.json` with `_name_or_path` ending in `opus-mt-<source>-<target>` and the model's positional, vocabulary and token ID settings
- `source.spm`, `target.spm` and a shared `vocab.json`
- `encoder_model_quantized.onnx` with `input_ids` and `attention_mask` inputs and a `last_hidden_state` output
- `decoder_model_quantized.onnx` with `input_ids`, `encoder_attention_mask` and `encoder_hidden_states` inputs and a `logits` output

The tested pair is English to Spanish. Models requiring language tags, separate vocabularies or past-key inputs need a different adapter.

## Tests

```sh
cargo test --locked --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features language --lib -- language:: --include-ignored
```

The model-backed test checks unit length, semantic ranking, language-pair validation and translation. [Cross-client fixtures](cases.json) include one reference component from an independent ONNX Runtime run. Compare normalized vectors with cosine similarity because quantized kernels can round differently across CPUs.
