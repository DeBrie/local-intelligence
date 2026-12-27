# @local-intelligence/vision

Classify a photo or find individual objects in it. Use the bounding boxes to highlight detected objects in the image.

**React Native for iOS and Android** · [Node.js SDK](https://www.npmjs.com/package/@local-intelligence/sdk) · [All Local Intelligence SDKs](https://github.com/DeBrie/local-intelligence#choose-an-sdk)

## Installation

```sh
npm install @local-intelligence/core @local-intelligence/vision
```

For iOS, run `pod install` in the iOS directory. Rebuild the app on each target platform.

## Usage

```ts
import { classifyImage, detectObjects } from '@local-intelligence/vision';

const labels = await classifyImage(absoluteImagePath);
const objects = await detectObjects(absoluteImagePath);
```

Use absolute paths to upright local JPEG or PNG files. A label contains `label` and `confidence`. Each object has a list of labels, possibly empty, and normalized `bounds` with `x`, `y`, `width` and `height` measured from the top left.

On first use Core downloads and verifies only the requested model. Classification uses MobileNet V2 (about 14 MB) and detection uses YOLOX (about 36 MB). Later calls use the cached models offline. To set up in advance, call `prepareDefaultModel('vision.classify')` or `prepareDefaultModel('vision.detect')` from Core. A failed download rejects the request.

Pass `{ provider: 'platform' }` as the second argument to use Vision's built-in classifier on iOS or [bundled ML Kit models](https://developers.google.com/ml-kit/tips/installation-paths) on Android. For iOS platform detection, supply `{ modelPath }` with the absolute path to a compiled Core ML detector (`.mlmodelc`) that emits `VNRecognizedObjectObservation` results. Passing `modelPath` alone selects the platform adapter. To use your own compatible YOLOX directory, pass `{ provider: 'sdk', modelPath }`.

To verify offline, run both operations on a labeled photo and compare detections with known object positions. Labels and confidence scores can differ by platform.
