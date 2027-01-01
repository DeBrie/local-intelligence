#!/usr/bin/env bash
# Optional browser tests only. Never invoked by package installation or inference.
set -euo pipefail
cd "$(dirname "$0")"
manifest="$PWD/fixtures.sha256"
mkdir -p node_modules/.tests
cd node_modules/.tests
if [[ "${1:-}" == --download ]]; then
  npm pack --silent --ignore-scripts @huggingface/transformers@3.8.1
  mkdir -p SmolVLM/onnx
  base=https://huggingface.co/HuggingFaceTB/SmolVLM-256M-Instruct/resolve/d039ab0d4b9311b617e8ffec1d06c8464364aeb3
  while read -r digest file; do
    if [[ "$file" == SmolVLM/* ]]; then
      curl --fail --location --retry 2 --max-time 180 --output "$file" "$base/${file#SmolVLM/}"
    elif [[ "$file" == headtts/* ]]; then
      mkdir -p "$(dirname "$file")"
      curl --fail --location --retry 2 --max-time 180 --output "$file" "https://raw.githubusercontent.com/met4citizen/HeadTTS/30e7a4ff5b4d9773fa018c0e9b2e6916c3162741/${file#headtts/}"
    fi
  done < "$manifest"
elif [[ $# != 0 ]]; then
  echo 'Usage: prepare-extras.sh [--download]' >&2
  exit 2
fi
shasum -a 256 -c "$manifest"
mkdir -p transformers
tar -xzf huggingface-transformers-3.8.1.tgz -C transformers --strip-components=1
