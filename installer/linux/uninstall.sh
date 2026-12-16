#!/usr/bin/env bash
# Удаление V2T, установленного через .run-установщик.
set -uo pipefail

ASSUME_YES=0
while [ $# -gt 0 ]; do
    case "$1" in
        -y|--yes) ASSUME_YES=1 ;;
        -h|--help)
            echo "Использование: $0 [--yes]"
            exit 0
            ;;
        *) echo "Неизвестный аргумент: $1" >&2; exit 2 ;;
    esac
    shift
done

SELF="$0"
if command -v readlink >/dev/null 2>&1; then
    SELF="$(readlink -f -- "$0" 2>/dev/null || printf '%s' "$0")"
fi
DIR="$(dirname -- "$SELF")"
DIR="$(cd -- "$DIR" && pwd)" || { echo "Не удалось определить папку установки" >&2; exit 1; }

# Защита от случайного удаления важных каталогов.
case "$DIR" in
    ""|"/"|"/usr"|"/usr/local"|"${HOME:-/root}") echo "Отказ: небезопасный путь ${DIR}" >&2; exit 1 ;;
esac
if [ ! -f "$DIR/v2t.bin" ] && [ ! -f "$DIR/install.info" ]; then
    echo "В ${DIR} не найден V2T; удаление отменено." >&2
    exit 1
fi

echo "V2T будет удалён из: ${DIR}"
if [ "$ASSUME_YES" -ne 1 ]; then
    printf 'Удалить V2T вместе с настройками, журналами и скачанными моделями? [y/N]: '
    IFS= read -r ans || ans=""
    case "$ans" in
        y|Y|yes|YES|д|Д|да|Да|ДА) ;;
        *) echo "Отменено."; exit 0 ;;
    esac
fi

if [ "$(id -u)" -eq 0 ]; then
    data_dir="/usr/share"
    bin_dir="/usr/local/bin"
else
    data_dir="${XDG_DATA_HOME:-${HOME:-/root}/.local/share}"
    bin_dir="${HOME:-/root}/.local/bin"
fi

rm -f -- "$data_dir/applications/v2t.desktop" 2>/dev/null || true
rm -f -- "$data_dir/icons/hicolor/256x256/apps/v2t.png" 2>/dev/null || true
if [ -L "$bin_dir/v2t" ]; then
    target_link="$(readlink -f -- "$bin_dir/v2t" 2>/dev/null || true)"
    if [ "$target_link" = "$DIR/v2t" ]; then
        rm -f -- "$bin_dir/v2t" 2>/dev/null || true
    fi
fi
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$data_dir/applications" >/dev/null 2>&1 || true
fi

cd / || true
rm -rf -- "$DIR"
echo "V2T удалён."
