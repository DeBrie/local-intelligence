#!/usr/bin/env bash
# Build a host SDK. Pick only the engines needed by the client.
set -euo pipefail
cd "$(dirname "$0")"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/../target}"
out="$CARGO_TARGET_DIR/debug"
features="${LI_FEATURES-full}"
case "$(uname -s)" in
  Darwin) suffix=dylib ;;
  Linux) suffix=so ;;
  *) echo "Use a macOS or Linux host" >&2; exit 2 ;;
esac
for target in "$@"; do
  case "$target" in
    node|python|mobile|ffi) ;;
    *) echo "Usage: $0 [node] [python] [mobile] [ffi]" >&2; exit 2 ;;
  esac
  cargo build --locked --features "$target${features:+,$features}"
  lib="$out/liblocal_intelligence_sdk.$suffix"
  case "$target" in
    node) cp "$lib" "$out/local_intelligence_sdk.node" ;;
    python) cp "$lib" "$out/local_intelligence_sdk.so" ;;
    ffi)
      mkdir -p "$out/native"
      cp "$lib" "$out/native/"
      # Link consumers against the exported interface. Some Apple linkers
      # reject the alignment of the symbol table in a Rust debug dylib.
      if [[ "$suffix" == dylib ]]; then
        xcrun tapi stubify -o "$out/native/liblocal_intelligence_sdk.tbd" "$lib"
      fi
      ;;
    mobile)
      cargo build --locked -p local-intelligence-tokenizer --features cli --bin tokenizer-bindgen
      "$out/tokenizer-bindgen" generate --library "$lib" --language swift --language kotlin --no-format --out-dir "$out/bindings"
      ;;
  esac
done
