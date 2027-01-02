#!/usr/bin/env bash
# Cross-compile either UniFFI library with matching host-generated bindings.
set -euo pipefail
cd "$(dirname "$0")"
case "${1:-}" in
  ios|android|host|all) platform=$1 ;;
  *) echo "Usage: $0 ios|android|host|all [sdk [absolute-output-directory]]" >&2; exit 2 ;;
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
    build=(-p "$pkg" --features mobile,full,ffi)
    ;;
  *) echo "Unknown mobile library: $2" >&2; exit 2 ;;
esac
# Keep staged variants out of the default SDK's generated files.
if (( $# > 2 )); then
  if [[ $# != 3 || $2 != sdk || $3 != /* || $3 == / ]]; then
    echo "Expected sdk and an absolute staging directory" >&2
    exit 2
  fi
  out=$3
  # Cargo writes the same final archive name for every feature set. Keep a
  # simultaneous portable build from replacing it before lipo or llvm-strip.
  export CARGO_TARGET_DIR="$CARGO_TARGET_DIR/gguf-package/$platform"
fi
# Host-generated bindings have the same surface with and without GGUF.
# Keep the llama.cpp compiler out of host binding and default release builds.
gguf=${LI_MOBILE_GGUF:-0}
case "$gguf" in
  0|1|metal|vulkan) ;;
  *) echo "LI_MOBILE_GGUF must be 0, 1, metal or vulkan" >&2; exit 2 ;;
esac
vlm=${LI_MOBILE_VLM:-0}
case "$vlm" in
  0) ;;
  1) if [[ "$gguf" == 0 ]]; then gguf=1; fi ;;
  *) echo "LI_MOBILE_VLM must be 0 or 1" >&2; exit 2 ;;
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
  if [[ "$gguf" == vulkan ]]; then
    source ./vulkan.sh
    prepare_android_vulkan "$ndk" "$host"
  fi
  build_android() {
    local target=$1 abi=$2 clang=${3:-$1}
    local key upper
    local -a android_build=("${build[@]}")
    # GGUF models are restricted to 64-bit address spaces. The 32-bit
    # artifacts retain all portable operations and report gguf=false.
    if [[ "$gguf" != 0 && ( "$abi" == arm64-v8a || "$abi" == x86_64 ) ]]; then
      if [[ "$vlm" == 1 ]]; then android_build+=(--features vlm); fi
      if [[ "$gguf" == vulkan ]]; then
        android_build+=(--features vulkan)
      else
        android_build+=(--features chat)
      fi
    fi
    key=${target//-/_}
    upper=$(echo "$key" | tr '[:lower:]' '[:upper:]')
    env ANDROID_NDK="$ndk" ANDROID_API_LEVEL=24 "CXX_$key=$bin/${clang}24-clang++" \
      "CARGO_TARGET_${upper}_LINKER=$bin/${clang}24-clang" \
      "CC_$key=$bin/${clang}24-clang" "AR_$key=$bin/llvm-ar" \
      "CARGO_TARGET_${upper}_RUSTFLAGS=-C link-arg=-Wl,-z,max-page-size=16384" \
      cargo rustc --locked "${android_build[@]}" --release --lib --crate-type cdylib --target "$target"
    mkdir -p "$out/android/$abi"
    "$bin/llvm-strip" --strip-unneeded "$CARGO_TARGET_DIR/$target/release/lib$name.so" \
      -o "$out/android/$abi/lib$name.so"
    if [[ "$gguf" == vulkan ]]; then
      # Guard against new direct loader imports when updating llama.cpp.
      if "$bin/llvm-readelf" -d "$out/android/$abi/lib$name.so" | grep 'NEEDED.*libvulkan.so'; then
        echo "Vulkan must be loaded on demand for Android CPU fallback" >&2
        return 1
      fi
    fi
  }
  build_android aarch64-linux-android arm64-v8a
  build_android x86_64-linux-android x86_64
  build_android armv7-linux-androideabi armeabi-v7a armv7a-linux-androideabi
  build_android i686-linux-android x86
fi

if [[ "$platform" == ios || "$platform" == all ]]; then
  export IPHONEOS_DEPLOYMENT_TARGET=15.0
  if [[ "$gguf" != 0 ]]; then
    build+=(--features chat)
    if [[ "$vlm" == 1 ]]; then build+=(--features vlm); fi
  fi
  build_ios() (
    local target=$1 sdk=$2 arch=$3
    if [[ "$gguf" != 0 ]]; then
      # cmake-rs sets the system but cannot infer simulator vs device from
      # arm64 alone. Match the sysroot used by bindgen to the native archive.
      local sysroot
      sysroot=$(xcrun --sdk "$sdk" --show-sdk-path)
      export CMAKE_OSX_SYSROOT="$sysroot" CMAKE_OSX_ARCHITECTURES="$arch"
      export CMAKE_OSX_DEPLOYMENT_TARGET="$IPHONEOS_DEPLOYMENT_TARGET" GGML_METAL=OFF
      # Embed the shaders in the device archive. Simulator slices, like
      # Android, retain the CPU build even in a combined Metal package.
      if [[ "$gguf" == metal && "$sdk" == iphoneos ]]; then
        build+=(--features metal)
        export GGML_METAL=ON GGML_METAL_EMBED_LIBRARY=ON GGML_METAL_TARGET_OS=ios
      fi
      export "BINDGEN_EXTRA_CLANG_ARGS_${target//-/_}=-isysroot \"$sysroot\""
    fi
    cargo rustc --locked "${build[@]}" --release --lib --crate-type staticlib --target "$target"
  )
  build_ios aarch64-apple-ios-sim iphonesimulator arm64
  build_ios aarch64-apple-ios iphoneos arm64
  build_ios x86_64-apple-ios iphonesimulator x86_64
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
  echo "$gguf" > "$out/ios/gguf-mode"
  echo "$vlm" > "$out/ios/vlm-mode"
fi
