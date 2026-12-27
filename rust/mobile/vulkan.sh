# Sourced only for LI_MOBILE_GGUF=vulkan Android builds. The NDK supplies
# the loader and glslc. ggml also needs Vulkan-Hpp and an installed SPIRV
# headers CMake package, neither of which ships in the NDK.
fetch_vulkan_headers() {
  local project=$1 version=$2 digest=$3 dest=$4 archive="$4.tar.gz"
  curl --fail --location --silent --show-error --retry 2 \
    "https://codeload.github.com/KhronosGroup/$project/tar.gz/refs/tags/$version" -o "$archive"
  local actual
  if command -v sha256sum >/dev/null; then
    actual=$(sha256sum "$archive")
  else
    actual=$(shasum -a 256 "$archive")
  fi
  if [[ "${actual%% *}" != "$digest" ]]; then
    echo "$project archive failed SHA-256 verification" >&2
    return 1
  fi
  mkdir -p "$dest"
  tar -xzf "$archive" --strip-components=1 -C "$dest"
}

install_vulkan_headers() (
  local cache=$1 version=$2 stage
  stage=$(mktemp -d "$cache/.vulkan.XXXXXXXX")
  trap 'rm -rf "$stage"' EXIT
  fetch_vulkan_headers Vulkan-Headers "$version" d73bc5036b6556b741f6985ff600ca720308c5f2850e4a43ceb498bd3de069e7 "$stage/vk"
  fetch_vulkan_headers SPIRV-Headers "$version" cab0a654c4917e16367483296b44cdb1d614e3120c721beafcd37e3a8580486c "$stage/spv"
  cmake -S "$stage/spv" -B "$stage/build" -DCMAKE_INSTALL_PREFIX="$stage/sdk" \
    -DSPIRV_HEADERS_ENABLE_TESTS=OFF -DSPIRV_HEADERS_ENABLE_INSTALL=ON
  cmake --install "$stage/build"
  # Also include vk_video, which Vulkan-Hpp headers reference.
  cp -R "$stage/vk/include/." "$stage/sdk/include/"
  if [[ ! -d "$cache/$version" ]]; then
    mv "$stage/sdk" "$cache/$version"
  fi
)

prepare_android_vulkan() {
  local ndk=$1 host=$2 cache version=vulkan-sdk-1.4.341.0
  export VULKAN_GLSLC="${VULKAN_GLSLC:-$ndk/shader-tools/$host/glslc}"
  if [[ ! -x "$VULKAN_GLSLC" ]]; then
    echo "Set VULKAN_GLSLC to a host glslc executable" >&2
    return 1
  fi
  if [[ -z "${VULKAN_INCLUDE_DIR:-}${SPIRV_HEADERS_DIR:-}${SPIRV_HEADERS_INCLUDE_DIR:-}" ]]; then
    mkdir -p "$CARGO_TARGET_DIR/headers"
    cache=$(cd "$CARGO_TARGET_DIR/headers" && pwd -P)
    if [[ ! -d "$cache/$version" ]]; then
      install_vulkan_headers "$cache" "$version"
    fi
    export VULKAN_INCLUDE_DIR="$cache/$version/include"
    export SPIRV_HEADERS_INCLUDE_DIR="$VULKAN_INCLUDE_DIR"
    export SPIRV_HEADERS_DIR="$cache/$version/share/cmake/SPIRV-Headers"
  fi
  if [[ ! -f "${VULKAN_INCLUDE_DIR:-}/vulkan/vulkan.hpp" ||
        ! -f "${SPIRV_HEADERS_INCLUDE_DIR:-}/spirv/unified1/spirv.hpp" ||
        ! -f "${SPIRV_HEADERS_DIR:-}/SPIRV-HeadersConfig.cmake" ]]; then
    echo "Check VULKAN_INCLUDE_DIR, SPIRV_HEADERS_INCLUDE_DIR and SPIRV_HEADERS_DIR" >&2
    return 1
  fi
}
