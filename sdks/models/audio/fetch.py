"""Download verified speech options. Kokoro (Apache 2.0) is the default.
MMS-TTS English is only for non-commercial evaluation (CC BY-NC 4.0).
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from cdn import install_model

ROOT = Path(__file__).resolve().parents[3] / "dist/parity/audio"
TTS = "https://huggingface.co/Xenova/mms-tts-eng/resolve/3f8955a2adbd6487ce57420620d4916de22b9dac"
JFK = "https://raw.githubusercontent.com/ggml-org/whisper.cpp/b0a11594aec50892a02cd8d129eee2dfe93a8bb8/samples/jfk.wav"

MMS_FILES = [
    ("tts/model_quantized.onnx", f"{TTS}/onnx/model_quantized.onnx", "13cf610a20d9bec7d8948801ab073a65d85bf65b793927e3243f6fbf367cd0a5"),
    ("tts/vocab.json", f"{TTS}/vocab.json", "304f7e71c40d601f9b89d81904609512eebe96b2a941f0a251fc0c9f397bcc45"),
]
TEST_FILES = [
    ("jfk.wav", JFK, "59dfb9a4acb36fe2a2affc14bacbee2920ff435cb13cc314a08c13f66ba7860e"),
]


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


CDN = "https://cdn.localintelligence.dev/models"
KOKORO = Path(__file__).resolve().parent / "kokoro"


def install(root, files):
    for name, url, expected in files:
        path = root / name
        if path.is_file():
            if sha256(path) != expected:
                raise ValueError(f"Unexpected digest for {path}, refusing to overwrite it")
            continue
        path.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=path.parent) as temp:
            stage = Path(temp) / "download"
            subprocess.run(["curl", "-fsSL", "--retry", "2", "--max-time", "300", url, "-o", str(stage)], check=True)
            if sha256(stage) != expected:
                raise RuntimeError(f"Checksum mismatch for {name}")
            stage.replace(path)


def fetch(speech, root, speech_only):
    if speech == "mms-evaluation":
        print("MMS-TTS English is for non-commercial evaluation only (CC BY-NC 4.0).", flush=True)
        install(root, MMS_FILES)
    else:
        manifest = KOKORO / f"{speech}.json"
        metadata = json.loads(manifest.read_text())
        model_id = metadata["id"]
        base = f"{CDN}/{model_id}/latest"
        directory = root / model_id
        print(f"Installing {model_id} and four US English voices (Apache 2.0) in {directory}", flush=True)
        # Pin the complete manifest locally. A modified CDN response cannot change
        # the file list, output paths or trusted checksums.
        files = [(name, f"{base}/{name}", asset["sha256"]) for name, asset in metadata["files"].items()]
        files.append(("metadata.json", f"{base}/metadata.json", sha256(manifest)))
        install(directory, files)
    if not speech_only:
        install_model("wav2vec2-base-960h-int8", root / "asr")
        install(root, TEST_FILES)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--speech", choices=["int8", "uint8", "mms-evaluation"], default="int8",
                        help="Kokoro INT8 (default), Kokoro UINT8, or explicitly opt in to non-commercial MMS")
    parser.add_argument("--speech-only", action="store_true", help="Skip transcription fixtures")
    parser.add_argument("--output", type=Path, default=ROOT, help="Parent directory for model folders")
    args = parser.parse_args(argv)
    fetch(args.speech, args.output, args.speech_only)


if __name__ == "__main__":
    main()
