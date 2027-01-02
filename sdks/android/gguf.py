"""Build and validate the opt-in Android Maven package. This never uploads files."""

import hashlib
import io
import json
import os
import re
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
BUILD = HERE / "build/gguf-release"
OUTPUT = HERE / "build/gguf"
ARTIFACT = "local-intelligence-gguf"
ABIS = {"arm64-v8a": (2, 183), "x86_64": (2, 62), "armeabi-v7a": (1, 40), "x86": (1, 3)}
NOTICES = {
    "GGUF-NOTICES.txt": HERE.parent / "gguf/NOTICES.txt",
    "PHONEME-NOTICES.txt": ROOT / "rust/sdk/PHONEME-NOTICES.txt",
    "PDF-FONT-NOTICES.txt": ROOT / "rust/sdk/PDF-FONT-NOTICES.txt",
}


def check(condition, message):
    if not condition:
        raise ValueError(message)


def verify_native(abi, data, readelf):
    # ELF class, byte order, object type and machine. A 32-bit slice keeps
    # portable chat, while both 64-bit slices must contain the Vulkan loader.
    bits, machine = ABIS[abi]
    check(
        data[:6] == b"\x7fELF" + bytes([bits, 1]) and data[16:20] == bytes([3, 0, machine, 0]),
        f"Wrong ELF for {abi}",
    )
    check(
        (b"GGUF has no readable chat template" in data) == (bits == 2)
        and (b"libvulkan.so" in data) == (bits == 2),
        f"Wrong GGUF or Vulkan build for {abi}",
    )
    headers = subprocess.check_output([readelf, "-lWd", "-"], input=data).decode()
    loads = [line.split() for line in headers.splitlines() if line.strip().startswith("LOAD ")]
    check(
        loads and all(int(row[-1], 16) >= 16384 for row in loads),
        f"Expected 16 KiB alignment for {abi}",
    )
    needed = set(re.findall(r"\(NEEDED\).*?\[([^]]+)\]", headers))
    allowed = {"libc.so", "libm.so", "libdl.so", "liblog.so", "libandroid.so"}
    check("libc.so" in needed and needed <= allowed, f"Unexpected dependencies for {abi}: {needed}")


def verify_aar(path, readelf):
    native = {f"jni/{abi}/liblocal_intelligence_sdk.so": abi for abi in ABIS}
    expected = {
        *native,
        *(f"assets/{name}" for name in NOTICES),
        "AndroidManifest.xml",
        "classes.jar",
        "proguard.txt",
        "R.txt",
        "META-INF/com/android/build/gradle/aar-metadata.properties",
    }
    with zipfile.ZipFile(path) as aar:
        files = [entry.filename for entry in aar.infolist() if not entry.is_dir()]
        check(sorted(files) == sorted(expected), "Unexpected or missing AAR file")
        with zipfile.ZipFile(io.BytesIO(aar.read("classes.jar"))) as classes:
            check(
                "com/localintelligence/LocalIntelligence.class" in classes.namelist(),
                "Missing Android SDK classes",
            )
            check(
                all(
                    name.endswith((".class", ".kotlin_module", "MANIFEST.MF", "/"))
                    for name in classes.namelist()
                ),
                "Unexpected Java resource",
            )
        for name, source in NOTICES.items():
            check(aar.read("assets/" + name) == source.read_bytes(), f"Incorrect {name}")
        for name, abi in native.items():
            verify_native(abi, aar.read(name), readelf)


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def package(version, readelf):
    relative = Path("dev/localintelligence") / ARTIFACT / version
    stage = BUILD / "staging" / relative
    stem = f"{ARTIFACT}-{version}"
    files = [stage / (stem + ext) for ext in (".aar", ".pom", ".module")]
    for path in files:
        check(
            digest(path) == Path(f"{path}.sha256").read_text().strip(),
            f"Checksum mismatch: {path.name}",
        )
    metadata = json.loads(files[2].read_bytes())
    component = metadata["component"]
    check(
        (component["group"], component["module"], component["version"])
        == ("dev.localintelligence", ARTIFACT, version),
        "Wrong Maven coordinate",
    )
    variants = metadata["variants"]
    usages = [variant["attributes"]["org.gradle.usage"] for variant in variants]
    check(sorted(usages) == ["java-api", "java-runtime"], "Expected API and runtime variants")
    checksum = digest(files[0])
    for variant in variants:
        check(
            [f["url"] for f in variant["files"]] == [files[0].name]
            and variant["files"][0]["sha256"] == checksum,
            "Incorrect AAR metadata",
        )
    modules = {dep["module"] for dep in variants[usages.index("java-runtime")]["dependencies"]}
    check(
        {"jna", "onnxruntime-android", "kotlin-stdlib"} <= modules,
        "Incomplete runtime dependencies",
    )
    verify_aar(files[0], readelf)

    OUTPUT.mkdir(parents=True, exist_ok=True)
    archive = OUTPUT / f"{stem}.zip"
    with zipfile.ZipFile(archive, "w") as bundle:
        for path in files:
            bundle.writestr(zipfile.ZipInfo(str(relative / path.name)), path.read_bytes())
    Path(f"{archive}.sha256").write_text(f"{digest(archive)}  {archive.name}\n")
    # Ensure the smoke test can only resolve files from the actual archive.
    consumer = BUILD / "consumer"
    if consumer.exists():
        shutil.rmtree(consumer)
    with zipfile.ZipFile(archive) as bundle:
        bundle.extractall(consumer)
    print(archive)


if __name__ == "__main__":
    version = subprocess.check_output(
        [sys.executable, "tools/release/versions.py", "sdk"], cwd=ROOT, text=True
    ).strip()
    host = "darwin-x86_64" if sys.platform == "darwin" else "linux-x86_64"
    readelf = (
        Path(os.environ["ANDROID_NDK_HOME"])
        / "toolchains/llvm/prebuilt"
        / host
        / "bin/llvm-readelf"
    )
    check(readelf.is_file(), f"Missing Android NDK tool: {readelf}")
    subprocess.run(
        [
            "apps/playground/android/gradlew",
            "--no-daemon",
            "--max-workers=2",
            "-p",
            "sdks/android",
            "-PggufPackage=true",
            "publishSdkPublicationToStagingRepository",
        ],
        cwd=ROOT,
        check=True,
    )
    package(version, readelf)
