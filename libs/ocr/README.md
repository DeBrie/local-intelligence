# @local-intelligence/ocr

Read text from a local JPEG or PNG and get the position of each line so you can highlight it in the image.

**React Native for iOS and Android** · [Node.js SDK](https://www.npmjs.com/package/@local-intelligence/sdk) · [All Local Intelligence SDKs](https://github.com/DeBrie/local-intelligence#choose-an-sdk)

## Installation

```sh
npm install @local-intelligence/core @local-intelligence/ocr
```

For iOS, run `pod install` in the iOS directory. Rebuild the app on each target platform.

## Usage

```ts
import { extractText } from '@local-intelligence/ocr';

const { text, lines } = await extractText(absoluteImagePath);
```

Supply an absolute path to a local JPEG or PNG. Render PDF pages to images first. Each line contains `text` and normalized `bounds` with `x`, `y`, `width` and `height` measured from the top left. For portable results, use upright images with Latin text.

Core downloads PP-OCRv4 (about 16 MB) on first use and verifies it before installation. Later calls use the cached model offline. To set up in advance, call `prepareDefaultModel('ocr')` from Core. A failed download rejects the request.

Use `extractText(path, { provider: 'platform' })` for Apple Vision on iOS or [bundled ML Kit Latin text recognition](https://developers.google.com/ml-kit/vision/text-recognition/v2/android) on Android.
