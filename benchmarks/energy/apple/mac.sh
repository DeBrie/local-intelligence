#!/usr/bin/env bash
# Compile the Swift probe separately from the measured workload.
set -euo pipefail
repo=$(cd "$(dirname "$0")/../../.." && pwd)
parity=${PARITY:-"$repo/rust/target/debug/examples/parity"}
[[ -x "$parity" ]] || { echo "Build the parity example first" >&2; exit 2; }
if [[ $# == 0 ]]; then
    model=${MINILM:-"$repo/dist/parity/language/minilm"}
    [[ -f "$model/model_quantized.onnx" && -f "$model/vocab.txt" ]] ||
        { echo "Prepare the MiniLM fixture first" >&2; exit 2; }
elif [[ $# == 2 && ( "$1" == cpu || "$1" == metal ) && -f "$2" ]]; then
    model=$2
    set -- "$1"
else
    echo "Usage: $0 [cpu|metal model.gguf]" >&2
    exit 2
fi
temp=$(mktemp -d)
trap 'rm -rf "$temp"' EXIT
swiftc -O -j 3 "$repo/sdks/ios/Tests/EnergyBenchmark.swift" "$repo/benchmarks/energy/apple/main.swift" \
    -module-cache-path "$temp/Modules" -o "$temp/apple-energy"
"$temp/apple-energy" "$parity" "$model" "${BASELINE_SECONDS:-30}" "${LOAD_SECONDS:-60}" "$@"
