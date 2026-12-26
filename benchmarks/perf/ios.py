"""Build and run matched iOS simulator app variants for the performance runner."""
import argparse
import json
import os
import shutil
import subprocess
import tempfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "dist/benchmarks/perf/ios"
RESULT = ROOT / "benchmarks/results/perf/ios-size.json"
IDS = {
    "native": "org.localintelligence.perfa",
    "rust": "org.localintelligence.perfb",
    "previous": "org.localintelligence.perfc",
}


def simulator(command, variant, *flags, check=True):
    device = os.environ.get("SIMULATOR_UDID", "booted")
    target = OUT / variant / "Playground.app" if command == "install" else IDS[variant]
    return subprocess.run(
        ["xcrun", "simctl", command, *flags, device, target],
        check=check, stdout=subprocess.PIPE, text=True, timeout=120,
    ).stdout.strip()


def install(variant):
    simulator("install", variant)


def launch(variant):
    return int(simulator("launch", variant, "--terminate-running-process").rsplit(":", 1)[1])


def stop(variant):
    simulator("terminate", variant, check=False)


def memory_kib(pid):
    # The arm64 simulator app runs as a macOS process, with RSS in KiB.
    return int(subprocess.check_output(["ps", "-o", "rss=", "-p", str(pid)], text=True))


def build(source, derived):
    ios = source / "apps/playground/ios"
    subprocess.run(
        ["xcodebuild", "-workspace", "Playground.xcworkspace", "-scheme", "Playground",
         "-configuration", "Release", "-sdk", "iphonesimulator",
         "-destination", "generic/platform=iOS Simulator", "-derivedDataPath", derived,
         "-jobs", "4", "ARCHS=arm64", "ONLY_ACTIVE_ARCH=YES", "ENABLE_DEBUG_DYLIB=NO", "build"],
        check=True, cwd=ios, env={**os.environ, "SKIP_BUNDLING": "1"},
    )
    return derived / "Build/Products/Release-iphonesimulator/Playground.app"


def prepare_native(work, revision):
    source = work / "native"
    source.mkdir()
    with tempfile.TemporaryFile() as archive:
        subprocess.run(["git", "archive", revision], cwd=ROOT, stdout=archive, check=True)
        archive.seek(0)
        subprocess.run(["tar", "-xf", "-"], cwd=source, stdin=archive, check=True)
    # op-sqlite reads its build options from the root package.json next to
    # node_modules, so a symlink back to the migrated workspace is insufficient.
    sqlite = ROOT / "node_modules/@op-engineering/op-sqlite/package.json"
    if sqlite.exists() and json.loads(sqlite.read_text())["version"] == "11.4.9":
        subprocess.run(["cp", "-cR", ROOT / "node_modules", source / "node_modules"], check=True)
    else:
        subprocess.run(["npm", "ci", "--ignore-scripts", "--no-audit", "--no-fund"],
                       cwd=source, check=True)
    subprocess.run(["pod", "install", "--no-repo-update"],
                   cwd=source / "apps/playground/ios", check=True)
    return source


def package(native, rust, previous=None):
    OUT.mkdir(parents=True, exist_ok=True)
    # Copy the old Rust build first if the caller points at the previous output.
    sources = {"previous": previous} if previous else {}
    sources.update(native=native, rust=rust)
    for variant, source in sources.items():
        if source.resolve() == (OUT / variant / "Playground.app").resolve():
            raise ValueError(f"Input and output apps must differ for {variant}")
        arches = subprocess.check_output(["xcrun", "lipo", "-archs", source / "Playground"], text=True)
        if arches.strip() != "arm64":
            raise RuntimeError(f"Expected arm64-only simulator app, got {arches.strip()} in {source}")
    # All versions receive the same JS, including model setup and timing code.
    bundle = OUT / "main.jsbundle"
    subprocess.run(
        [ROOT / "node_modules/.bin/react-native", "bundle", "--platform", "ios",
         "--entry-file", "../../benchmarks/performance.js", "--dev", "false",
         "--minify", "false", "--max-workers", "2", "--config", "metro.config.js",
         "--bundle-output", bundle],
        cwd=ROOT / "apps/playground", check=True, env={**os.environ, "NX_DAEMON": "false"},
    )
    sizes = {}
    for variant, source in sources.items():
        app = OUT / variant / "Playground.app"
        if app.exists():
            shutil.rmtree(app)
        shutil.copytree(source, app, symlinks=True)
        shutil.copyfile(bundle, app / "main.jsbundle")
        subprocess.run(["/usr/libexec/PlistBuddy", "-c",
                        f"Set :CFBundleIdentifier {IDS[variant]}", app / "Info.plist"], check=True)
        subprocess.run(["xcrun", "strip", "-S", "-x", app / "Playground"], check=True)
        subprocess.run(["codesign", "--force", "--sign", "-", app], check=True)
        archive = OUT / f"{variant}.zip"
        with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED, compresslevel=6) as z:
            for file in sorted(app.rglob("*")):
                if file.is_file():
                    z.write(file, file.relative_to(app.parent))
            unpacked = sum(item.file_size for item in z.infolist())
        sizes[variant] = {
            "uncompressed": unpacked,
            "compressed": archive.stat().st_size,
            "executable": (app / "Playground").stat().st_size,
            "description": "arm64 iOS simulator Release .app, stripped executable, "
                           "shared JS bundle, ad hoc signed, ZIP level 6, no model files",
        }
    RESULT.parent.mkdir(parents=True, exist_ok=True)
    RESULT.write_text(json.dumps(sizes, indent=2) + "\n")
    print(RESULT.read_text())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--build", action="store_true", help="Build both apps after pod install in Playground")
    source.add_argument("--apps", nargs=2, type=Path, metavar=("NATIVE", "RUST"),
                        help="Package existing matched Release simulator .app directories")
    parser.add_argument("--baseline", default="f867be3")
    control = parser.add_mutually_exclusive_group()
    control.add_argument("--previous-app", type=Path, help="Additional Rust Release simulator .app")
    control.add_argument("--with-previous", action="store_true", help="Package a second Rust app for the two-thread control")
    args = parser.parse_args()

    def package_apps(native, rust):
        package(native, rust, rust if args.with_previous else args.previous_app)

    if args.apps:
        package_apps(*args.apps)
    else:
        with tempfile.TemporaryDirectory(prefix="li-perf-ios-", dir="/private/tmp") as directory:
            work = Path(directory)
            native = prepare_native(work, args.baseline)
            package_apps(build(native, work / "native-dd"), build(ROOT, work / "rust-dd"))


if __name__ == "__main__":
    main()
