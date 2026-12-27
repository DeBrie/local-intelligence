#!/usr/bin/env bash
# Run after an opt-in source build of the iOS React Native bridge.
set -euo pipefail
cd "$(dirname "$0")/../../.."
: "${SIMULATOR_UDID:?Set SIMULATOR_UDID to a booted iOS simulator}"
: "${LI_CHAT_MODEL:?Set LI_CHAT_MODEL to an absolute path to a GGUF file}"
core=libs/core/dist
bindings="$core/mobile/host"
ort="$core/ort/1.20.0/onnxruntime.xcframework/ios-arm64_x86_64-simulator"
target="${CARGO_TARGET_DIR:-$PWD/rust/target}"
sources=(rust/mobile/tests/gguf.swift)
args=("$LI_CHAT_MODEL" "${LI_CHAT_TEMPLATE:-}")
case "${1:-}" in
  "") ;;
  --integrated)
    sources+=(-D INTEGRATED rust/mobile/tests/integrated.swift)
    args+=("${LI_FIXTURE_ROOT:-$PWD/dist}" "${LI_RERANKER:-}")
    ;;
  *) echo "Usage: $0 [--integrated]" >&2; exit 2 ;;
esac
case "$(uname -m)" in
  arm64) arch=arm64; triple=aarch64-apple-ios-sim ;;
  x86_64) arch=x86_64; triple=x86_64-apple-ios ;;
  *) echo "Unsupported iOS simulator host" >&2; exit 2 ;;
esac
xcrun --sdk iphonesimulator swiftc -target "$arch-apple-ios15.0-simulator" -sdk "$(xcrun --sdk iphonesimulator --show-sdk-path)" \
  -module-cache-path "$target/swiftcache" -Xcc "-fmodule-map-file=$bindings/local_intelligence_mobileFFI.modulemap" \
  -F "$ort" -framework onnxruntime -framework Accelerate -framework CoreML -lc++ \
  "$bindings/local_intelligence_mobile.swift" "${sources[@]}" \
  -L "$target/$triple/release" -llocal_intelligence_mobile -o "$target/gguf-ios"
xcrun simctl spawn "$SIMULATOR_UDID" "$target/gguf-ios" "${args[@]}"
