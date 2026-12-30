# Vision and OCR

Build the Rust SDK with the `vision` feature. Run this command from the repository root with Python 3.9+ and curl to install all three model packages without test images.

```sh
python3 sdks/models/vision/fetch.py --models-only
```

The installer checks [pinned SHA-256 digests](../cdn.sha256) for the CDN downloads. Use `dist/parity/vision` as the shared `modelPath`. Each package's licence, notice and metadata live under `dist/parity/vision/<model-id>/`. Inference runs offline.

Each request takes a trusted `modelPath` directory and an `imagePath` pointing to an upright JPEG or PNG. The decoder accepts images up to 24 megapixels and 8,192 pixels per side. Rasterize documents and apply orientation before inference. All boxes use fractional `x`, `y`, `width` and `height` measured from the top left. The optional `minConfidence` ranges from 0 to 1. Vision operations return up to `limit` results (1–1,000).

| Operation | Model ID | Files in modelPath | Result |
| --- | --- | --- | --- |
| `vision.classify` | `mobilenet-v2-12` | `mobilenet.onnx`, `imagenet.txt` | An array of labels and confidence scores in descending order. Defaults to 5 labels with a minimum score of 0. |
| `vision.detect` | `yolox` | `yolox.onnx`, `coco.txt` | Objects with `bounds` and `labels`. Defaults to 100 detections with a minimum score of 0.35. |
| `ocr` | `pp-ocrv4` | `det.onnx`, `rec.onnx` | Newline-separated `text` and `lines` containing text and bounds. Defaults to minimum recognition confidence of 0.5. |

OCR detects horizontal text regions and recognizes upright lines in reading order. Rotate skewed input first and split dense pages with more than 256 regions. The recognizer reads the character dictionary embedded in the model. Recognition quality depends on the typeface, script and resolution.

## Optional image embeddings

