#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
../../rust/mobile/build.sh ios sdk
../../libs/core/ios/prepare-onnxruntime.sh 1.20.0
mkdir -p dist/Bindings
cp ../dist/host/local_intelligence_sdk.swift dist/Bindings/
ditto ../dist/ios/local_intelligence_sdkFFI.xcframework dist/local_intelligence_sdkFFI.xcframework
ditto ../../libs/core/dist/ort/1.20.0 dist
