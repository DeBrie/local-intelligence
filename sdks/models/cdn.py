"""Install the portable SDK default packages without downloading test fixtures."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
DEFAULTS = json.loads((HERE.parents[1] / "rust/sdk/src/defaults.json").read_text())
CDN = "https://cdn.localintelligence.dev/models"


def checksum(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def manifest_path(model_id):
    if model_id not in DEFAULTS.values():
        raise ValueError(f"Unknown SDK default {model_id}")
    if model_id == DEFAULTS["speech"]:
        return HERE / "audio/kokoro/int8.json"
    return HERE / "manifests" / f"{model_id}.json"


def install_model(model_id, directory, *, superseded=None, shared=False):
    """Use only the file names and SHA-256 digests in the reviewed local manifest."""
    manifest = manifest_path(model_id)
    model = json.loads(manifest.read_text())
    if model["id"] != model_id or model["license"] != "Apache-2.0":
        raise ValueError(f"Unexpected model identity or license for {model_id}")
    directory = Path(directory)
    directory.mkdir(parents=True, exist_ok=True)
    # Legacy vision fixtures share a single runtime directory for three packages.
    files = {"metadata.json": checksum(manifest)}
    files.update({name: info["sha256"] for name, info in model["files"].items()})
    updates = []
    with tempfile.TemporaryDirectory(dir=directory) as tmp:
        for name, expected in files.items():
            dest = directory / name
            if shared and name in ("metadata.json", "LICENSE.txt", "NOTICE.txt"):
                dest = directory / model_id / name
            if dest.exists():
                current = checksum(dest)
                if current == expected:
                    continue
                if current != (superseded or {}).get(name):
                    raise ValueError(f"Unexpected digest for {dest}, refusing to overwrite it")
            stage = Path(tmp) / name
            subprocess.run(["curl", "-fsSL", "--retry", "3", "--max-time", "600",
                            f"{CDN}/{model_id}/latest/{name}", "-o", str(stage)], check=True)
            if checksum(stage) != expected:
                raise ValueError(f"Checksum mismatch for {model_id}/{name}")
            updates.append((stage, dest))
        # Never publish a partial download or replace unrecognized local files.
        for stage, dest in reversed(updates):
            dest.parent.mkdir(parents=True, exist_ok=True)
            stage.replace(dest)
    print(f"Verified {model_id} in {directory}", flush=True)
    return directory


def install_defaults(output, operations=None):
    for operation in dict.fromkeys(operations or DEFAULTS):
        model_id = DEFAULTS[operation]
        install_model(model_id, output / model_id)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True, help="Local modelRoot directory")
    parser.add_argument("--only", nargs="+", choices=DEFAULTS, help="Select specific operations")
    args = parser.parse_args()
    install_defaults(args.output, args.only)
