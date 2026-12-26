#!/usr/bin/env bash
# Run after build.sh node python mobile on macOS with a JDK, Kotlin and JNA.
set -euo pipefail
cd "$(dirname "$0")"
: "${JNA_JAR:?Set JNA_JAR to the JNA JVM jar}"
bin="${CARGO_TARGET_DIR:-$PWD/../../target}/debug"
name=local_intelligence_sdk
main=Smoke
flags=()
if [[ -n "${LI_CHAT_MODEL:-}" ]]; then main=Stream; flags=(-D HAS_CHAT); fi
swiftc ${flags[@]+"${flags[@]}"} -module-cache-path "$bin/module-cache" -L "$bin" "-l$name" \
    -Xcc "-fmodule-map-file=$bin/bindings/${name}FFI.modulemap" \
    "$bin/bindings/$name.swift" main.swift -o "$bin/swift-smoke"
kotlinc -cp "$JNA_JAR" "$bin/bindings/uniffi/$name/$name.kt" "$main.kt" -d "$bin/kotlin-smoke.jar"
DYLD_LIBRARY_PATH="$bin" python3 smoke.py --mobile
