"""Install verified vision and OCR packages. Test images are separate upstream downloads."""
import argparse
import hashlib
from pathlib import Path
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from cdn import install_model

ROOT = Path(__file__).resolve().parents[3] / "dist/parity/vision"
# Only replace the exact labels installed by the previous parity fetcher.
OLD_IMAGENET = "1f386e0d1cb6e28b9c2dac651c3dea6801e98ad1b41a14ce6bb1a093d72069f5"
OLD_COCO = "634a1132eb33f8091d60f2c346ababe8b905ae08387037aed883953b7329af84"
TEST_IMAGES = [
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


def download_test_image(name, checksum, url):
    path = ROOT / name
    if path.exists():
        if hashlib.sha256(path.read_bytes()).hexdigest() != checksum:
            raise ValueError(f"Unexpected digest for {path}, refusing to overwrite it")
        return
    with tempfile.TemporaryDirectory(dir=ROOT) as temp:
        staged = Path(temp) / name
        subprocess.run(
            ["curl", "-fsSL", "--retry", "2", "--max-time", "180", url, "-o", str(staged)],
            check=True,
        )
        if hashlib.sha256(staged.read_bytes()).hexdigest() != checksum:
            raise ValueError(f"Checksum mismatch for {name}")
        staged.replace(path)


def fetch(models_only=False):
    ROOT.mkdir(parents=True, exist_ok=True)
    install_model("mobilenet-v2-12", ROOT, shared=True, superseded={"imagenet.txt": OLD_IMAGENET})
    install_model("yolox", ROOT, shared=True, superseded={"coco.txt": OLD_COCO})
    install_model("pp-ocrv4", ROOT, shared=True)
    if not models_only:
        for image in TEST_IMAGES:
            download_test_image(*image)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--models-only", action="store_true", help="Skip downloading test images")
    fetch(parser.parse_args().models_only)
