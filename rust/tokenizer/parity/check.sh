#!/usr/bin/env bash
# Compare production bindings with the pre-migration implementations.
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/../target}"
../mobile/build.sh host
libs="$PWD/../../libs"
gen="$libs/core/dist/mobile/host"
name=local_intelligence_mobile
bin="$CARGO_TARGET_DIR/debug"
out="$CARGO_TARGET_DIR/tokenizer-parity"
mkdir -p "$out"
args=(fixtures/cases.tsv fixtures/vocab.txt)
for vocab in ../../dist/benchmarks/*/latest/vocab.txt; do
  if [[ -f "$vocab" ]]; then args+=("$vocab"); fi
done

swiftflags=(-module-cache-path "$out/cache" -I "$out" -Xcc "-fmodule-map-file=$gen/${name}FFI.modulemap")
swiftc "${swiftflags[@]}" "$gen/$name.swift" parity/WordPieceTokenizer.swift parity/main.swift \
    "$bin/lib$name.a" -o "$out/check-swift"
DYLD_LIBRARY_PATH="$bin" "$out/check-swift" "${args[@]}"

: "${JNA_JAR:?Set JNA_JAR to the JNA 5.17 JVM jar}"
kotlinc -cp "$JNA_JAR" "$gen/uniffi/$name/$name.kt" \
    parity/WordPieceTokenizer.kt parity/Parity.kt -d "$out/check.jar"
kotlin -J-Djna.library.path="$bin" -cp "$out/check.jar:$JNA_JAR" ParityKt "${args[@]}"
