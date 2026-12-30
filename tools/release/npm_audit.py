"""Read-only comparison of downloaded GitHub release assets with npm's latest tag."""
import argparse
import hashlib
import json
from pathlib import Path

from registry import get, npm_archives, npm_integrity, npm_visible, same
from versions import semver


def audit(train, version, directory):
    semver(version)
    tag = "v" + version if train == "rn" else version
    release = json.loads(get(f"https://api.github.com/repos/DeBrie/local-intelligence/releases/tags/{tag}") or b"{}")
    if release.get("tag_name") != tag or release["draft"] or release["prerelease"]:
        raise ValueError(f"Expected a stable GitHub release for {tag}")
    assets = {asset["name"]: asset["digest"] for asset in release["assets"] if asset["name"].endswith(".tgz")}
    if train != "rn":
        assets = {name: digest for name, digest in assets.items() if name.startswith(f"local-intelligence-{train}-")}
    same({path.name for path in directory.glob("*.tgz")}, set(assets), "GitHub tarball set")
    for path in directory.glob("*.tgz"):
        with path.open("rb") as stream:
            digest = "sha256:" + hashlib.file_digest(stream, "sha256").hexdigest()
        same(digest, assets[path.name], path.name)
    packages = npm_archives(train, directory, version)
    missing = []
    for name, path in packages.items():
        found = npm_visible(name, version, npm_integrity(path))
        print(f"{'Verified' if found else 'Missing'} @local-intelligence/{name}@{version}", flush=True)
        if not found:
            missing.append(name)
    return missing


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("train", choices=("rn", "sdk", "web"))
    parser.add_argument("version", help="stable version without the v prefix")
    parser.add_argument("directory", type=Path, help="directory with only the selected .tgz files")
    args = parser.parse_args()
    if audit(args.train, args.version, args.directory):
        raise SystemExit(1)
