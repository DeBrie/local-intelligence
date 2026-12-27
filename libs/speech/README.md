# @local-intelligence/speech

Read text aloud with an offline voice installed on the device. You can stop playback mid-sentence.

**React Native for iOS and Android** · [Node.js SDK](https://www.npmjs.com/package/@local-intelligence/sdk) · [All Local Intelligence SDKs](https://github.com/DeBrie/local-intelligence#choose-an-sdk)

## Installation

```sh
npm install @local-intelligence/core @local-intelligence/speech
```

For iOS, run `pod install` in the iOS directory. Rebuild the app on each target platform.

## Usage

```ts
import { speak, stop } from '@local-intelligence/speech';

const playback = speak('Hello from your device.', { language: 'en-US' });
// A stop button can call await stop() during playback.
await playback;
```

Use a language tag matching an installed local voice. iOS uses AVSpeechSynthesizer and Android selects an installed TextToSpeech voice that does not require network access. The default language is `en-US`.

`speak` resolves when playback finishes. A concurrent call rejects with `BUSY`. `stop` resolves with a boolean indicating whether playback was active. Interrupted playback rejects with `CANCELLED`.

To verify offline, play a short sentence, interrupt a longer one and confirm a subsequent sentence plays normally.

## Downloadable speech models

Core supports [Kokoro INT8 and UINT8](https://github.com/DeBrie/local-intelligence/blob/main/sdks/models/audio/README.md) under Apache 2.0 for commercial use. Use `downloadModel('kokoro-82m-v1-int8')` after initialization and pass the returned path to `executeLocal` with `op: 'speech'` and a new WAV output path. Choose `af_heart`, `af_bella`, `am_michael` or `am_fenrir`. The separate MMS-TTS English fixture is **non-commercial evaluation only (CC BY-NC 4.0)**. Installed system voices are independent of these models.
