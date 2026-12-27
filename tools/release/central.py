"""Sign only the expected Gradle files and publish the verified Central bundle."""
import base64
import hashlib
import json
import os
import subprocess
import tempfile
import urllib.parse
import urllib.request
import zipfile
from pathlib import Path

from registry import get, same, wait_for
from versions import check

FINGERPRINT = "E85B16E884CC19878778386D7169892483FFFD69"
PORTAL = "https://central.sonatype.com/api/v1/publisher"


def validate(root, version):
    files = []
    for suffix in (".pom", ".aar", ".module", "-sources.jar", "-javadoc.jar"):
        path = root / f"local-intelligence-{version}{suffix}"
        data = path.read_bytes()
        files.append(path)
        for alg in ("md5", "sha1", "sha256", "sha512"):
            checksum = Path(f"{path}.{alg}")
            same(checksum.read_text().strip(), hashlib.new(alg, data).hexdigest(), checksum)
            files.append(checksum)
    return files


def sign(files, home):
    key = os.environ.pop("MAVEN_SIGNING_KEY").encode()
    password = os.environ.pop("MAVEN_SIGNING_PASSWORD").encode()
    cmd = ["gpg", "--homedir", home, "--batch"]
    try:
        subprocess.run(cmd + ["--import"], input=key, check=True)
        for file in list(files):
            if file.suffix in (".jar", ".aar", ".pom", ".module"):
                subprocess.run(cmd + ["--pinentry-mode", "loopback", "--passphrase-fd", "0",
                                      "--local-user", FINGERPRINT, "--armor", "--detach-sign", file],
                               input=password, check=True)
                signature = Path(f"{file}.asc")
                subprocess.run(cmd + ["--verify", signature, file], check=True)
                files.append(signature)
    finally:
        subprocess.run(["gpgconf", "--homedir", home, "--kill", "gpg-agent"], check=True)


def post(auth, endpoint, data=b"", content_type="application/octet-stream"):
    req = urllib.request.Request(PORTAL + endpoint, data=data,
                                 headers={"Authorization": "Bearer " + auth, "Content-Type": content_type})
    with urllib.request.urlopen(req, timeout=300) as response:
        return response.read().decode().strip()


def publish():
    version = check("sdk")
    relative = Path("dev/localintelligence/local-intelligence") / version
    root = Path("staging") / relative
    files = validate(root, version)
    token = os.environ.pop("CENTRAL_TOKEN")
    if not all(token.strip().partition(":")[::2]):
        raise ValueError("Missing CENTRAL_TOKEN")
    # Verify an existing release rather than uploading a duplicate on a retry.
    def visible():
        for path in files:
            if path.suffix not in (".jar", ".aar", ".pom", ".module"):
                continue
            data = get(f"https://repo.maven.apache.org/maven2/{relative}/{path.name}")
            if data is None:
                return False
            same(data, path.read_bytes(), path.name)
        return True

    if visible():
        return
    with tempfile.TemporaryDirectory() as home:
        sign(files, home)
        bundle = Path(home) / "bundle.zip"
        with zipfile.ZipFile(bundle, "w", zipfile.ZIP_DEFLATED) as archive:
            for path in files:
                archive.write(path, relative / path.name)
        boundary = os.urandom(24).hex()
        data = (f'--{boundary}\r\nContent-Disposition: form-data; name="bundle"; filename="bundle.zip"\r\n'
                'Content-Type: application/zip\r\n\r\n').encode() + bundle.read_bytes() + f"\r\n--{boundary}--\r\n".encode()
        auth = base64.b64encode(token.strip().encode()).decode()
        if os.environ.get("GITHUB_ACTIONS") == "true":
            print(f"::add-mask::{auth}", flush=True)
        deployment = post(auth, f"/upload?publishingType=AUTOMATIC&name=local-intelligence-{version}", data,
                          f"multipart/form-data; boundary={boundary}")
        print(f"Central deployment {deployment}", flush=True)

        def published():
            state = json.loads(post(auth, "/status?" + urllib.parse.urlencode({"id": deployment})))
            print(state["deploymentState"], flush=True)
            if state["deploymentState"] == "FAILED":
                raise RuntimeError(state.get("errors", "Central validation failed"))
            return state["deploymentState"] == "PUBLISHED"

        wait_for(published, attempts=160)
        wait_for(visible, attempts=80)


if __name__ == "__main__":
    publish()
