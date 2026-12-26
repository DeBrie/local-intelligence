#!/usr/bin/env bash
# Build isolated, arm64-only release APKs without changing either source tree.
set -euo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
auto=false
if [[ ${1:-} == --with-auto ]]; then
  auto=true
  shift
fi
baseline=${1:-f867be3}
out="$root/dist/benchmarks/perf/android"
mkdir -p "$out"
stage=$(mktemp -d "/tmp/li-android-bench.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT

# Snapshot npm modules without reusing native binaries, absolute-path CMake files
# or Gradle state from another workspace.
copy_modules() {
  rsync -a --exclude='android/build/' --exclude='.cxx/' --exclude='.gradle/' \
    --exclude='.kotlin/' --exclude='@react-native/gradle-plugin/*/build/' \
    "$root/node_modules/" "$1/node_modules/"
}

export NX_DAEMON=false NX_ISOLATE_PLUGINS=false
mkdir "$stage/native" "$stage/rust"
cp benchmarks/performance.js "$stage/performance.js"
git archive "$baseline" | tar -xf - -C "$stage/native"
if [[ -f node_modules/@op-engineering/op-sqlite/package.json ]] &&
   [[ $(node -p "require('./node_modules/@op-engineering/op-sqlite/package.json').version") == 11.4.9 ]]; then
  copy_modules "$stage/native"
else
  (cd "$stage/native" && npm ci --ignore-scripts --no-audit --no-fund)
fi

# Use the same library for both settings. The runner configures each session.
variants=(native rust)
if $auto; then
  variants+=(auto)
  rust/mobile/build.sh android
fi
# Use the generated mobile artifacts, the same way a package consumer would.
test -f libs/core/dist/mobile/android/arm64-v8a/liblocal_intelligence_mobile.so
rsync -a --exclude='.git/' --exclude='node_modules/' --exclude='dist/' \
  --exclude='build/' --exclude='lib/' --exclude='.cxx/' --exclude='.gradle/' \
  --exclude='.kotlin/' --exclude='ios/' --exclude='tmp/' --exclude='rust/' \
  --exclude='.cargo-local/' --exclude='.nx/' --exclude='*.log' --exclude='.env*' \
  "$root/" "$stage/rust/"
mkdir -p "$stage/rust/libs/core/dist/mobile"
cp -R libs/core/dist/mobile/{android,host} "$stage/rust/libs/core/dist/mobile/"
copy_modules "$stage/rust"

for variant in "${variants[@]}"; do
  if [[ $variant == auto ]]; then
    # Separate IDs keep the model caches independent.
    work="$stage/rust"
  else
    work="$stage/$variant"
  fi
  cp "$stage/performance.js" "$work/benchmarks/native.js"
  app="$work/apps/playground/android/app"
  case "$variant" in
    native) suffix=perfa ;;
    rust) suffix=perfb; cp "$app/build.gradle" "$stage/original.gradle" ;;
    auto) suffix=perfc; cp "$stage/original.gradle" "$app/build.gradle" ;;
  esac
  # The benchmark needs a local model server. Use the existing debug manifest
  # and key on isolated test copies only. No debuggable code or Metro server.
  cat >> "$app/build.gradle" <<GRADLE
android {
    sourceSets.release.manifest.srcFile("src/debug/AndroidManifest.xml")
    buildTypes.release {
        applicationIdSuffix ".$suffix"
        signingConfig signingConfigs.debug
    }
}
GRADLE
  (cd "$app/.." && ./gradlew :app:assembleRelease -PnativeBenchmark \
    -PreactNativeArchitectures=arm64-v8a --max-workers=3 "${@:2}")
  cp "$app/build/outputs/apk/release/app-release.apk" "$stage/$variant.apk"
done
cmp "$stage/performance.js" benchmarks/performance.js
mv "$stage/native.apk" "$stage/rust.apk" "$out/"
python3 benchmarks/perf/android.py
if $auto; then
  mv "$stage/auto.apk" "$out/"
  python3 benchmarks/perf/android.py --with-auto
fi
