# @local-intelligence/translation

Add this package and `@local-intelligence/core` to a React Native app, install pods on iOS and rebuild.

```ts
import { prepareTranslation, translate } from '@local-intelligence/translation';

const pair = { source: 'en', target: 'es' };
await prepareTranslation(pair); // Optional for en to es
const result = await translate('Good morning', pair);
```

For English to Spanish (`en` to `es`), Core downloads and verifies OPUS-MT INT8 (about 116 MB) on the first call to either method. Later calls use the cached model offline. A failed download rejects the request.

Other language pairs use the platform adapter. To choose it for English to Spanish too, add `provider: 'platform'` to the pair for both methods. Use distinct language codes. On Android, `prepareTranslation` explicitly requests missing [ML Kit translation models](https://developers.google.com/ml-kit/language/translation/android). Allow network access for setup. On iOS, install the source and target languages in Translate first. The preparation call checks availability and rejects with `MODEL_NOT_READY` if a pack is missing. This adapter requires the iOS 26 SDK and iOS 26 or newer.

To verify offline, prepare a pair, disable networking, restart the app and run `translate` directly.
