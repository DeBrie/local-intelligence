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

## Find photos with a phrase or another photo

Build Vision and Core from this checkout. Use the shared model manager to install the [CLIP package](https://github.com/DeBrie/local-intelligence/blob/main/sdks/VISUAL.md#search-images-by-text-or-another-image) once in an app-owned absolute directory. The download is about 156 MB. Subsequent embedding calls are offline.

```ts
import { models } from '@local-intelligence/core';
import { embedImage, embedImageQuery } from '@local-intelligence/vision';

const options = { modelRoot: absoluteModelDirectory };
await models('download', 'vision.embed', options.modelRoot);
const photo = await embedImage(absoluteImagePath, options);
const query = await embedImageQuery('a dog in the grass', options);
const similarity = photo.reduce((sum, x, i) => sum + x * query[i], 0);
```

Both functions return 512 normalized components. For a collection, save each photo vector in a dedicated [VectorStore](https://github.com/DeBrie/local-intelligence/blob/main/libs/vector-store/README.md) with `modelId: 'clip-vit-base-patch32-int8'` and `embeddingDimensions: 512`. Pass either vector to `store.search`. Only the centre square of each photo is encoded. Keep queries under 76 content tokens.

## Label regions in a photo

Install the [pinned SegFormer graph and labels](https://github.com/DeBrie/local-intelligence/tree/main/sdks/models/vision#semantic-segmentation) first. Pass the directory containing `model.onnx` and `config.json`.

```ts
import { segmentImage } from '@local-intelligence/vision';

const { mask, labels, width, height } = await segmentImage(absoluteImagePath, {
  modelPath: absoluteModelDirectory,
});
const center = labels[mask[Math.floor(height / 2) * width + Math.floor(width / 2)]];
```

The 128×128 grid spans the full upright image. A label identifies the predicted class at a location. Use nearest-neighbor sampling when displaying the class grid at a different resolution.
