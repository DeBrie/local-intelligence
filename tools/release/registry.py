"""Public registry checks. Treat only a genuine 404 as an unpublished version."""
import base64
import hashlib
import io
import json
import os
import subprocess
import sys
import tarfile
import time
import urllib.error
import urllib.request
import zipfile
from pathlib import Path

from versions import CRATES, LIBS, check, semver


def get(url):
    request = urllib.request.Request(url, headers={"User-Agent": "LocalIntelligence-release (github.com/DeBrie/local-intelligence)"})
    try:
        with urllib.request.urlopen(request, timeout=90) as response:
            return response.read()
    except urllib.error.HTTPError as error:
        if error.code == 404:
            return None
        raise


def wait_for(check_public, attempts=40):
    for attempt in range(attempts):
        if check_public():
            return
        if attempt + 1 < attempts:
            time.sleep(15)
    raise RuntimeError("The published version did not appear on the public registry")


def same(actual, expected, name):
    if actual != expected:
        raise ValueError(f"{name} does not match the verified release")


def npm_archives(train, directory, version, *, combined=False):
    semver(version)
    if train not in ("rn", "sdk", "web"):
        raise ValueError("Expected rn, sdk or web")
    names = [train] if train in ("sdk", "web") else ["core"] + [
        p.parent.name for p in LIBS if p.parent.name != "core"]
    packages = [directory / f"local-intelligence-{name}-{version}.tgz" for name in names]
    if combined and train in ("sdk", "web"):
        same(set(directory.glob(f"local-intelligence-{train}-*.tgz")), set(packages), "npm package set")
    else:
        same(set(directory.glob("*.tgz")), set(packages), "npm package set")
    # Validate the entire set before publishing core.
    for name, path in zip(names, packages):
        with tarfile.open(path) as archive:
            pkg = json.load(archive.extractfile("package/package.json"))
            same((pkg["name"], pkg["version"]), ("@local-intelligence/" + name, version), path)
            for key in ("main", "types", "module", "react-native"):
                if key in pkg:
                    archive.getmember("package/" + pkg[key].removeprefix("./"))
            if train == "rn" and name != "core":
                same(pkg["peerDependencies"]["@local-intelligence/core"], "^" + version, f"{name} core peer")
            if name == "web":
                archive.getmember("package/" + pkg["exports"]["default"].removeprefix("./"))
            if name == "sdk":
                targets = ["linux-arm64", "linux-x64", "darwin-arm64", "darwin-x64"]
                if semver(version) >= (0, 3, 0):
                    same(set(pkg["os"]), {"darwin", "linux", "win32"}, "Node operating systems")
                    same(set(pkg["cpu"]), {"x64", "arm64"}, "Node architectures")
                    targets.extend(["win32-x64", "win32-arm64"])
                for target in targets:
                    archive.getmember(f"package/dist/sdks/typescript/local_intelligence_sdk.{target}.node")
    return dict(zip(names, packages))


def npm_integrity(path):
    with path.open("rb") as stream:
        return "sha512-" + base64.b64encode(hashlib.file_digest(stream, "sha512").digest()).decode()


def npm_visible(name, version, integrity):
    url = f"https://registry.npmjs.org/@local-intelligence%2f{name}"
    raw = get(url)
    if raw is None:
        return False
    metadata = json.loads(raw)
    latest = metadata["dist-tags"].get("latest")
    if latest and semver(latest) > semver(version):
        raise ValueError(f"{name} latest is already newer than {version}")
    entry = metadata["versions"].get(version)
    if entry is None:
        return False
    same(entry["dist"]["integrity"], integrity, name)
    same(latest, version, f"{name} latest")
    return True


