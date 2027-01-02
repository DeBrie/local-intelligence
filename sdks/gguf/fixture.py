"""Install the exact test-only SmolLM2 conversion used by the mobile smoke tests."""

import hashlib
from pathlib import Path
import subprocess
import tempfile

MODEL = Path(__file__).resolve().parents[2] / "dist/benchmarks/smollm2-135m-instruct-q4_k_m.gguf"
URL = (
    "https://huggingface.co/bartowski/SmolLM2-135M-Instruct-GGUF/"
    "resolve/09816acd5d99df7be770d85ea30822623dab342c/SmolLM2-135M-Instruct-Q4_K_M.gguf"
)
SHA256 = "2e8040ceae7815abe0dcb3540b9995eaa1fa0d2ca9e797d0a635ae4433c68c2d"
SIZE = 105454432


def verify(path):
    if path.is_file() and not path.is_symlink() and path.stat().st_size == SIZE:
        with path.open("rb") as stream:
            if hashlib.file_digest(stream, "sha256").hexdigest() == SHA256:
                return
    raise ValueError(f"Expected pinned SmolLM2 GGUF at {path}")


def install(path):
    if path.exists() or path.is_symlink():
        verify(path)
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=path.parent) as temp:
        downloaded = Path(temp) / "fixture.gguf"
        subprocess.run(
            ["curl", "--fail", "--location", "--proto", "=https", "--retry", "2",
             "--max-filesize", str(SIZE), "--output", str(downloaded), URL],
            check=True,
        )
        verify(downloaded)
        path.hardlink_to(downloaded)


if __name__ == "__main__":
    install(MODEL)
    print(f"Verified {MODEL.name} ({SHA256})")
