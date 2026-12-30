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

Set `ORT_DYLIB_PATH` to an ONNX Runtime library with API 20. Run the default fixture checks or the [full parity suite](../../tests/README.md). The default command skips the [speaker inference test](#experimental-speaker-turns), which needs a separate ECAPA model.

```sh
python3 sdks/models/audio/fetch.py
cargo test --locked --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features audio audio:: -- --include-ignored --skip ecapa_infers_full_and_padded_windows
```

## Incremental transcription

Both streaming transcription and the single-turn voice pipeline below require the source checkout. Build the Python client with `python3 -m pip install './rust/sdk[onnx]'` from the repository root.

For an existing WAV file, call `stream` with the same `transcribe` request. The callback receives committed words with their spaces. Concatenating the deltas gives the final `text`. Returning false cancels transcription at a word boundary. Set `windowSeconds` from 1 to 12 to control how often the model runs. The default is 12. Shorter windows can change the recognized words and increase CPU use.

For live input, feed 16 kHz mono PCM16 directly to Rust `PcmTranscriber::open(model_dir, 2, Default::default())` or the Python class below. The host supplies audio and decides when a turn ends. Run inference on a worker thread. The SDK opens no recording or playback devices.

```python
from local_intelligence_sdk import PcmTranscriber

def transcribe_chunks(chunks):
    session = PcmTranscriber("./models/wav2vec2-base-960h-int8", window_seconds=2)
    for chunk in chunks:
        # Raw little-endian PCM16 bytes, with no WAV header.
        yield from session.push(chunk)
    yield from session.finish()
```

Each Python result is a `(word, start_seconds, end_seconds)` tuple. Each Rust result is a `Word`. The decoder keeps an unfinished word across chunks, uses one second of additional context and emits each completed word once. With the two-second default in Python, the first inference runs after three seconds of audio. Call `finish()` once to flush shorter turns and release the model. The total must include at least 25 ms of audio. Dropping the session cancels the stream.

## One spoken turn

Use `local-intelligence setup voice --root ./models` with the current SDK to install the default Wav2Vec2, SmolLM2 and Kokoro models. The `voice.turn` operation in a full build runs all three stages locally.

```json
{
  "op": "voice.turn",
  "modelRoot": "./models",
  "audioPath": "./question.wav",
  "outputPath": "./answer.wav",
  "voice": "af_heart",
  "maxTokens": 48
}
```

For a live turn, replace `audioPath` with `transcript` containing the completed text. For example, use `" ".join(word for word, start, end in transcribe_chunks(chunks))`. The result includes `transcript` with text and segments, the generated `reply` and `audio` with the output path, rate and duration. Text input returns an empty segment list. The operation has no conversation history or tool execution.

The streaming callback receives the reply as the chat model generates it. Returning false stops generation before synthesis. Synthesis starts after the reply is complete. Choose a fresh output filename and a short generation budget. The default is 48 tokens. Long replies can exceed Kokoro's utterance limit. Speech recognition and generated answers can be wrong, so check the returned text before relying on it.

With the [default model fixtures](../../tests/README.md#full-cdn-default-check) and the current Python package installed, run `python3 sdks/tests/voice.py` from the repository root to compare live chunks with file transcription, check cancellation and synthesize a spoken answer.

## Hands-free conversation

Install the voice profile above. The full Rust, Python, Kotlin and Swift builds expose a `VoiceSession`. The native worker listens for turns, transcribes speech locally, sends the previous four completed exchanges to chat, and synthesizes each sentence or long clause as text arrives. It keeps microphone input and playback in memory. Starting a new utterance clears queued output and cancels the old turn. An in-flight model call can finish in the background, but its stale results are discarded.

```python
import json
from local_intelligence_sdk import VoiceSession

def converse(microphone, speaker, display):
    session = VoiceSession("./models", voice="af_heart", max_tokens=48)
    try:
        for chunk in microphone:
            if session.feed(chunk):
                speaker.flush()
            for event in json.loads(session.events()):
                display(event)
            ready = session.read_audio(480)
            if ready:
                speaker.write(ready)
    finally:
        session.shutdown()
```

Here the host supplies 20 ms blocks of echo-cancelled 16 kHz mono PCM16, including silence. Playback consumes 24 kHz mono PCM16. Use little-endian bytes. For larger input blocks, pull output on a separate playback loop. A feed accepts up to one second. The detector uses energy relative to a noise floor and zero-crossing counts. It starts after 60 ms of candidate speech, keeps up to 240 ms of lead-in, and ends after 600 ms of silence or 30 seconds of speech. This works best in quiet environments. Background sound, long pauses, continuous speech or speaker feedback can trigger false turns.

Poll `events()` for an ordered JSON array. Each entry has a turn number, a type and data. Types include `speech_start`, `speech_end`, `transcript`, `delta`, `audio`, `done`, `interrupted` and `error`. A done event indicates synthesis completed. The device may still have audio queued. Poll frequently because only the most recent 256 events are retained. These events contain private conversation text. Avoid logging them.

Call `pause()` and `resume()` to control playback while the microphone continues listening. Call `interrupt()` to cancel the active turn and discard queued audio. Flush any audio already pulled into your own player on interruption. Playback queues hold at most 60 seconds. Call `shutdown()` to end capture and discard all history.

### Mobile audio bridges

Use the optional `HandsFreeVoice` adapter from the source build for device routing. Both bridges handle playback buffering and flush the speaker on new speech. Test permission changes, noisy rooms, route changes and echo cancellation on each target device. Keep a headset available if acoustic echo cancellation is unavailable.

- Android apps declare and request `RECORD_AUDIO` before calling `com.localintelligence.HandsFreeVoice(modelRoot).also { it.start(context) }`. Retain the instance. It uses `AudioRecord` with the voice communication source, an echo canceller when available, and `AudioTrack`.
- iOS apps provide `NSMicrophoneUsageDescription`, obtain microphone permission and activate an `AVAudioSession` with `.playAndRecord` and `.voiceChat`. Retain `let voice = try HandsFreeVoice(modelRoot: modelRoot)` and call `try voice.start()`. The adapter uses a voice-processing `AVAudioEngine`.

Call `events()` regularly, check `failure` for device errors and use `pause()`, `resume()` or `interrupt()` for playback. Call `close()` on leaving the foreground or changing audio routes. Create a fresh instance to restart. The app owns permission prompts, audio focus, session configuration and deactivation.

Run `python3 sdks/tests/hands_free.py` with the same model fixtures as the single-turn check. It feeds synthesized questions through the detector, checks multi-turn history and playback controls and interrupts an active generation without accessing a microphone.

### Ask about one selected frame

With a mobile build that includes `vlm`, your app can follow a spoken turn with a separate image question. Ask the user to select one local image or explicitly request a camera frame. The app handles camera permission and supplies all paths. On a worker thread, call the bridge with a question the user approved, such as text from a transcript event.

```swift
let answer = try voice.askImage(prompt: question, imagePath: selectedFrame,
                                modelPath: visionModel, projectorPath: projector)
```

```kotlin
val answer = voice.askImage(question, selectedFrame, visionModel, projector)
```

This stops pending speech and sends one `vision.chat` request using the selected image and a compatible GGUF model and projector. It returns text to the app. The bridge does not open a camera, infer a file path from speech, request permissions, speak the answer or add the frame to chat history. The host controls the lifetime of the original file.

## Spanish and French files

The SDK supports opt-in Wav2Vec2 XLSR transcription for local WAV files. Each model requires about 355 MB of downloads. Review the upstream model terms before use. The installer flattens the three files into the returned `modelPath`. Keep that directory intact.

Send this request once with a writable model root, then use the returned path in `transcribe`.

```json
{
  "op": "model.huggingface",
  "mode": "download",
  "modelRoot": "/absolute/cache",
  "repoId": "XDcobra/wav2vec2-large-xlsr-53-spanish-ONNX",
  "revision": "ce8c6ded2261a6dd5b902cbbcd46d330f7e92c37",
  "files": ["onnx/model_int8.onnx", "vocab.json", "export_manifest.json"],
  "maxDownloadBytes": 356000000
}
```

```json
{"op":"transcribe","modelPath":"/returned/model/directory","language":"es","audioPath":"/recording.wav"}
```

Use `es` or `es-ES` for [Spanish](https://huggingface.co/XDcobra/wav2vec2-large-xlsr-53-spanish-ONNX). For [French](https://huggingface.co/XDcobra/wav2vec2-large-xlsr-53-french-ONNX), set `repoId` to `XDcobra/wav2vec2-large-xlsr-53-french-ONNX`, revision to `3c0b587393628693a0188aef25d29d6212dc8130` and language to `fr` or `fr-FR`. The loader checks the export language and vocabulary before opening the graph. The default model, live recognition and synthesis remain English. Short synthetic tests on macOS only establish that the models load and decode. Evaluate accuracy, memory and latency on your devices and accents before deploying.

## Experimental speaker turns

Use a consented, local 16 kHz mono PCM16 WAV of at least half a second. Install the [fixed-window ECAPA export](https://huggingface.co/kenrunio/transcriber-speaker-onnx/tree/4467ef1f92829ca0ff4bbdaa70d31f7d7d25c12c) separately. Keep the model license with the graph.

```json
{"op":"model.huggingface","mode":"download","repoId":"kenrunio/transcriber-speaker-onnx","revision":"4467ef1f92829ca0ff4bbdaa70d31f7d7d25c12c","files":["ecapa.onnx","LICENSE"],"modelRoot":"/absolute/cache","maxDownloadBytes":85000000}
```

```json
{"op":"audio.diarize","modelPath":"/returned/model/directory","audioPath":"/meeting.wav","maxSpeakers":4,"minSimilarity":0.35}
```

The result is a list of turns with `start` and `end` in seconds and a one-based `speaker` number. IDs restart for every request. The SDK keeps embeddings in memory during the call and returns no embeddings. It groups 1.5-second windows by cosine similarity, skips nearly silent windows and combines adjacent matches. A trailing fragment shorter than half a second or a new speaker beyond the budget gets `null`. Set `maxSpeakers` from 1 to 32 (default 8) and `minSimilarity` from 0 to 1 (default 0.35). Higher thresholds can split one voice across multiple speakers.

To test the pinned graph offline, set `LI_ECAPA_DIR` to the model directory above and `ORT_DYLIB_PATH` to the ONNX Runtime library. Use the existing audio fixture from `sdks/models/audio/fetch.py` at `dist/parity/audio/jfk.wav`. Run from the repository root.

```sh
cargo test --manifest-path rust/Cargo.toml --locked --offline -p local-intelligence-sdk --features audio --lib ecapa_infers_full_and_padded_windows -- --ignored
```

The test checks the graph digest and processes 1.5 seconds of speech, silence and a final second of the same recording. It checks that both speech turns have the same speaker and that padding does not extend the last turn.

Two synthetic English voices alternating across four aligned turns on macOS yielded 1, 2, 1, 2. At a one-speaker limit the second voice was left unassigned. No real-meeting error rate has been measured. Noise, overlap and rapid turn changes can cause incorrect labels. Avoid identity or access decisions based on these numbers.
