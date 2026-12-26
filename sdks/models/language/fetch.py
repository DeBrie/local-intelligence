"""Download and verify the MiniLM and English-to-Spanish Marian parity models."""
import hashlib
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[3] / "dist/parity/language"
MODELS = {
    "minilm": (
        "https://huggingface.co/Xenova/all-MiniLM-L6-v2/resolve/751bff37182d3f1213fa05d7196b954e230abad9",
        {
            "onnx/model_quantized.onnx": "afdb6f1a0e45b715d0bb9b11772f032c399babd23bfc31fed1c170afc848bdb1",
            "vocab.txt": "07eced375cec144d27c900241f3e339478dec958f92fddbc551f295c992038a3",
        },
    ),
    "opus-en-es": (
        "https://huggingface.co/Xenova/opus-mt-en-es/resolve/4b002a4c7edd54a7ced58877258b87f7efd3f892",
        {
            "onnx/encoder_model_quantized.onnx": "03434edd1147e6c49e22066e9dc5888235e99cc35a6711d1c4ea5b06455d5da9",
            "onnx/decoder_model_quantized.onnx": "2b45074cc819f1d901e40510d7bc0781d99327d16c7eca04518c4ee0c3d6ba10",
            "source.spm": "4dd547c24816a335e7b0b2e63376a8f1b3cbfc671eda5ab808dd44fdadaa8791",
            "target.spm": "e236ee6d866b635c0142114f8647f39831f9d92534aa2aad75c942f6a78ad0e3",
            "vocab.json": "b074b4cca0036ade5a39ea97faabd534e1015482c480fc2cb02c6481983eb163",
            "config.json": "499eae1f97eeba63172fc884f92fd727ae803b7ceb79c0f653aa4b011152af2f",
        },
    ),
}


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as file:
        for chunk in iter(lambda: file.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def fetch():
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


if __name__ == "__main__":
    fetch()
