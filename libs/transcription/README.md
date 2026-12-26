# @local-intelligence/transcription

Add this package and `@local-intelligence/core` to a React Native app, install pods on iOS and rebuild.

```ts
import { transcribe } from '@local-intelligence/transcription';

const { text, segments } = await transcribe(absoluteAudioPath);
```

Use a local mono 16 kHz PCM16 WAV file for cross-platform compatibility. Each segment contains `text`, `start` and `end` in seconds from the beginning of the file. The API reads files only and never activates the microphone.

For `en` and `en-US` (the default), Core downloads and verifies Wav2Vec2 INT8 (about 95 MB) on first use. Later calls use the cached model offline. To set up in advance, call `prepareDefaultModel('transcribe')` from Core. A failed download rejects the request. For a compatible ONNX directory, pass `{ provider: 'sdk', modelPath }`.

Other locales, explicit `{ provider: 'platform' }` and existing `{ modelPath }` options select the platform adapter.

- iOS uses Speech with on-device recognition required. Set `NSSpeechRecognitionUsageDescription` in the app's Info.plist and allow speech recognition when prompted. Use a device and locale with local recognition assets installed. Omit `modelPath`.
- Android requires the absolute `modelPath` of an unpacked [Vosk model](https://alphacephei.com/vosk/models) in app storage. Choose the appropriate language and check the license for the selected model. Language is determined by the model directory.

To verify offline, transcribe a short recording with known speech separated by silence. Confirm segment times increase and cover the spoken words. The Android unit tests also cover WAV metadata, unsupported sample rates and truncated files.
