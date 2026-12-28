# Local Intelligence architecture

## Package dependencies

**Core is the only required Local Intelligence peer.** Each [React Native feature](../README.md#packages) can be installed independently. Core has no feature dependencies. The [package tests](../tools/features.test.cjs) check manifests and source imports.

Core includes the Rust bridge and SQLite with sqlite-vec. Applications can pass a generator to RAG without adding a required dependency on a particular chat implementation.

## Implementation today

```mermaid
flowchart TD
    RN["React Native"] --> Core["Core · model downloads and device capabilities"]
    RN --> Features["Independent feature packages"]
    Features --> Core
    Features --> Mobile["Swift and Kotlin adapters"]
    Mobile --> Platform["Platform models, LiteRT and media engines"]
    Mobile --> Bridge["Core · UniFFI"]
    Core --> Bridge
    Bridge --> SDK
    Bridge --> Tokens
    Bridge --> Bert
    Bridge --> Retrieval

    Python["Python · PyO3"] --> SDK
    Node["Node.js and TypeScript · napi-rs"] --> SDK
    Native["Swift, Kotlin and Java · UniFFI"] --> SDK
    FFI["C++ and C# · C ABI"] --> SDK
    Rust["Rust applications"] --> SDK
    Rust --> Runtime
    Rust --> Retrieval
    Rust --> Tokens
    subgraph Shared["Rust workspace"]
        SDK["Shared SDK"] --> Tokens["WordPiece"]
        SDK --> Models["Portable ONNX · chat, language, vision and audio"]
        SDK --> Runtime["Device and session management"]
        SDK --> Retrieval["Vector storage and RAG"]
        Runtime --> Bert["ONNX Runtime · PII and sentiment"]
        Bert --> Tokens
        Runtime --> Chat["llama.cpp · GGUF generation"]
    end
    Retrieval --> DB["SQLite and sqlite-vec"]
```

The [Rust workspace](../rust/README.md) exposes typed APIs and a common JSON interface for host bindings. The [mobile bindings](../rust/mobile/README.md) expose typed model sessions and a retrieval registry per React Native module. Platform code handles files, memory pressure, scheduling and errors. The [standalone SDKs](../sdks/README.md) use the Rust request API on desktop and mobile. The standalone Android and iOS packages include ONNX inference and retrieval. GGUF generation is optional on hosts and in [64-bit mobile builds](../rust/mobile/README.md#optional-gguf-chat).

React Native feature packages use the [shared CDN defaults](../rust/sdk/src/defaults.json) for supported operations and offer platform adapters as an option. Apps can also use `executeLocal` and `streamLocal` in core to run the same models as every standalone client. The [parity suite](../sdks/tests/README.md) covers the common request interface.

| Capability | React Native feature packages | Shared SDK including React Native core |
| --- | --- | --- |
| Core | Model downloads, cache and platform capabilities | Local asset lookup, CPU details and session reuse |
| PII and sentiment | Rust inference plus regex and redaction for PII | WordPiece, BERT model spans and sentiment |
| Embeddings | NLEmbedding or MiniLM | Normalized MiniLM embeddings |
| Vector storage | Rust SQLite with sqlite-vec | Rust SQLite with sqlite-vec |
| RAG | Lexical or hybrid retrieval with a caller-provided generator | Lexical or hybrid retrieval with optional local generation |
| Document import | Via core | File extraction, optional masking and page citations |
| Chat | SmolLM2, optional GGUF, Foundation Models or MediaPipe | SmolLM2 ONNX and optional GGUF with streaming, cancellation, constrained JSON and tool selection |
| OCR and vision | PP-OCRv4, MobileNet and YOLOX, optional platform adapters | PP-OCR, MobileNet classification and YOLOX detection |
| Translation | OPUS-MT English to Spanish or platform language packs | Marian bilingual models |
| Speech and transcription | System voice playback and English Wav2Vec2 recognition, optional platform recognition | English WAV synthesis and timed transcription |

## Models and execution

Initial setup can require downloads. Keep each graph, vocabulary and external weights together in a model-specific directory. The [mobile model helper](../libs/core/src/featureModel.ts) distinguishes downloaded assets from a loaded session. The [shared model manager](../sdks/MODELS.md) stages explicit catalog downloads, checks sizes and SHA-256 digests, and only then exposes the completed directory. [Direct Hugging Face downloads](../sdks/MODELS.md#download-from-hugging-face) use separate directories and verify selected files against Hub metadata for one commit. Inference reads local files. Native cache downloads from the default CDN use the same pinned checks before promotion. BERT, embeddings, neural reranking, translation, MobileNet classification and chat each cache a session and accept one active request per engine. Switching models releases the old session. An unload request skips busy sessions. Object detection, OCR and audio release their sessions after inference.

The Rust inference baseline uses CPU execution. Use [automatic ONNX provider selection](../sdks/INFERENCE.md#select-an-onnx-provider) to try compatible accelerators at session startup. A change to the requested provider policy or thread count creates a new session. Check the linked [package guides](../README.md#react-native-packages) before selecting a model or language pack. An unsupported operation should fail locally without forwarding user data to another service.

## How retrieval fits together

[Document import](../sdks/DOCUMENTS.md) extracts local files into pages and can mask personal information before indexing. Scanned PDF pages are rendered locally and passed to OCR. Choose `pdfOcr: "always"` for pages with partial text layers. Review the extracted text before saving sensitive documents. [RAG](../libs/rag/README.md) splits the text into passages and ranks matches by cosine similarity over normalized term counts by default. [Hybrid search](../rust/retrieval/README.md#hybrid-search-with-the-sdk) combines FTS5 BM25 and MiniLM ranks, then optionally reranks the candidates with either a deterministic score or a [local cross-encoder](../rust/retrieval/README.md#optional-neural-reranking). A query with no matching passage returns `no_match` without invoking a generator. Otherwise RAG returns numbered passages and source metadata. Pass a local generator to turn those passages into a streamed answer, or pass a portable chat model directory to the shared SDK.

[Semantic search](../libs/semantic-search/README.md) and [vector storage](../libs/vector-store/README.md) share a TypeScript adapter to the Rust storage engine. Semantic search generates embeddings. Vector storage accepts them directly. Compatibility tests reopen indexes created with the previous SQLite schema.

**Index compatibility matters.** iOS NLEmbedding produces 512-dimensional vectors and Android MiniLM produces 384. Matching dimensions alone do not ensure compatibility. The index tracks model ID, revision, preprocessing, dimensions and distance metric. Rebuild from source text when changing models. A legacy index without model metadata adopts the supplied identity on first compatible open. Verify the original model before reopening one.

## Platform-specific work

Native adapters continue to manage asset access, permissions, playback, memory warnings and platform inference engines. [Metal builds](../rust/mobile/README.md#metal-on-apple-devices) support GGUF offload on Macs and iOS devices. [Android Vulkan builds](../rust/mobile/README.md#vulkan-on-android) support optional GGUF offload on compatible 64-bit Android devices. The [browser SDK](../sdks/web/README.md) runs its own ONNX Runtime Web sessions over WASM or WebGPU. The [Flutter package](../sdks/flutter/README.md) uses the C ABI of the shared Rust SDK. Python's optional [vision and diffusion modules](../sdks/VISUAL.md) run in PyTorch outside the Rust runtime.

The [local server](../sdks/SERVER.md) translates a subset of OpenAI client requests into native calls against operator-selected models. The independent [fleet service](../tools/fleet/README.md) distributes catalog assignments on explicit sync. Neither service is started by SDK initialization.
