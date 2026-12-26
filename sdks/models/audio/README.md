# Speech models and transcription

**Kokoro is the default for commercial projects.** Both CDN options use the [Apache 2.0 ONNX export](https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/tree/1939ad2a8e416c0acfeecc08a694d14ef25f2231) of [Hexgrad Kokoro v1.0](https://huggingface.co/hexgrad/Kokoro-82M). They share four US English voices. **Meta MMS-TTS English is a non-commercial evaluation option only.** Its [CC BY-NC 4.0 weights](https://huggingface.co/facebook/mms-tts-eng) are excluded from the CDN, default downloads and default tests.

| Model ID | Approximate download | License | WAV |
| --- | ---: | --- | --- |
| [kokoro-82m-v1-int8](https://cdn.localintelligence.dev/models/kokoro-82m-v1-int8/latest/metadata.json) | 94.5 MB | Apache 2.0 | 24 kHz |
| [kokoro-82m-v1-uint8](https://cdn.localintelligence.dev/models/kokoro-82m-v1-uint8/latest/metadata.json) | 179.6 MB | Apache 2.0 | 24 kHz |
| [MMS-TTS English](https://huggingface.co/Xenova/mms-tts-eng/tree/3f8955a2adbd6487ce57420620d4916de22b9dac) | Separate upstream download | CC BY-NC 4.0 | 16 kHz |

Start with INT8 for the smaller download. UINT8 is an alternative quantization of the same model. Evaluate its pronunciation and speed with your own text and devices. Select `af_heart` (default), `af_bella`, `am_michael` or `am_fenrir` with the `voice` field. The model license applies to the distributed files. It does not imply endorsement or permission to impersonate anyone.

## Standalone SDKs

From the repository root with Python 3.9+ and curl installed, choose either command. The installer checks the manifest and each file against the SHA-256 digests pinned in this repository. Add `--output /path/to/models` to change the parent directory.

```sh
python3 sdks/models/audio/fetch.py --speech int8 --speech-only
python3 sdks/models/audio/fetch.py --speech uint8 --speech-only
```

Pass the installed directory or the ONNX graph path to the common `speech` operation. Use absolute paths on mobile. Each directory must include the graph, tokenizer and voice files. Keep the [license](kokoro/LICENSE.txt) and [attribution](kokoro/NOTICE.txt) with redistributed weights and the [phonemizer notices](../../../rust/sdk/PHONEME-NOTICES.txt) with your SDK distribution. The Rust `audio` feature requires Rust 1.92 or newer.

```json
{
  "op": "speech",
  "modelPath": "dist/parity/audio/kokoro-82m-v1-int8",
  "voice": "af_heart",
  "language": "en-US",
  "text": "Please open the front door.",
  "outputPath": "door.wav"
}
```

Use a fresh output filename. The result gives `outputPath`, `sampleRate` in Hz and `duration` in seconds. The SDK writes mono PCM16 audio and never replaces an existing file. Split longer text into utterances of at most 510 phoneme tokens and 4,096 input bytes each. The app controls microphone access, playback and interruption.

## React Native

Core can download either CDN model and verify its graph, tokenizer, voice files and notices before installing. The model ID selects the package. The voice can change on each call without another download.

```ts
import { initialize, getModelStatus, downloadModel, executeLocal } from '@local-intelligence/core';

await initialize();
const id = 'kokoro-82m-v1-int8';
const cached = await getModelStatus(id);
const modelPath = cached.state === 'ready' ? cached.path : await downloadModel(id);
const wav = await executeLocal({
  op: 'speech', modelPath, voice: 'am_michael',
  text: 'Please open the front door.', outputPath: newAppPrivateWavPath,
});
```

The [speech package](../../../libs/speech/README.md) also supports playback with installed system voices. Those voices have their own provider terms.

## Non-commercial evaluation only

To reproduce the earlier MMS fixture for a permitted non-commercial evaluation, run `python3 sdks/models/audio/fetch.py --speech mms-evaluation`. Use `dist/parity/audio/tts` as `modelPath`, omit `voice` and spell out numbers. MMS supports up to 240 normalized English characters. Existing MMS directories remain usable. A failed Kokoro request never downloads or switches to MMS.

## Transcription and tests

Omit `--speech-only` to install [wav2vec2-base-960h-int8](https://cdn.localintelligence.dev/models/wav2vec2-base-960h-int8/latest/metadata.json) from the CDN in `dist/parity/audio/asr` (about 95 MB). Use that directory as `modelPath` for `transcribe`. The installer fetches the [test clip](https://github.com/ggml-org/whisper.cpp/blob/b0a11594aec50892a02cd8d129eee2dfe93a8bb8/samples/jfk.wav) separately from upstream for parity tests only. See [cases.json](cases.json) for examples. Both audio operations accept `en` or `en-US`, defaulting to English.

The [original Wav2Vec2 model](https://huggingface.co/facebook/wav2vec2-base-960h/blob/22aad52d435eb6dbaf354bdad9b0da84ce7d6156/README.md) uses Apache 2.0. [Xenova's export](https://huggingface.co/Xenova/wav2vec2-base-960h/tree/a19f851b3d42865797e410752b4c570c871e4825) identifies that model and declares no separate license. The CDN packages this 8-bit ONNX conversion under the original [Apache 2.0 terms](https://www.apache.org/licenses/LICENSE-2.0) for converted object files. Keep `LICENSE.txt` and `NOTICE.txt` with redistributed files and document any changes.

The `transcribe` request accepts a local `audioPath` to mono 16 or 24 kHz PCM16 WAV of at least 25 ms. Kokoro audio is downsampled internally. The result contains uppercase `text` and word-level `segments` with `text`, `start` and `end` in seconds. Times approximate CTC emissions on a 20 ms grid. Longer files run in 12-second windows with one second of additional context on each side.

Set `ORT_DYLIB_PATH` to an ONNX Runtime library with API 20. Run the default fixture checks or the [full parity suite](../../tests/README.md).

```sh
python3 sdks/models/audio/fetch.py
cargo test --locked --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features audio audio:: -- --include-ignored
```
