#!/usr/bin/env bash
# Run from a checkout after npm ci. Pass --parity for all portable models.
set -euo pipefail
cd "$(dirname "$0")/../.."
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/rust/target}"
out="$CARGO_TARGET_DIR/debug"
parity=false
if [[ "${1:-}" == --parity ]]; then
  parity=true
  shift
  export LI_FEATURES=full
  cargo build --locked --manifest-path rust/Cargo.toml -p local-intelligence-sdk --features full --example parity
fi
rust/sdk/build.sh python node ffi
npm --prefix sdks/typescript run bundle
node_modules/.bin/tsc --strict --skipLibCheck --types node --target es2022 \
  --module commonjs --outDir sdks/dist sdks/tests/typescript.ts
cmake -S sdks/tests -B "$out/sdk-tests" -DLI_NATIVE_DIR="$out/native"
cmake --build "$out/sdk-tests"
dotnet build sdks/tests/dotnet -p:NativeDir="$out/native" --disable-build-servers
if $parity; then
  python3 sdks/tests/parity.py "$@"
else
  python3 rust/sdk/tests/smoke.py --sdks
fi
