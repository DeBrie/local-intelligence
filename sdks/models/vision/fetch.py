"""Install verified vision and OCR packages. Test images are separate upstream downloads."""
import argparse
from pathlib import Path
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from cdn import checksum as digest, install_model

ROOT = Path(__file__).resolve().parents[3] / "dist/parity/vision"
CLIP_ID = "clip-vit-base-patch32-int8"
CLIP = "https://huggingface.co/Xenova/clip-vit-base-patch32/resolve/6b7c523703ae26e39be4b03774966f8571c7f523"
CLIP_FILES = {
    "onnx/vision_model_quantized.onnx": "583fd1110a514667812fee7d684952aaf82a99b959760c8d7dca7e0ab9839299",
    "onnx/text_model_quantized.onnx": "73baab855d406190da9faa498cfedf65f15cf309f4cc7385b7b032e6d08e5c3a",
    "tokenizer.json": "f7f3b7af117d467b58374797691a6438d3e6b9e9cef800dfd5dced7f697a90cd",
}
SMOLVLM = "https://huggingface.co/ggml-org/SmolVLM-256M-Instruct-GGUF/resolve/b9e4379657e1450d04d02eec8e345667265b0a00"
SMOLVLM_FILES = {
    "SmolVLM-256M-Instruct-Q8_0.gguf": "2a31195d3769c0b0fd0a4906201666108834848db768af11de1d2cef7cd35e65",
    "mmproj-SmolVLM-256M-Instruct-Q8_0.gguf": "7e943f7c53f0382a6fc41b6ee0c2def63ba4fded9ab8ed039cc9e2ab905e0edd",
}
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
    download(ROOT, name, checksum, url)


def download(folder, name, checksum, url):
    path = folder / name
    if path.exists():
        if digest(path) != checksum:
            raise ValueError(f"Unexpected digest for {path}, refusing to overwrite it")
        return
    with tempfile.TemporaryDirectory(dir=folder) as temp:
        staged = Path(temp) / name
        subprocess.run(
            ["curl", "-fsSL", "--retry", "2", "--max-time", "180", url, "-o", str(staged)],
            check=True,
        )
        if digest(staged) != checksum:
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
    options = parser.add_mutually_exclusive_group()
    options.add_argument("--models-only", action="store_true", help="Skip downloading test images")
    options.add_argument("--smolvlm-only", action="store_true", help="Fetch only the optional Q8 model and projector")
    options.add_argument("--clip-only", action="store_true", help="Fetch only the optional CLIP image and text encoders")
    args = parser.parse_args()
    if args.clip_only:
        folder = ROOT / CLIP_ID
        folder.mkdir(parents=True, exist_ok=True)
        for name, expected in CLIP_FILES.items():
            download(folder, Path(name).name, expected, f"{CLIP}/{name}")
    elif args.smolvlm_only:
        folder = ROOT / "smolvlm"
        folder.mkdir(parents=True, exist_ok=True)
        for name, expected in SMOLVLM_FILES.items():
            download(folder, name, expected, f"{SMOLVLM}/{name}")
    else:
        fetch(args.models_only)
