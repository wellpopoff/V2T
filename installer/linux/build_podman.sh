#!/usr/bin/env bash
# Сборка V2T в контейнере Podman на Debian 13 (trixie) с извлечением
# бинарника и библиотек для Linux-установщика.
set -euo pipefail

ROOT="$(cd -- "$(dirname -- "$0")/../.." && pwd)"
# Debian 13 (trixie): glibc 2.41 и GCC 14 — совместимы с prebuilt ONNX Runtime
# (требует glibc >= 2.38 / свежий libstdc++), но старее Fedora 45 (glibc 2.44).
IMAGE="${V2T_PODMAN_IMAGE:-mirror.gcr.io/library/rust:1.100-trixie}"
OUT_BIN="$ROOT/tools/linux/v2t.bin"
OUT_LIBS="$ROOT/tools/linux/libs"
TARGET_DIR="$ROOT/tools/linux/target-deb12"

mkdir -p "$ROOT/tools/linux" "$OUT_LIBS" "$TARGET_DIR" \
    "$ROOT/tools/linux/apt-cache" "$ROOT/tools/linux/cargo-registry"

echo "==> Сборка V2T в контейнере: $IMAGE"
podman run --rm \
    --security-opt label=disable \
    -v "$ROOT:/src" \
    -v "$TARGET_DIR:/target" \
    -v "$OUT_LIBS:/outlibs" \
    -v "$ROOT/tools/linux/apt-cache:/var/cache/apt/archives" \
    -v "$ROOT/tools/linux/cargo-registry:/usr/local/cargo/registry" \
    -e "V2T_APT_MIRROR=${V2T_APT_MIRROR:-}" \
    -w /src \
    "$IMAGE" bash -lc '
set -euo pipefail
export PATH="/usr/local/cargo/bin:$PATH"
export DEBIAN_FRONTEND=noninteractive
if [ -n "${V2T_APT_MIRROR:-}" ] && [ -f /etc/apt/sources.list.d/debian.sources ]; then
    sed -i "s|http://deb.debian.org|${V2T_APT_MIRROR}|g; s|https://deb.debian.org|${V2T_APT_MIRROR}|g" /etc/apt/sources.list.d/debian.sources
fi
apt-get update
apt-get install -y --no-install-recommends \
    build-essential cmake ninja-build clang libclang-dev pkg-config libssl-dev \
    libxkbcommon-dev libgl1-mesa-dev libx11-dev libxcb1-dev libxkbcommon-x11-dev \
    libwayland-dev wayland-protocols libvulkan-dev glslang-tools glslc \
    ca-certificates curl xz-utils
# В Debian заголовки Vulkan могут отставать, а ggml-vulkan требует LayerSettingEXT (Vulkan 1.3.274+):
# подставляем актуальные заголовки Khronos Vulkan-Headers (только заголовки, без замены ABI).
mkdir -p /tmp/vkheaders
curl -fsSL https://github.com/KhronosGroup/Vulkan-Headers/archive/refs/tags/v1.4.309.tar.gz \
    | tar -xz -C /tmp/vkheaders --strip-components=1
rm -rf /usr/include/vulkan /usr/include/vk_video
cp -r /tmp/vkheaders/include/vulkan /usr/include/vulkan
cp -r /tmp/vkheaders/include/vk_video /usr/include/vk_video
export CMAKE_GENERATOR=Ninja
export CMAKE_BUILD_PARALLEL_LEVEL=16
export CARGO_TARGET_DIR=/target
LIBCLANG_LIB="$(find /usr/lib -name "libclang.so" 2>/dev/null | head -n 1 || true)"
if [ -n "$LIBCLANG_LIB" ]; then
    export LIBCLANG_PATH="$(dirname "$LIBCLANG_LIB")"
fi
rm -rf /target/release/build/whisper-rs-sys-* /target/release/build/whisper-rs-*
cargo build --release --features vulkan
cp -f /target/release/v2t /src/tools/linux/v2t.bin
cp -Lf /usr/lib/x86_64-linux-gnu/libvulkan.so.1 /outlibs/libvulkan.so.1
cp -Lf /usr/lib/x86_64-linux-gnu/libstdc++.so.6 /outlibs/libstdc++.so.6
cp -Lf /usr/lib/x86_64-linux-gnu/libgcc_s.so.1 /outlibs/libgcc_s.so.1
'

chmod +x "$OUT_BIN"
echo "==> Готово: $OUT_BIN"
ls -lh "$OUT_BIN" "$OUT_LIBS"/*
