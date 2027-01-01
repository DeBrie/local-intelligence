---
name: local-intelligence
description: Integrate or troubleshoot the Local Intelligence SDK for offline chat, document review, retrieval, vision or speech. Use when an app targets this SDK or migrates to it from RunAnywhere.
---

# Integrate Local Intelligence

Inspect the app’s package manifest, native build and target devices. Identify the installed SDK revision and the smallest operation needed. Keep the existing language and UI framework. Use the [binding guides](https://github.com/DeBrie/local-intelligence/blob/main/sdks/README.md) at the matching revision. The source checkout can expose operations absent from a wheel with the same version.

1. Prove the binding before adding models. Use a temporary app-owned database, call `rag.index` with `id`, `text` and `metadata.page`, then `rag.answer` with the same `databasePath`, a literal question and `answerMode: "strict"`. Check the quote and `sources[0].metadata.page`. Test an unrelated question for a null answer and no sources.
2. Use [shared requests](https://github.com/DeBrie/local-intelligence/blob/main/rust/README.md#request-examples). Node accepts an object via `execute`. Python uses `json.loads(execute(json.dumps(request)))`. React Native Core uses `await executeLocal(request)` and needs a native rebuild after installation. Keep synchronous work off the UI thread.
3. For inference, plan the [model profile](https://github.com/DeBrie/local-intelligence/blob/main/sdks/MODELS.md) with `local-intelligence setup PROFILE --dry-run`. Make downloads explicit. Use one persistent app-owned root for setup, offline verification and inference. Pass `modelRoot` for defaults or the verified `modelPath` for a specific model. Verify the ONNX library on desktop. Handle missing models locally without sending prompts to a remote fallback.
4. For documents, use [extract and review](https://github.com/DeBrie/local-intelligence/blob/main/sdks/DOCUMENTS.md) before indexing. Keep blank pages and send only approved `reviewedPages` with an opaque ID. A path string selects plain SQLite. For encrypted source builds supply `databasePath: {encryptedPath, keyHex}` with a random 32-byte key from secure storage. Keep requests, keys and private text out of logs.
5. For streaming or live audio, cancel on disposal and ignore late results. [VoiceSession](https://github.com/DeBrie/local-intelligence/blob/main/sdks/models/audio/README.md#hands-free-conversation) uses 16 kHz mono PCM16 input and 24 kHz output. Flush host playback when new speech interrupts a turn.

Test the changed path with networking disabled after provisioning. Include the missing-model or permission-denied path as appropriate. Report the actual build, device or simulator, model and observed result. Distinguish mocked checks from inference and call out any untested target.
