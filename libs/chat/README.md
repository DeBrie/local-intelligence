# @local-intelligence/chat

Generate text from a prompt and display each fragment as it arrives. You can cancel generation at any time.

**React Native for iOS and Android** · [Node.js SDK](https://www.npmjs.com/package/@local-intelligence/sdk) · [All Local Intelligence SDKs](https://github.com/DeBrie/local-intelligence#choose-an-sdk)

## Installation

```sh
npm install @local-intelligence/core @local-intelligence/chat
```

For iOS, run `pod install` in the iOS directory. Rebuild the app on each target platform.

## Stream a reply in React Native

The `useChat` hook requires a build from this checkout. Rendering the component starts no downloads. The first call to `send` prepares the default model. To choose another model, pass the same options as `generate`, excluding `signal` and `onDelta`.

```tsx
import { Button, Text, View } from 'react-native';
import { useChat } from '@local-intelligence/chat';

export default function App() {
  const { text, status, error, send, cancel } = useChat();
  const busy = status === 'generating';
  return (
    <View style={{ padding: 48 }}>
      <Button
        title={busy ? 'Stop' : 'Ask'}
        onPress={() => busy ? cancel() : void send('Describe a lunar eclipse.')}
      />
      <Text>{error?.message ?? text}</Text>
    </View>
  );
}
```

The hook ignores repeated sends while busy. Stop keeps partial text. A new send waits for the cancelled request to finish releasing its resources. Unmounting cancels active and waiting requests. A shared model download can continue. Each new prompt clears the previous output and error. The hook keeps no conversation history.

For Expo, use a [development build](https://docs.expo.dev/workflow/using-libraries/) with matching Core and Chat packages. Expo Go lacks the native modules. Put the component in the app entry point or a route and [compile locally](https://docs.expo.dev/guides/local-app-development/) with `npx expo run:android` or `npx expo run:ios`. Rebuild after changing native packages. Allow network access for the first download, then try another prompt offline.

## Usage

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

## Structured output and tools in 0.4.0

```ts
import { generateStructured, selectTool } from '@local-intelligence/chat';

const parameters = {
  type: 'object',
  properties: { city: { type: 'string', minLength: 1, maxLength: 32 } },
  required: ['city'],
} as const;
const place = await generateStructured('I live in Paris.', parameters);
const proposed = await selectTool('Weather in Paris?', [
  { name: 'weather', parameters },
]);
```

Check the proposed arguments and permissions before taking action. `selectTool` can return `null`. Only use `callTool` with handlers authorized to run immediately. See [schema support and ONNX acceleration](https://github.com/DeBrie/local-intelligence/blob/main/sdks/INFERENCE.md).

Pass `{ toolRouting: { modelPath: '/models/minilm', minSimilarity: 0.70, minMargin: 0.10 } }` as the third argument to `selectTool` to use [semantic routing](https://github.com/DeBrie/local-intelligence/blob/main/sdks/INFERENCE.md#semantic-tool-routing). Give every tool a description. This mode returns `null` for ambiguous or weak matches. Tools with empty parameter objects need no generator. For tools with arguments, also supply an explicit top-level `modelPath` to a local chat model. Semantic routing never downloads the default chat model. Use automatic tool choice only.

Source builds accept `toolRouting.examples` keyed by tool name and `toolRouting.negativeExamples` for nearby requests that should return `null`. For example, a refund tool can accept “Return my ticket” and decline “Check my refund status”. See [example configuration](https://github.com/DeBrie/local-intelligence/blob/main/sdks/INFERENCE.md#distinguish-similar-unsupported-requests).

For [GGUF-enabled builds](https://github.com/DeBrie/local-intelligence/blob/main/rust/mobile/README.md#optional-gguf-chat), supply an absolute `.gguf` file as `modelPath`. The SDK uses the embedded chat template unless you override `chatTemplate`. Use `ggufAcceleration: 'auto'` to try Android Vulkan or Apple Metal with CPU fallback in a GPU-enabled build. Specify `'vulkan'` or `'metal'` to require that backend.

## Platform models

Pass `{ provider: 'platform' }` to `generate` for the system adapter. Supplying `modelPath` alone also selects this adapter for compatibility, except for `.gguf` files.

- iOS requires the iOS 26 SDK and iOS 26 or newer with Apple Intelligence enabled, available and fully installed. Inference uses the on-device system language model. Unsupported devices reject with `UNSUPPORTED_PLATFORM` or `MODEL_NOT_READY`.
- Android accepts one platform request at a time. A second request rejects with `BUSY`. The default build preserves existing [MediaPipe](https://ai.google.dev/edge/mediapipe/solutions/genai/llm_inference/android) model files using the deprecated tasks-genai 0.10.35 API.

### Android LiteRT-LM

To try [LiteRT-LM](https://ai.google.dev/edge/litert-lm/android) with this checkout, set `localIntelligenceChatEngine=litertlm` in the app's `android/gradle.properties` and rebuild. This selects the 0.21.0 CPU adapter in place of MediaPipe. It requires a 64-bit ARM or x86 process. The portable SDK and GGUF paths are independent of this setting.

```ts
const answer = await generate('Describe a lunar eclipse.', {
  provider: 'platform',
  modelPath: '/absolute/path/to/model.litertlm',
  onDelta: appendText,
  signal: controller.signal,
});
```

Provide a compatible text model in app storage. The adapter opens a fresh engine and conversation on its worker thread, emits text fragments and closes both after each request. Confirm model licensing, available memory and cancellation on your target device. Check for duplicate TensorFlow Lite dependencies if another package provides an older runtime. Remove the property and rebuild to use MediaPipe again.

To verify on a supported physical device, disable networking after model setup, check that concatenated fragments match the resolved answer and cancel another prompt during generation.

## A bounded tool loop

Use `runToolLoop` when the answer may need several lookups. This example asks the host app to confirm each city before reading its cached forecast. Supply your own `confirmLookup` dialog and `cachedForecast` function.

```ts
import { runToolLoop } from '@local-intelligence/chat';

const controller = new AbortController();
const result = await runToolLoop(
  'Compare the forecast for London and Paris.',
  [{
    name: 'forecast',
    description: 'Read the cached weather forecast for one city.',
    parameters, // city schema from the structured output example
    run: ({ arguments: args }, signal) => cachedForecast(String(args.city), signal),
  }],
  {
    modelPath: '/models/chat',
    maxCalls: 2,
    signal: controller.signal,
    authorize: async ({ id, name, arguments: args }, signal) => {
      if (name !== 'forecast' || !['London', 'Paris'].includes(String(args.city)))
        return false;
      return confirmLookup(id, String(args.city), signal);
    },
  },
);
if (result.reason !== 'denied') appendText(result.answer);
```

- Only an explicit `true` approves the current proposal. The host receives the same frozen call in `authorize`, `run` and `steps[i].call`. Its ID is assigned locally and unique within the running module. A denial returns `reason: 'denied'`, the `denied` call, earlier steps and a null answer.
- The SDK makes up to `maxCalls` selections (default 3, range 1–8). Selection ends when the model abstains (`complete`), repeats a name and arguments (`duplicate`), or spends the budget (`limit`). One final generation answers with tools disabled. Check `reason` and `steps` before relying on coverage.
- Return only text safe to include in later prompts. Each result is limited to 4,096 UTF-16 code units. Treat tool output as untrusted and validate every proposal independently. A failed handler or invalid result rejects the loop without a retry.
- Call `controller.abort()` to stop waiting and prevent further calls. The promise rejects with `CANCELLED`. Already started native selections may finish in the background. Handlers should honor the signal, since cancellation cannot undo prior actions.
