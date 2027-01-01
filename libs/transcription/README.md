# @local-intelligence/transcription

Turn a WAV file into a transcript with timestamps. The audio stays on the device.

**React Native for iOS and Android** · [Node.js SDK](https://www.npmjs.com/package/@local-intelligence/sdk) · [All Local Intelligence SDKs](https://github.com/DeBrie/local-intelligence#choose-an-sdk)

## Installation

```sh
npm install @local-intelligence/core @local-intelligence/transcription
```

For iOS, run `pod install` in the iOS directory. Rebuild the app on each target platform.

## Usage

The source build includes [useTranscription](https://github.com/DeBrie/local-intelligence/blob/main/sdks/LOCAL-AI.md#react-native-hooks) for file transcription, loading state and ignoring stale results.

```ts
import { transcribe } from '@local-intelligence/transcription';

const { text, segments } = await transcribe(absoluteAudioPath);
```

Use a local mono 16 kHz PCM16 WAV file for cross-platform compatibility. Each segment contains `text`, `start` and `end` in seconds from the beginning of the file. The API reads files only and never activates the microphone.

For `en` and `en-US` (the default), Core downloads and verifies Wav2Vec2 INT8 (about 95 MB) on first use. Later calls use the cached model offline. To set up in advance, call `prepareDefaultModel('transcribe')` from Core. A failed download rejects the request. For a compatible ONNX directory, pass `{ provider: 'sdk', modelPath }`.

For Spanish or French file transcription, install the matching [XLSR model](https://github.com/DeBrie/local-intelligence/tree/main/sdks/models/audio#spanish-and-french-files) first. Pass the absolute path to the model directory. Use `es`, `es-ES`, `fr` or `fr-FR` with the SDK adapter.

```ts
await transcribe(absoluteAudioPath, {
  provider: 'sdk',
  language: 'es',
  modelPath: spanishModelDirectory,
});
```

By default, other locales, explicit `{ provider: 'platform' }` and existing `{ modelPath }` options select the platform adapter.

- iOS uses Speech with on-device recognition required. Set `NSSpeechRecognitionUsageDescription` in the app's Info.plist and allow speech recognition when prompted. Use a device and locale with local recognition assets installed. Omit `modelPath`.
- Android requires the absolute `modelPath` of an unpacked [Vosk model](https://alphacephei.com/vosk/models) in app storage. Choose the appropriate language and check the license for the selected model. Language is determined by the model directory.

To verify offline, transcribe a short recording with known speech separated by silence. Confirm segment times increase and cover the spoken words. The Android unit tests also cover WAV metadata, unsupported sample rates and truncated files.

## Group speakers in a file

For experimental speaker turns, install the [ECAPA model](https://github.com/DeBrie/local-intelligence/tree/main/sdks/models/audio#experimental-speaker-turns) separately. Use a mono 16 kHz PCM16 WAV.

```ts
import { diarize } from '@local-intelligence/transcription';

const turns = await diarize(absoluteAudioPath, {
  modelPath: speakerModelDirectory,
  maxSpeakers: 4,
});
```

Turn times are in seconds. Anonymous speaker numbers restart on each call and can be null. The 1.5-second windows can miss brief changes or mix overlapping speakers.
