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

The [Rust workspace](../rust/README.md) exposes typed APIs and a common JSON interface for host bindings. The [mobile bindings](../rust/mobile/README.md) expose typed model sessions and a retrieval registry per React Native module. Platform code handles files, memory pressure, scheduling and errors. The [standalone SDKs](../sdks/README.md) use the Rust request API on desktop and mobile. The standalone Android and iOS packages include ONNX inference and retrieval. GGUF generation is an optional host feature.

React Native feature packages use the [shared CDN defaults](../rust/sdk/src/defaults.json) for supported operations and offer platform adapters as an option. Apps can also use `executeLocal` and `streamLocal` in core to run the same models as every standalone client. The [parity suite](../sdks/tests/README.md) covers the common request interface.

| Capability | React Native feature packages | Shared SDK including React Native core |
| --- | --- | --- |
| Core | Model downloads, cache and platform capabilities | Local asset lookup, CPU details and session reuse |
| PII and sentiment | Rust inference plus regex and redaction for PII | WordPiece, BERT model spans and sentiment |
| Embeddings | NLEmbedding or MiniLM | Normalized MiniLM embeddings |
| Vector storage | Rust SQLite with sqlite-vec | Rust SQLite with sqlite-vec |
| RAG | Retrieval with a caller-provided generator | Retrieval with optional local generation |
| Chat | SmolLM2, optional Foundation Models or MediaPipe | SmolLM2 ONNX with streaming and cancellation, optional GGUF on hosts |
| OCR and vision | PP-OCRv4, MobileNet and YOLOX, optional platform adapters | PP-OCR, MobileNet classification and YOLOX detection |
| Translation | OPUS-MT English to Spanish or platform language packs | Marian bilingual models |
| Speech and transcription | System voice playback and English Wav2Vec2 recognition, optional platform recognition | English WAV synthesis and timed transcription |

## Models and execution

Initial setup can require downloads. Keep each graph, vocabulary and external weights together in a model-specific directory. The [mobile model helper](../libs/core/src/featureModel.ts) distinguishes downloaded assets from a loaded session. The [shared model manager](../sdks/MODELS.md) stages explicit downloads, checks sizes and SHA-256 digests, and only then exposes the completed directory. Inference reads local files. Native cache downloads from the default CDN use the same pinned checks before promotion. BERT, embeddings, translation and chat each cache a session and accept one active request per engine. Switching models releases the old session. An unload request skips busy sessions. The vision and audio adapters release their sessions after inference.

The Rust inference baseline uses CPU execution. Mobile acceleration depends on the platform and engine. Check the linked [package guides](../README.md#new-react-native-packages) before selecting a model or language pack. An unsupported operation should fail locally without forwarding user data to another service.

## How retrieval fits together

For a scanned manual, [OCR](../libs/ocr/README.md) extracts lines from each rasterized page. Save the page number as metadata when indexing each page. [RAG](../libs/rag/README.md) splits the text into passages and ranks matches by cosine similarity over normalized term counts. A query with no matching passage returns `no_match` without invoking a generator. Otherwise RAG returns numbered passages and source metadata. Pass a local generator to turn those passages into a streamed answer, or pass a portable chat model directory to the shared SDK.

[Semantic search](../libs/semantic-search/README.md) and [vector storage](../libs/vector-store/README.md) share a TypeScript adapter to the Rust storage engine. Semantic search generates embeddings. Vector storage accepts them directly. Compatibility tests reopen indexes created with the previous SQLite schema.

**Index compatibility matters.** iOS NLEmbedding produces 512-dimensional vectors and Android MiniLM produces 384. Matching dimensions alone do not ensure compatibility. The index tracks model ID, revision, preprocessing, dimensions and distance metric. Rebuild from source text when changing models. A legacy index without model metadata adopts the supplied identity on first compatible open. Verify the original model before reopening one.

## Platform-specific work

Native adapters continue to manage asset access, permissions, playback, memory warnings and platform inference engines. Candle, Metal, CUDA, DirectML, Vulkan and WebAssembly remain exploratory for the shared runtime.
