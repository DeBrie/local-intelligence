#!/usr/bin/env bash
# Microsoft's NuGet distribution includes the static iOS C API. The upstream
# CocoaPods archive for this version is unavailable.
set -euo pipefail

version=${1:?Pass the ONNX Runtime version from the core podspec}
sha256=36dbafacb1bc532e92d02371bd70582a61105872561fc9982314854d1c7ebf72
cd "$(dirname "$0")/.."
mkdir -p dist/ort
[[ -f "dist/ort/$version/onnxruntime.xcframework/Info.plist" ]] && exit 0
stage=$(mktemp -d "$PWD/dist/ort/stage.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT

curl -fsSL --retry 2 "https://api.nuget.org/v3-flatcontainer/microsoft.ml.onnxruntime/$version/microsoft.ml.onnxruntime.$version.nupkg" -o "$stage/runtime.zip"
cd "$stage"
echo "$sha256  runtime.zip" | shasum -a 256 -c -
unzip -p runtime.zip runtimes/ios/native/onnxruntime.xcframework.zip > ios.zip
unzip -q ios.zip -d extracted
unzip -p runtime.zip LICENSE > extracted/LICENSE
mv extracted "../$version"
