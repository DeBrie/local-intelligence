#!/usr/bin/env bash
# Cross-compile either UniFFI library with matching host-generated bindings.
set -euo pipefail
cd "$(dirname "$0")"
case "${1:-}" in
  ios|android|host|all) platform=$1 ;;
  *) echo "Usage: $0 ios|android|host|all [sdk]" >&2; exit 2 ;;
esac
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/../target}"
out="$PWD/../../libs/core/dist/mobile"
pkg=local-intelligence-mobile
framework=LocalIntelligence
build=(-p "$pkg" --features portable)
case "${2:-}" in
  "") ;;
  sdk)
    out="$PWD/../../sdks/dist"
    pkg=local-intelligence-sdk
    framework=local_intelligence_sdkFFI
    build=(-p "$pkg" --features mobile,full)
    ;;
  *) echo "Unknown mobile library: $2" >&2; exit 2 ;;
esac
name=${pkg//-/_}
case "$(uname -s)" in
  Darwin) host=darwin-x86_64; suffix=dylib ;;
  Linux) host=linux-x86_64; suffix=so ;;
  *) echo "Use a macOS or Linux build host" >&2; exit 2 ;;
esac
mkdir -p "$out/host"
bindings="${LI_BINDINGS_TARGET_DIR:-$CARGO_TARGET_DIR}"
cargo build --locked --target-dir "$bindings" "${build[@]}" --lib
cargo build --locked --target-dir "$bindings" -p local-intelligence-tokenizer --features cli --bin tokenizer-bindgen
"$bindings/debug/tokenizer-bindgen" generate \
  --library "$bindings/debug/lib$name.$suffix" --no-format \
  --language swift --language kotlin --out-dir "$out/host"

if [[ "$platform" == android || "$platform" == all ]]; then
  ndk="${ANDROID_NDK_HOME:-${ANDROID_HOME:-$HOME/Library/Android/sdk}/ndk/27.1.12297006}"
  bin="$ndk/toolchains/llvm/prebuilt/$host/bin"
  build_android() {
    local target=$1 abi=$2 clang=${3:-$1}
    local key upper
    key=${target//-/_}
    upper=$(echo "$key" | tr '[:lower:]' '[:upper:]')
    env "CARGO_TARGET_${upper}_LINKER=$bin/${clang}24-clang" \
      "CC_$key=$bin/${clang}24-clang" "AR_$key=$bin/llvm-ar" \
      "CARGO_TARGET_${upper}_RUSTFLAGS=-C link-arg=-Wl,-z,max-page-size=16384" \
      cargo rustc --locked "${build[@]}" --release --lib --crate-type cdylib --target "$target"
    mkdir -p "$out/android/$abi"
    "$bin/llvm-strip" --strip-unneeded "$CARGO_TARGET_DIR/$target/release/lib$name.so" \
      -o "$out/android/$abi/lib$name.so"
  }
  build_android aarch64-linux-android arm64-v8a
  build_android x86_64-linux-android x86_64
  build_android armv7-linux-androideabi armeabi-v7a armv7a-linux-androideabi
  build_android i686-linux-android x86
fi

if [[ "$platform" == ios || "$platform" == all ]]; then
  export IPHONEOS_DEPLOYMENT_TARGET=15.0
  for target in aarch64-apple-ios-sim aarch64-apple-ios x86_64-apple-ios; do
    cargo rustc --locked "${build[@]}" --release --lib --crate-type staticlib --target "$target"
  done
  mkdir -p "$out/ios"
  stage=$(mktemp -d "$out/ios/stage.XXXXXXXX")
  trap 'rm -rf "$stage"' EXIT
  mkdir "$stage/include"
  cp "$out/host/${name}FFI.h" "$stage/include/"
  cp "$out/host/${name}FFI.modulemap" "$stage/include/module.modulemap"
  xcrun lipo -create "$CARGO_TARGET_DIR/aarch64-apple-ios-sim/release/lib$name.a" \
    "$CARGO_TARGET_DIR/x86_64-apple-ios/release/lib$name.a" -output "$stage/lib$name.a"
  xcodebuild -create-xcframework \
    -library "$CARGO_TARGET_DIR/aarch64-apple-ios/release/lib$name.a" -headers "$stage/include" \
    -library "$stage/lib$name.a" -headers "$stage/include" \
    -output "$stage/$framework.xcframework"
  ditto "$stage/$framework.xcframework" "$out/ios/$framework.xcframework"
fi
