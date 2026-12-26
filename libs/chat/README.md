# @local-intelligence/chat

Generate text on device with a single prompt. Add this package and `@local-intelligence/core` to a React Native app, install pods on iOS and rebuild the native app.

```ts
import { generate } from '@local-intelligence/chat';

const controller = new AbortController();
const answer = await generate('Describe a lunar eclipse.', {
  onDelta: (fragment) => appendText(fragment),
  signal: controller.signal,
});
```

Core downloads SmolLM2 135M Instruct INT8 (about 139 MB) on first use and verifies it before installation. Later calls use the cached model offline. To set up in advance, call `prepareDefaultModel('chat')` from Core. A failed download rejects the request. You can also use a compatible ONNX directory with `{ provider: 'sdk', modelPath }`.

Call `controller.abort()` from a cancel handler. Cancellation rejects with code `CANCELLED`. If a shared download is underway, it continues for other callers. The promise resolves with the complete answer on success. Each call starts a new session. Keep conversation history in the app if needed.

## Platform models

Pass `{ provider: 'platform' }` for the system adapter. Supplying `modelPath` alone also selects this adapter for compatibility.

- iOS requires the iOS 26 SDK and iOS 26 or newer with Apple Intelligence enabled, available and fully installed. Inference uses the on-device system language model. Unsupported devices reject with `UNSUPPORTED_PLATFORM` or `MODEL_NOT_READY`.
- Android requires a local [MediaPipe LLM Inference](https://ai.google.dev/edge/mediapipe/solutions/genai/llm_inference/android) model file suitable for the device. Supply the absolute `modelPath` in app storage. The Android adapter uses the deprecated MediaPipe LLM Inference API in tasks-genai 0.10.35. Only one request runs at a time. A second request rejects with `BUSY`.

To verify on a supported physical device, disable networking after model setup, check that concatenated fragments match the resolved answer and cancel another prompt during generation.
