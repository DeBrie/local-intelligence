# Vision and OCR

Build the Rust SDK with the `vision` feature. Run `python3 sdks/models/vision/fetch.py` from the repository root to download and verify the parity assets in `dist/parity/vision`. Only setup needs network access. The script checks SHA-256 digests and extracts two graphs from the RapidOCR wheel without installing or importing it.

Each request takes a trusted `modelPath` directory and an `imagePath` pointing to an upright JPEG or PNG. The decoder accepts images up to 24 megapixels and 8,192 pixels per side. Rasterize documents and apply orientation before inference. All boxes use fractional `x`, `y`, `width` and `height` measured from the top left. The optional `minConfidence` ranges from 0 to 1. Vision operations return up to `limit` results (1–1,000).

| Operation | Files in modelPath | Result |
| --- | --- | --- |
| `vision.classify` | `mobilenet.onnx`, `imagenet.txt` | An array of labels and confidence scores in descending order. Defaults to 5 labels with a minimum score of 0. |
| `vision.detect` | `yolox.onnx`, `coco.txt` | Objects with `bounds` and `labels`. Defaults to 100 detections with a minimum score of 0.35. |
| `ocr` | `det.onnx`, `rec.onnx` | Newline-separated `text` and `lines` containing text and bounds. Defaults to minimum recognition confidence of 0.5. |

OCR detects horizontal text regions and recognizes upright lines in reading order. Rotate skewed input first and split dense pages with more than 256 regions. The recognizer reads the character dictionary embedded in the model. Recognition quality depends on the typeface, script and resolution.

## Reproduce the checks

Set `ORT_DYLIB_PATH` to an ONNX Runtime shared library supporting API 20. The [cases](cases.json) resolve paths relative to `dist/parity`.

```sh
python3 sdks/models/vision/fetch.py
cargo test --locked --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features vision vision -- --include-ignored
```

## Model and fixture sources

- Classification uses [ONNX Model Zoo MobileNet v2 opset 12](https://github.com/onnx/models/tree/main/validated/vision/classification/mobilenet) with [PyTorch Hub ImageNet labels](https://github.com/pytorch/hub/blob/master/imagenet_classes.txt).
- Detection uses [OpenCV Zoo YOLOX](https://github.com/opencv/opencv_zoo/tree/main/models/object_detection_yolox) and [Darknet COCO labels](https://github.com/pjreddie/darknet/blob/master/data/coco.names).
- Text detection and recognition use PP-OCRv4 graphs from [RapidOCR 1.4.4](https://pypi.org/project/rapidocr-onnxruntime/1.4.4/).
- Test inputs come from [PyTorch Hub](https://github.com/pytorch/hub/blob/master/images/dog.jpg) and [Tesseract documentation](https://github.com/tesseract-ocr/tessdoc/blob/main/images/eurotext.png).

Review the respective distribution terms before shipping downloaded assets in an application.