def npm(train, directory, publish, *, combined=False):
    version = check(train)
    packages = npm_archives(train, directory, version, combined=combined)
    if not publish:
        return

    # Check every existing release before writing anything. A retry must
    # never mix different tarballs under a single fixed version.
    digests = {}
    for name, path in packages.items():
        integrity = npm_integrity(path)
        if npm_visible(name, version, integrity):
            print(f"Verified @local-intelligence/{name}@{version}", flush=True)
        else:
            digests[name] = (path, integrity)

    pending = {}
    for name, (path, integrity) in digests.items():
        try:
            subprocess.run(["npm", "publish", str(path.resolve()), "--ignore-scripts", "--access",
                            "public", "--provenance", "--registry=https://registry.npmjs.org/"], check=True)
        except subprocess.CalledProcessError:
            workflow = "publish.yaml" if train == "rn" else "sdk-publish.yml"
            print(f"Check @local-intelligence/{name} publisher settings for {workflow}, "
                  "environment publish and direct publishing. Check registry processing before retrying.",
                  file=sys.stderr)
            raise
        # npm can accept a tarball well before serving it. Keep core first,
        # then allow processing of independent features to overlap.
        if name == "core":
            wait_for(lambda: npm_visible(name, version, integrity), attempts=240)
            print(f"Verified @local-intelligence/{name}@{version}", flush=True)
        else:
            pending[name] = integrity

    def verified():
        for name, integrity in list(pending.items()):
            if npm_visible(name, version, integrity):
                del pending[name]
                print(f"Verified @local-intelligence/{name}@{version}", flush=True)
        return not pending

    wait_for(verified, attempts=240)


def crates(version):
    for folder in CRATES:
        name = "local-intelligence" + ("" if folder == "runtime" else "-" + folder)
        url = f"https://index.crates.io/lo/ca/{name}"

        def visible():
            versions = (get(url) or b"").splitlines()
            data = next((v for v in map(json.loads, versions) if v["vers"] == version), None)
            if not data:
                return False
            same(data["yanked"], False, name)
            body = get(f"https://static.crates.io/crates/{name}/{name}-{version}.crate")
            if body is None:
                return False
            same(hashlib.sha256(body).hexdigest(), data["cksum"], name)
            with tarfile.open(fileobj=io.BytesIO(body), mode="r:gz") as package:
                info = json.load(package.extractfile(f"{name}-{version}/.cargo_vcs_info.json"))
                same(info["git"]["sha1"], os.environ["GITHUB_SHA"], name)
            return True

        if not visible():
            subprocess.run(["cargo", "publish", "--locked", "--registry", "crates-io",
                            "--manifest-path", "rust/Cargo.toml", "-p", name], check=True)
            wait_for(visible)
        print(f"Verified {name}@{version}", flush=True)


def python_files(directory, version):
    wheels = sorted(directory.glob(f"local_intelligence_sdk-{version}-*.whl"))
    markers = ["macosx", "manylinux"]
    if semver(version) >= (0, 3, 0):
        markers.append("win_amd64")
    same(len(wheels), len(markers), "Python wheel count")
    for marker in markers:
        same(sum(marker in path.name for path in wheels), 1, marker)
    return wheels


def pypi(directory, version):
    response = get(f"https://pypi.org/pypi/local-intelligence-sdk/{version}/json")
    if not response:
        return False
    public = {file["filename"]: file for file in json.loads(response)["urls"]}
    for file in python_files(directory, version):
        if file.name not in public:
            return False
        same(public[file.name]["yanked"], False, file.name)
        same(public[file.name]["digests"]["sha256"], hashlib.sha256(file.read_bytes()).hexdigest(), file.name)
    return True


def nuget(directory, version):
    body = get(f"https://api.nuget.org/v3-flatcontainer/localintelligence/{version}/localintelligence.{version}.nupkg")
    if not body:
        return False
    # NuGet adds a repository signature after validation.
    with zipfile.ZipFile(directory / f"LocalIntelligence.{version}.nupkg") as expected, zipfile.ZipFile(io.BytesIO(body)) as actual:
        same(set(actual.namelist()) - {".signature.p7s"}, set(expected.namelist()), "NuGet files")
        for file in expected.namelist():
            same(actual.read(file), expected.read(file), file)
    return True


if __name__ == "__main__":
    action, train, directory = sys.argv[1:]
    version = check(train)
    if action in ("npm", "check-npm"):
        npm(train, Path(directory), action == "npm")
    elif action == "crates":
        crates(version)
    else:
        verify = {"nuget": nuget, "pypi": pypi}[action]
        wait_for(lambda: verify(Path(directory), version), attempts=80)
