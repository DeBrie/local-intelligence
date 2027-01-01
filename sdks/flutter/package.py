"""Build a local Flutter mobile archive. No publishing or registry credentials."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
DIST = ROOT / "sdks/dist"
ORT = ROOT / "libs/core/dist/ort/1.20.0"
PLUGIN = """
flutter:
  plugin:
    platforms:
      android:
        ffiPlugin: true
      ios:
        ffiPlugin: true
"""


def check_exports(command, path, arch):
    symbols = subprocess.check_output(command, text=True)
    for name in ("li_execute", "li_free"):
        if not re.search(rf"(?m) T _?{name}$", symbols):
            raise ValueError(f"Missing {name} in {path} ({arch})")


def require_symbols(path, android=False):
    if android:
        ndk = Path(os.getenv("ANDROID_NDK_HOME", Path(os.getenv("ANDROID_HOME",
                   Path.home() / "Library/Android/sdk")) / "ndk/27.1.12297006"))
        binary = ndk / "toolchains/llvm/prebuilt/darwin-x86_64/bin/llvm-nm"
        check_exports([binary, "-D", "--defined-only", path], path, path.parent.name)
        return

    arches = subprocess.check_output(["xcrun", "lipo", "-archs", path], text=True).split()
    simulator = "simulator" in path.parent.name
    expected = {"arm64", "x86_64"} if simulator else {"arm64"}
    if set(arches) != expected:
        raise ValueError(f"Missing iOS slices in {path}")

    # Pull in the same roots as the Flutter podspec and Swift package. Check
    # actual definitions in the linked object, not every archive member.
    platform = "ios-simulator" if simulator else "ios"
    with tempfile.TemporaryDirectory() as tmp:
        for arch in arches:
            obj = Path(tmp) / f"{arch}.o"
            subprocess.run(["xcrun", "ld", "-r", "-arch", arch,
                            "-platform_version", platform, "15.0", "15.0",
                            "-u", "_li_execute", "-u", "_li_free",
                            "-o", obj, path], check=True)
            # Rust can embed bitcode newer than Xcode's LLVM reader. The
            # Flutter linker needs native Mach-O definitions for both roots.
            check_exports(["xcrun", "nm", "--no-llvm-bc", "-gU", obj], path, arch)


def stage_plugin(folder):
    spec = (HERE / "pubspec.yaml").read_text()
    version = re.search(r"(?m)^version: (\d+\.\d+\.\d+)$", spec)[1]
    spec = spec.replace("dependencies:\n", "dependencies:\n  flutter:\n    sdk: flutter\n")
    (folder / "pubspec.yaml").write_text(spec + PLUGIN)
    shutil.copytree(HERE / "lib", folder / "lib")
    for name in ("android", "ios"):
        shutil.copytree(HERE / "packaging" / name, folder / name)
    podspec = folder / "ios/local_intelligence.podspec"
    podspec.write_text(podspec.read_text().replace("PACKAGE_VERSION", version))
    for abi in ("arm64-v8a", "x86_64", "armeabi-v7a", "x86"):
        lib = DIST / "android" / abi / "liblocal_intelligence_sdk.so"
        require_symbols(lib, android=True)
        directory = folder / "android/src/main/jniLibs" / abi
        directory.mkdir(parents=True)
        shutil.copy2(lib, directory)
    return version


def stage(folder):
    version = stage_plugin(folder)
    framework = DIST / "ios/local_intelligence_sdkFFI.xcframework"
    for slice_name in ("ios-arm64", "ios-arm64_x86_64-simulator"):
        require_symbols(framework / slice_name / "liblocal_intelligence_sdk.a")
    for source in (framework, ORT / "onnxruntime.xcframework"):
        shutil.copytree(source, folder / "ios/local_intelligence" / source.name)
    shutil.copy2(ROOT / "LICENSE", folder)
    shutil.copy2(HERE / "README.md", folder)
    shutil.copy2(ORT / "LICENSE", folder / "ONNX-LICENSE.txt")
    for notice in ("PHONEME-NOTICES.txt", "PDF-FONT-NOTICES.txt"):
        shutil.copy2(ROOT / "rust/sdk" / notice, folder)
    if (DIST / "ios/gguf-mode").read_text().strip() != "0":
        host = re.search(r"(?m)^host: (.+)$", subprocess.check_output(["rustc", "-vV"], text=True))[1]
        metadata = json.loads(subprocess.check_output(
            ["cargo", "metadata", "--offline", "--locked", "--format-version", "1", "--filter-platform", host,
             "--manifest-path", ROOT / "rust/Cargo.toml", "--features", "local-intelligence-sdk/chat"]))
        sys_crate = next(p for p in metadata["packages"] if p["name"] == "llama-cpp-sys-2")
        shutil.copy2(Path(sys_crate["manifest_path"]).parent / "llama.cpp/LICENSE",
                     folder / "LLAMA-CPP-LICENSE.txt")
    return version


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--skip-build", action="store_true", help="Use matching outputs from a prior mobile build")
    parser.add_argument("--out", type=Path, default=DIST / "flutter")
    args = parser.parse_args()
    if not args.skip_build:
        subprocess.run([ROOT / "rust/mobile/build.sh", "all", "sdk"], check=True)
        subprocess.run([ROOT / "libs/core/ios/prepare-onnxruntime.sh", "1.20.0"], check=True)
    args.out.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(dir=args.out) as tmp:
        package = Path(tmp) / "package"
        package.mkdir()
        version = stage(package)
        name = f"local_intelligence-{version}.tar.gz"
        archive = Path(tmp) / name
        with tarfile.open(archive, "w:gz", compresslevel=3) as out:
            out.add(package, arcname="local_intelligence")
        with archive.open("rb") as stream:
            digest = hashlib.file_digest(stream, "sha256").hexdigest()
        archive.replace(args.out / name)
        (args.out / (name + ".sha256")).write_text(f"{digest}  {name}\n")
        print(args.out / name)


if __name__ == "__main__":
    main()
