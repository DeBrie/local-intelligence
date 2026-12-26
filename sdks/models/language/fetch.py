"""Download and verify the MiniLM and English-to-Spanish Marian parity models."""
import hashlib
from pathlib import Path
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from cdn import install_model

ROOT = Path(__file__).resolve().parents[3] / "dist/parity/language"
MODELS = {
    "minilm": (
        "https://huggingface.co/Xenova/all-MiniLM-L6-v2/resolve/751bff37182d3f1213fa05d7196b954e230abad9",
        {
            "onnx/model_quantized.onnx": "afdb6f1a0e45b715d0bb9b11772f032c399babd23bfc31fed1c170afc848bdb1",
            "vocab.txt": "07eced375cec144d27c900241f3e339478dec958f92fddbc551f295c992038a3",
        },
    ),
}


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as file:
        for chunk in iter(lambda: file.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def fetch_embeddings():
    for name, (base, files) in MODELS.items():
        folder = ROOT / name
        folder.mkdir(parents=True, exist_ok=True)
        for remote, checksum in files.items():
            dest = folder / Path(remote).name
            if dest.is_file() and sha256(dest) == checksum:
                continue
            with tempfile.TemporaryDirectory(dir=folder) as temp:
                staged = Path(temp) / dest.name
                subprocess.run(
                    ["curl", "-fsSL", "--retry", "2", "--max-time", "300",
                     f"{base}/{remote}", "-o", str(staged)], check=True,
                )
                if sha256(staged) != checksum:
                    raise RuntimeError(f"Checksum mismatch for {remote}")
                staged.replace(dest)
        print(f"Verified {name} in {folder}")


def fetch():
    fetch_embeddings()
    install_model("opus-mt-en-es-int8", ROOT / "opus-en-es")


if __name__ == "__main__":
    fetch()
