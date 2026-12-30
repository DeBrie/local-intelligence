"""Validate the exact SDK release inventory and prepare the SwiftPM tag tree."""
import hashlib
import subprocess
import tarfile
from pathlib import Path

from central import validate
from registry import npm, python_files, same
from versions import check


def assemble():
    version = check("sdk")
    assets = Path("assets-out")
    android = Path("staging/dev/localintelligence/local-intelligence") / version
    validate(android, version)
    aar = f"local-intelligence-{version}.aar"
    same((assets / aar).read_bytes(), (android / aar).read_bytes(), aar)
    for package in ("sdk", "web"):
        npm(package, assets, False, combined=True)
    flutter = f"local_intelligence-{version}.tar.gz"
    with tarfile.open(assets / flutter) as archive:
        spec = archive.extractfile("local_intelligence/pubspec.yaml").read().decode()
        if f"version: {version}" not in spec.splitlines():
            raise ValueError("Flutter package version mismatch")
        archive.getmember("local_intelligence/lib/local_intelligence.dart")
    wheels = python_files(assets, version)
    frameworks = ["local_intelligence_sdkFFI.xcframework.zip", "onnxruntime.xcframework.zip"]
    names = [aar, flutter, f"local-intelligence-web-{version}.tgz", f"LocalIntelligence.{version}.nupkg", f"local-intelligence-sdk-{version}.tgz",
             "local-intelligence-cpp-linux-x64.tar.gz", "local-intelligence-cpp-osx-arm64.tar.gz",
             "local-intelligence-cpp-win-x64.tar.gz",
             "swift-package.tar.gz", *frameworks, *(file.name for file in wheels)]
    same(set(assets.iterdir()), {assets / name for name in names}, "SDK release inventory")
    with tarfile.open(assets / "swift-package.tar.gz") as archive:
        archive.extractall(filter="data")
    manifest = Path("Package.swift").read_text()
    checksums = []
    for name in sorted(names):
        digest = hashlib.sha256((assets / name).read_bytes()).hexdigest()
        if name in frameworks:
            expected = f'https://github.com/DeBrie/local-intelligence/releases/download/{version}/{name}", checksum: "{digest}"'
            if expected not in manifest:
                raise ValueError(f"Swift manifest does not pin {name}")
        checksums.append(f"{digest}  {name}\n")
    Path("sdks/SHA256SUMS").write_text("".join(checksums))
    subprocess.run(["sha256sum", "--check", "../sdks/SHA256SUMS"], cwd=assets, check=True)


if __name__ == "__main__":
    assemble()
