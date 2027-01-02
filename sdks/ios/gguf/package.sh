#!/usr/bin/env bash
# Produce a self-contained SwiftPM package, separate from the portable Swift release.
set -euo pipefail
cd "$(dirname "$0")/../../.."
repo="$PWD"
model="$repo/dist/benchmarks/smollm2-135m-instruct-q4_k_m.gguf"
python3 sdks/gguf/fixture.py
version=$(python3 -c 'import tomllib; print(tomllib.load(open("rust/sdk/Cargo.toml", "rb"))["package"]["version"])')
archive="LocalIntelligence-GGUF-$version-swift.zip"
output="$repo/dist/gguf"
mkdir -p "$output"
stage=$(mktemp -d "$output/.swift.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT

LI_MOBILE_GGUF=metal LI_MOBILE_VLM=0 rust/mobile/build.sh ios sdk "$stage/native"
libs/core/ios/prepare-onnxruntime.sh 1.20.0
ort=libs/core/dist/ort/1.20.0
pkg="$stage/LocalIntelligence"
mkdir -p "$pkg"/{Sources,dist/Bindings,Tests/EnergyFixture}
cp LICENSE rust/sdk/{PHONEME-NOTICES,PDF-FONT-NOTICES}.txt sdks/gguf/NOTICES.txt "$pkg/"
cp sdks/ios/Sources/*.swift "$pkg/Sources/"
cp sdks/ios/Tests/ClientTests.swift "$pkg/Tests/"
cp sdks/ios/Tests/EnergyFixture/README.md "$pkg/Tests/EnergyFixture/"
cp "$stage/native/host/local_intelligence_sdk.swift" "$pkg/dist/Bindings/"
cp "$ort/LICENSE" "$pkg/dist/"
cp -R "$stage/native/ios/local_intelligence_sdkFFI.xcframework" "$ort/onnxruntime.xcframework" "$pkg/dist/"
sed 's/"build.sh"/"LICENSE", "NOTICES.txt", "PHONEME-NOTICES.txt", "PDF-FONT-NOTICES.txt"/' \
    sdks/ios/Package.swift > "$pkg/Package.swift"
(
    cd "$stage"
    zip -qrX "$archive" LocalIntelligence
    unzip -q "$archive" -d consumer
    shasum -a 256 "$archive" > "$archive.sha256"
)
consumer="$stage/consumer/LocalIntelligence"
python3 sdks/ios/gguf/verify.py "$consumer"
# Only the unpacked test copy receives weights and the model-dependent XCTest.
cp sdks/ios/gguf/GGUFTests.swift "$consumer/Tests/"
cp "$model" "$consumer/Tests/EnergyFixture/model.gguf"
cd "$consumer"
id=${SIMULATOR_UDID:-$(xcrun simctl list devices available -j | python3 -c '
import json, sys
print(next(d["udid"] for os, devices in json.load(sys.stdin)["devices"].items()
           if "iOS" in os for d in devices if d["name"].startswith("iPhone")))')}
args=(-scheme LocalIntelligence -configuration Release -derivedDataPath "$stage/DerivedData")
xcodebuild "${args[@]}" -destination 'generic/platform=iOS' CODE_SIGNING_ALLOWED=NO build-for-testing
xcodebuild "${args[@]}" -destination "platform=iOS Simulator,id=$id" \
    -parallel-testing-enabled NO test 2>&1 | tee "$stage/test.log"
grep -q LI_GGUF_SWIFT_PACKAGE_TESTED "$stage/test.log"
cd "$repo"
mv "$stage/$archive" "$stage/$archive.sha256" "$output/"
