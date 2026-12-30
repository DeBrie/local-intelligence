"""Resolve a full release in a clean consumer, including React Native peer dependencies."""
import argparse
import json
import subprocess
import tempfile
from pathlib import Path

from versions import LIBS, check


def verify(packages, expected):
    for name, version in expected.items():
        installed = packages.get("node_modules/" + name, {}).get("version")
        if installed != version:
            raise ValueError(f"Expected {name}@{version}, npm resolved {installed}")
    for path in packages:
        if "/node_modules/@local-intelligence/core" in path:
            raise ValueError(f"Unexpected nested copy of Core at {path}")


def install(train, directory=None):
    version = check(train)
    names = [p.parent.name for p in LIBS] if train == "rn" else [train]
    expected = {"@local-intelligence/" + name: version for name in names}
    if directory:
        specs = [str((directory / f"local-intelligence-{name}-{version}.tgz").resolve()) for name in names]
    else:
        # Use the same unpinned request as a new consumer. Peer resolution can
        # silently choose an older Core even when its latest tag is correct.
        specs = list(expected)
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        (root / "package.json").write_text('{"private":true}')
        subprocess.run(["npm", "install", "--ignore-scripts", "--strict-peer-deps", "--no-audit",
                        "--no-fund", "--prefer-online", "--package-lock=true",
                        "--registry=https://registry.npmjs.org/", *specs], cwd=root, check=True)
        verify(json.loads((root / "package-lock.json").read_text())["packages"], expected)
        subprocess.run(["npm", "ls", "--depth=0"], cwd=root, check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("train", choices=("rn", "sdk", "web"))
    parser.add_argument("directory", nargs="?", type=Path, help="test local archives instead of the registry")
    args = parser.parse_args()
    install(args.train, args.directory)
