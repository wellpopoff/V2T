#!/usr/bin/env bash
# Сборка Linux-установщика V2T (.run).
#   ./make_installer_linux.sh            — только упаковка .run из готовых компонентов
#   ./make_installer_linux.sh --build    — сначала пересобрать V2T в Podman (Debian 13)
set -euo pipefail
ROOT="$(cd -- "$(dirname -- "$0")" && pwd)"

if [ "${1:-}" = "--build" ]; then
    shift
    "$ROOT/installer/linux/build_podman.sh" "$@"
fi
exec "$ROOT/installer/linux/build_run.sh" "$@"
