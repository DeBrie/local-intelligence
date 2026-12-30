"""Check both release trains, or update one without changing any other metadata."""
import argparse
import json
import re
import tomllib
import xml.etree.ElementTree as ET
from pathlib import Path

WEB = Path("sdks/web/package.json")
DART = Path("sdks/flutter/pubspec.yaml")
NODE = Path("sdks/typescript/package.json")
NUGET = Path("sdks/csharp/LocalIntelligence.csproj")
ANDROID = Path("sdks/android/build.gradle.kts")
CRATES = ("tokenizer", "retrieval", "runtime", "sdk")
LIBS = sorted(Path("libs").glob("*/package.json"))
LOCK = Path("package-lock.json")


def semver(value):
    if not re.fullmatch(r"(?:0|[1-9]\d*)(?:\.(?:0|[1-9]\d*)){2}", value):
        raise ValueError(f"Expected stable X.Y.Z version, got {value!r}")
    return tuple(map(int, value.split(".")))


def check(train):
    versions = {}
    if train == "web":
        data = json.loads(WEB.read_text())
        if data["name"] != "@local-intelligence/web":
            raise ValueError("Unexpected browser package name")
        versions[str(WEB)] = data["version"]
    elif train == "sdk":
        versions[str(DART)] = re.search(r"(?m)^version: (.+)$", DART.read_text())[1]
        versions[str(WEB)] = check("web")
        for crate in CRATES:
            path = Path("rust", crate, "Cargo.toml")
            data = tomllib.loads(path.read_text())
            versions[str(path)] = data["package"]["version"]
            for name, dep in data["dependencies"].items():
                if name.startswith("local-intelligence"):
                    versions[f"{crate} -> {name}"] = dep["version"]
        versions[str(NODE)] = json.loads(NODE.read_text())["version"]
        versions[str(NUGET)] = ET.parse(NUGET).findtext(".//Version")
        versions[str(ANDROID)] = re.search(r'(?m)^    version = "([^"]+)"', ANDROID.read_text())[1]
    elif train == "rn":
        packages = json.loads(LOCK.read_text())["packages"]
        for path in LIBS:
            data = json.loads(path.read_text())
            if data["name"] != "@local-intelligence/" + path.parent.name:
                raise ValueError(f"Unexpected package name in {path}")
            for label, pkg in [(str(path), data), ("lock " + str(path), packages[str(path.parent)])]:
                versions[label] = pkg["version"]
                if path.parent.name != "core":
                    peer = pkg["peerDependencies"]["@local-intelligence/core"]
                    if not peer.startswith("^"):
                        raise ValueError(f"Expected a caret peer range in {label}")
                    versions[label + " peer"] = peer[1:]
    else:
        raise ValueError("Expected sdk or rn")
    if len(set(versions.values())) != 1:
        raise ValueError(f"Release version mismatch: {versions}")
    version = next(iter(versions.values()))
    semver(version)
    return version


def bump(train, new):
    old = check(train)
    if semver(new) <= semver(old):
        raise ValueError(f"{new} must be newer than {old}")
    changes = {}
    if train == "sdk":
        for crate in CRATES:
            path = Path("rust", crate, "Cargo.toml")
            changes[path] = re.sub(r'(?m)^((?:local-intelligence[\w-]* = \{ )?version = ")' +
                                   re.escape(old) + '"', rf'\g<1>{new}"', path.read_text())
        lock = Path("rust/Cargo.lock")
        changes[lock] = re.sub(r'(name = "local-intelligence(?:-sdk|-tokenizer|-retrieval)?"\nversion = ")' +
                               re.escape(old) + '"', rf'\g<1>{new}"', lock.read_text())
        for path, pattern in [(WEB, '"version": "{}"'), (DART, 'version: {}'),
                              (NUGET, '<Version>{}</Version>'), (NODE, '"version": "{}"'),
                              (ANDROID, '    version = "{}"')]:
            changes[path] = path.read_text().replace(pattern.format(old), pattern.format(new), 1)
    else:
        def update(text):
            return text.replace(f'"version": "{old}"', f'"version": "{new}"', 1).replace(
                f'"@local-intelligence/core": "^{old}"', f'"@local-intelligence/core": "^{new}"')
        for path in LIBS:
            changes[path] = update(path.read_text())
        changes[LOCK] = re.sub(r'(?ms)^    "libs/[^"/]+": \{.*?^    \}', lambda m: update(m[0]), LOCK.read_text())
    for path, text in changes.items():
        path.write_text(text)
    if check(train) != new:
        raise ValueError("Version update incomplete")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("train", choices=["sdk", "rn"])
    parser.add_argument("version", nargs="?")
    args = parser.parse_args()
    if args.version:
        bump(args.train, args.version)
    print(check(args.train))
