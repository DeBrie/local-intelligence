#!/usr/bin/env bash
# Stage a private test-only model package. No weights are added to the app library.
set -euo pipefail
repo=$(cd "$(dirname "$0")/../../.." && pwd)
if [[ $# != 2 || ( "$1" != "--simulator" && "$1" != "--device" ) || ! "$2" =~ ^[[:xdigit:]-]+$ ]]; then
    echo "Usage: $0 --simulator SIMULATOR_UDID | --device DEVICE_UDID" >&2
    exit 2
fi
target=${1#--}
args=(-configuration Release)
if [[ $target == simulator ]]; then
    destination="platform=iOS Simulator,id=$2"
    baseline=${BASELINE_SECONDS:-1}
    load=${LOAD_SECONDS:-3}
else
    destination="platform=iOS,id=$2"
    baseline=${BASELINE_SECONDS:-30}
    load=${LOAD_SECONDS:-60}
    args+=("DEVELOPMENT_TEAM=${DEVELOPMENT_TEAM:?Set your signing team for physical runs}")
fi
[[ "$baseline" =~ ^[1-9][0-9]{0,2}$ && $baseline -le 120 && "$load" =~ ^[1-9][0-9]{0,2}$ && $load -le 600 ]] ||
    { echo "Expected a 1–120 second baseline and 1–600 seconds of load" >&2; exit 2; }
dist=${IOS_DIST:-"$repo/sdks/ios/dist"}
model=${MINILM:-"$repo/dist/parity/language/minilm"}
[[ -d "$dist/Bindings" && -f "$model/model_quantized.onnx" && -f "$model/vocab.txt" ]] ||
    { echo "Prepare sdks/ios/dist and the MiniLM fixture first" >&2; exit 2; }
temp=$(mktemp -d)
trap 'rm -rf "$temp"' EXIT
pkg="$temp/ios"
mkdir -p "$pkg"
cp -R "$repo"/sdks/ios/{Package.swift,Sources,Tests,build.sh} "$pkg"
cp -R "$dist" "$pkg/dist"
fixture="$pkg/Tests/EnergyFixture"
mkdir -p "$fixture/minilm"
cp "$model"/{model_quantized.onnx,vocab.txt} "$fixture/minilm/"
printf '{"target":"%s","baseline":%s,"load":%s}\n' "$target" "$baseline" "$load" > "$fixture/run.json"
(
    cd "$pkg"
    xcodebuild -scheme LocalIntelligence -destination "$destination" \
        -derivedDataPath "$temp/Derived" -jobs 3 -parallel-testing-enabled NO \
        -only-testing:LocalIntelligenceTests/EnergyTests "${args[@]}" test
) | tee "$temp/test.log" >&2 || failed=$?
python3 - "$temp/test.log" "$target" <<'PY'
import json, sys
reports = [line.split('LI_APPLE_ENERGY ', 1)[1] for line in open(sys.argv[1]) if 'LI_APPLE_ENERGY {' in line]
if not reports:
    sys.exit('No benchmark marker produced. Inspect the XCTest log.')
report = json.loads(reports[-1])
if report['environment'] != 'iOS-' + sys.argv[2]:
    sys.exit('Unexpected benchmark environment')
print(json.dumps(report, separators=(',', ':')))
PY
exit "${failed:-0}"
