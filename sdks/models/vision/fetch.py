"""Fetch checksum-pinned vision graphs, labels and fixtures. Requires Python 3.9+ and curl."""
import hashlib
from pathlib import Path
import subprocess
import tempfile
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[3] / "dist/parity/vision"
# Filename, SHA-256, source URL. The RapidOCR wheel is only a data archive.
ASSETS = [
    (
        "mobilenet.onnx",
        "c0c3f76d93fa3fd6580652a45618618a220fced18babf65774ed169de0432ad5",
        "https://media.githubusercontent.com/media/onnx/models/main/validated/vision/classification/mobilenet/model/mobilenetv2-12.onnx",
    ),
    (
        "imagenet.txt",
        "1f386e0d1cb6e28b9c2dac651c3dea6801e98ad1b41a14ce6bb1a093d72069f5",
        "https://raw.githubusercontent.com/pytorch/hub/master/imagenet_classes.txt",
    ),
    (
        "yolox.onnx",
        "c5c2d13e59ae883e6af3b45daea64af4833a4951c92d116ec270d9ddbe998063",
        "https://media.githubusercontent.com/media/opencv/opencv_zoo/main/models/object_detection_yolox/object_detection_yolox_2022nov.onnx",
    ),
    (
        "coco.txt",
        "634a1132eb33f8091d60f2c346ababe8b905ae08387037aed883953b7329af84",
        "https://raw.githubusercontent.com/pjreddie/darknet/master/data/coco.names",
    ),
    (
        "dog.jpg",
        "f3f87bb8ab3c26c7ecfd3ac60421d7f32b0503d1d6c5baf8bac42ed93d86351a",
        "https://raw.githubusercontent.com/pytorch/hub/master/images/dog.jpg",
    ),
    (
        "sample.png",
        "c1e0e7b3df632c26536a959197bb189faa55694f1f914b8447ec5a737bd7594d",
        "https://raw.githubusercontent.com/tesseract-ocr/tessdoc/main/images/eurotext.png",
    ),
]
OCR = (
    "rapidocr.whl",
    "971d7d5f223a7a808662229df1ef69893809d8457d834e6373d3854bc1782cbf",
    "https://files.pythonhosted.org/packages/ba/12/1e5497183bdbe782dbb91bad1d0d2297dba4d2831b2652657f7517bfc6df/rapidocr_onnxruntime-1.4.4-py3-none-any.whl",
)


def matches(path, checksum):
    return path.is_file() and hashlib.sha256(path.read_bytes()).hexdigest() == checksum


def download(folder, name, checksum, url):
    path = folder / name
    if not matches(path, checksum):
        print("Downloading", name)
        with tempfile.TemporaryDirectory(dir=folder) as temp:
            staged = Path(temp) / name
            subprocess.run(
                ["curl", "-fsSL", "--retry", "2", "--max-time", "180", url, "-o", str(staged)],
                check=True,
            )
            if not matches(staged, checksum):
                raise ValueError(f"Checksum mismatch for {name}")
            staged.replace(path)
    return path


def fetch():
    ROOT.mkdir(parents=True, exist_ok=True)
    for artifact in ASSETS:
        download(ROOT, *artifact)
    models = {
        "det": "d2a7720d45a54257208b1e13e36a8479894cb74155a5efe29462512d42f49da9",
        "rec": "48fc40f24f6d2a207a2b1091d3437eb3cc3eb6b676dc3ef9c37384005483683b",
    }
    if all(matches(ROOT / f"{name}.onnx", sha) for name, sha in models.items()):
        return
    with tempfile.TemporaryDirectory(dir=ROOT) as temp:
        with ZipFile(download(Path(temp), *OCR)) as wheel:
            for name, checksum in models.items():
                entry = f"rapidocr_onnxruntime/models/ch_PP-OCRv4_{name}_infer.onnx"
                staged = Path(temp) / f"{name}.onnx"
                staged.write_bytes(wheel.read(entry))
                if not matches(staged, checksum):
                    raise ValueError(f"Checksum mismatch for {name}")
                staged.replace(ROOT / staged.name)


if __name__ == "__main__":
    fetch()
