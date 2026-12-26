"""Install the pinned SmolLM2-135M-Instruct ONNX graph and tokenizer for parity checks."""

import hashlib
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[3] / "dist/parity/chat"
BASE = "https://huggingface.co/HuggingFaceTB/SmolLM2-135M-Instruct/resolve/12fd25f77366fa6b3b4b768ec3050bf629380bac"
FILES = {
    "onnx/model_quantized.onnx": "ecc1a19eece6494e2963cf74f78ace35916e8d0b803168ddd41db00979f18e39",
    "tokenizer.json": "9ca9acddb6525a194ec8ac7a87f24fbba7232a9a15ffa1af0c1224fcd888e47c",
}


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def fetch():
    ROOT.mkdir(parents=True, exist_ok=True)
    for name, digest in FILES.items():
        path = ROOT / Path(name).name
        if path.is_file():
            if sha256(path) != digest:
                raise ValueError(f"Unexpected digest for {path}, refusing to overwrite it")
            continue
        with tempfile.TemporaryDirectory(dir=ROOT) as temp:
            stage = Path(temp) / "download"
            subprocess.run(["curl", "-fsSL", "--retry", "2", "--max-time", "300", f"{BASE}/{name}", "-o", str(stage)], check=True)
            if sha256(stage) != digest:
                raise RuntimeError(f"Checksum mismatch for {name}")
            stage.replace(path)


if __name__ == "__main__":
    fetch()