[CLIP image search](../../VISUAL.md#search-images-by-text-or-another-image) uses separate image and text graphs. Run `python3 sdks/models/vision/fetch.py --clip-only` for the verified 156 MB pair. Use `dist/parity/vision` as `modelRoot` or `dist/parity/vision/clip-vit-base-patch32-int8` as `modelPath`. The model comes from a [pinned Xenova ONNX export](https://huggingface.co/Xenova/clip-vit-base-patch32/tree/6b7c523703ae26e39be4b03774966f8571c7f523) of [OpenAI CLIP](https://huggingface.co/openai/clip-vit-base-patch32).

## Reproduce the checks

Set `ORT_DYLIB_PATH` to an ONNX Runtime shared library supporting API 20. The [cases](cases.json) resolve paths relative to `dist/parity`. The default fetch also retrieves [dog.jpg](https://github.com/pytorch/hub/blob/master/images/dog.jpg) and [eurotext.png](https://github.com/tesseract-ocr/tessdoc/blob/main/images/eurotext.png) directly from their upstream repositories. Keep these test inputs out of distributed packages. The model licences do not cover the images.

```sh
python3 -m unittest discover -s sdks/models/vision
python3 sdks/models/vision/fetch.py
cargo test --locked --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features vision vision -- --include-ignored --skip vision::clip --skip real_segformer_mask_and_session_lifecycle
# Optional CLIP reference tokenizer, image retrieval and model lifecycle checks
python3 sdks/models/vision/fetch.py --clip-only
cargo test --locked --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features vision,retrieval vision::clip -- --include-ignored
```

## Model sources and distribution

The CDN packages preserve the upstream graph bytes. Include each model's `LICENSE.txt` and `NOTICE.txt` when redistributing it and identify any changes you make. The [CDN licence review](../CDN-LICENSES.md) covers the distributed files.

- [ONNX Model Zoo MobileNet v2](https://github.com/onnx/models/tree/c5cae0f1942c8d7727372c7b1f6b485aa39e4421/validated/vision/classification/mobilenet) uses Apache 2.0. The 1,000 labels come from [TorchVision's `_IMAGENET_CATEGORIES`](https://github.com/pytorch/vision/blob/4174d08e42fb04453a373a1208bb086913347adf/torchvision/models/_meta.py). The package notice includes the [BSD 3-Clause licence](https://github.com/pytorch/vision/blob/4174d08e42fb04453a373a1208bb086913347adf/LICENSE) for those labels, with trailing whitespace removed.
- [OpenCV Zoo YOLOX-S](https://github.com/opencv/opencv_zoo/tree/48b10fa505aeb51fbd127fc60a5c660040e823b7/models/object_detection_yolox) and the 80 names from its [`classes` tuple](https://github.com/opencv/opencv_zoo/blob/48b10fa505aeb51fbd127fc60a5c660040e823b7/models/object_detection_yolox/demo.py) use Apache 2.0.
- [RapidOCR 1.4.4](https://pypi.org/project/rapidocr-onnxruntime/1.4.4/) supplies both PP-OCRv4 graphs. Their digests match the [RapidOCR registry](https://github.com/RapidAI/RapidOCR/blob/7273a2a8f96ec140036b21888f7256e4d035078f/python/rapidocr/default_models.yaml#L310-L330), covered by its [Apache 2.0 model notice](https://github.com/RapidAI/RapidOCR/blob/7273a2a8f96ec140036b21888f7256e4d035078f/python/MODEL_LICENSES.md).

Both label files preserve class order and use one UTF-8 name per line with a final newline. The installer automatically replaces the two known older parity label files after verifying their digests. It refuses to overwrite custom files. Two classifier names and six detector names changed, including `crane` to `crane bird` at classifier index 134 and `motorbike` to `motorcycle` at detector index 3.

## Semantic segmentation

The native vision SDK accepts a local [SegFormer-B0 ADE20K export](https://huggingface.co/Xenova/segformer-b0-finetuned-ade-512-512/tree/d3e5499fa8701ff0453ca940a8dfeae39b2f1504). Review the upstream model terms before use. The files are separate from SDK releases. To install this specific graph with the SDK, use a writable root and keep the returned `modelPath`.

```json
{
  "op": "model.huggingface",
  "mode": "download",
  "repoId": "Xenova/segformer-b0-finetuned-ade-512-512",
  "revision": "d3e5499fa8701ff0453ca940a8dfeae39b2f1504",
  "files": ["onnx/model.onnx", "config.json", "preprocessor_config.json"],
  "modelRoot": "/absolute/cache",
  "maxDownloadBytes": 16000000
}
```

```json
{"op":"vision.segment","modelPath":"/returned/model/directory","imagePath":"/upright.jpg"}
```

The SDK resizes the full upright RGB frame to 512×512 and returns the raw decoder grid. The response includes `width` and `height` (both 128), 150 `labels` and a row-major `mask`. At grid coordinate (x, y), use `labels[mask[y * width + x]]`. Resize the mask with nearest-neighbor sampling to overlay it on the input. All pixels receive a class. Adjacent animals may form one region. No instance IDs or calibrated probabilities are provided.

On macOS, the repository dog photo gave the same class at 16,342 of 16,384 grid positions as a separate Pillow bilinear resize and Python ONNX Runtime 1.32.0 run with the pinned preprocessing config and a channel-wise argmax. This checks implementation agreement on one image. It does not measure segmentation quality or phone performance.

Segmentation keeps one idle session for the canonical model directory and runtime options. Switching directories or options replaces it. Use the SDK's `unload` operation to release an idle session before updating the graph in place. A concurrent call can report that the session is busy.

To run the optional offline regression, set `LI_SEGFORMER_DIR` to the model directory above and `ORT_DYLIB_PATH` to the runtime library. Use the existing vision fixture at `dist/parity/vision/dog.jpg`. Run from the repository root.

```sh
cargo test --manifest-path rust/Cargo.toml --locked --offline -p local-intelligence-sdk --features vision,retrieval --lib real_segformer_mask_and_session_lifecycle -- --ignored
```

The test checks the graph and image digests, the 150 labels and the grid shape and values. It checks the animal at the center and allows small differences at its boundary. It repeats inference with a warm session and after unloading.
