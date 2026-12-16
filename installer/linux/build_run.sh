#!/usr/bin/env bash
# Сборка self-extracting установщика V2T для Linux (.run).
set -euo pipefail

ROOT="$(cd -- "$(dirname -- "$0")/../.." && pwd)"
STAGE="$ROOT/tools/linux/stage"
PAYLOAD="$ROOT/tools/linux/payload.tar.xz"
HEADER="$ROOT/tools/linux/installer-header.sh"
LIBS="$ROOT/tools/linux/libs"
FFMPEG="$ROOT/tools/linux/ffmpeg"
VERSION="$(awk -F'"' '/^version[[:space:]]*=/{print $2; exit}' "$ROOT/Cargo.toml")"
OUT="$ROOT/dist/V2T-Setup-${VERSION}-linux-x86_64.run"

BIN="${V2T_BIN:-$ROOT/tools/linux/v2t.bin}"

die() { echo "ОШИБКА: $*" >&2; exit 1; }

[ -n "$VERSION" ] || die "Не удалось определить версию из Cargo.toml"
[ -x "$BIN" ] || die "Не найден бинарник V2T: $BIN (сначала запустите installer/linux/build_podman.sh)"
for lib in libvulkan.so.1 libstdc++.so.6 libgcc_s.so.1; do
    [ -f "$LIBS/$lib" ] || die "Не найдена библиотека $LIBS/$lib (сначала запустите installer/linux/build_podman.sh)"
done

# Статический ffmpeg (John Van Sickle, GPL)
if [ ! -x "$FFMPEG" ]; then
    echo "==> Скачивание статического ffmpeg…"
    mkdir -p "$ROOT/tools/linux"
    tmpdir="$(mktemp -d)"
    tmp_tar="$tmpdir/ffmpeg-static.tar.xz"
    curl -fL --retry 3 -o "$tmp_tar" "https://johnvansickle.com/ffmpeg/releases/ffmpeg-release-amd64-static.tar.xz" \
        || die "Не удалось скачать статический ffmpeg"
    tar -xJf "$tmp_tar" -C "$tmpdir" || die "Не удалось распаковать ffmpeg"
    extracted="$(find "$tmpdir" -maxdepth 2 -type f -name ffmpeg | head -n 1 || true)"
    [ -n "$extracted" ] || die "В архиве ffmpeg не найден бинарник"
    cp -f "$extracted" "$FFMPEG"
    chmod +x "$FFMPEG"
    rm -rf "$tmpdir"
fi
if ldd "$FFMPEG" 2>&1 | grep -q "=>"; then
    die "$FFMPEG не является статическим бинарником"
fi
"$FFMPEG" -version >/dev/null 2>&1 || die "$FFMPEG не запускается"

for f in "$ROOT/models/gigaam-v4/ctc-e2e/model.int8.onnx" \
         "$ROOT/models/gigaam-v4/ctc-e2e/preprocessor.onnx" \
         "$ROOT/models/gigaam-v4/ctc-e2e/tokens.txt" \
         "$ROOT/models/gigaam-v4/LICENSE" \
         "$ROOT/models/ggml-silero-v5.1.2.bin" \
         "$ROOT/config.json" "$ROOT/README.md" "$ROOT/LICENSE" \
         "$ROOT/THIRD_PARTY_NOTICES.txt" "$ROOT/assets/v2t_256.png" \
         "$ROOT/installer/linux/installer.sh.in" "$ROOT/installer/linux/uninstall.sh"; do
    [ -s "$f" ] || die "Не найден обязательный файл: $f"
done

echo "==> Сборка staging-каталога…"
rm -rf "$STAGE"
mkdir -p "$STAGE/bin" "$STAGE/lib" "$STAGE/models/gigaam-v4/ctc-e2e" "$STAGE/assets"

cp -f "$BIN" "$STAGE/v2t.bin"
cat > "$STAGE/v2t" <<'EOF'
#!/bin/sh
SELF="$0"
if command -v readlink >/dev/null 2>&1; then
    SELF="$(readlink -f -- "$SELF" 2>/dev/null || printf '%s' "$SELF")"
fi
DIR="$(CDPATH= cd -- "$(dirname -- "$SELF")" && pwd)"
export LD_LIBRARY_PATH="$DIR/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec "$DIR/v2t.bin" "$@"
EOF
chmod +x "$STAGE/v2t"

cp -Lf "$LIBS/libvulkan.so.1" "$STAGE/lib/libvulkan.so.1"
cp -Lf "$LIBS/libstdc++.so.6" "$STAGE/lib/libstdc++.so.6"
cp -Lf "$LIBS/libgcc_s.so.1" "$STAGE/lib/libgcc_s.so.1"
cp -f "$FFMPEG" "$STAGE/bin/ffmpeg"
chmod +x "$STAGE/bin/ffmpeg"

cp -f "$ROOT/models/gigaam-v4/ctc-e2e/model.int8.onnx" "$STAGE/models/gigaam-v4/ctc-e2e/"
cp -f "$ROOT/models/gigaam-v4/ctc-e2e/preprocessor.onnx" "$STAGE/models/gigaam-v4/ctc-e2e/"
cp -f "$ROOT/models/gigaam-v4/ctc-e2e/tokens.txt" "$STAGE/models/gigaam-v4/ctc-e2e/"
cp -f "$ROOT/models/gigaam-v4/LICENSE" "$STAGE/models/gigaam-v4/LICENSE"
# VAD Silero входит в базовый комплект (как в Windows-установщике).
cp -f "$ROOT/models/ggml-silero-v5.1.2.bin" "$STAGE/models/ggml-silero-v5.1.2.bin"

cp -f "$ROOT/config.json" "$STAGE/config.json"
cp -f "$ROOT/README.md" "$STAGE/README.md"
cp -f "$ROOT/LICENSE" "$STAGE/LICENSE"
cp -f "$ROOT/THIRD_PARTY_NOTICES.txt" "$STAGE/THIRD_PARTY_NOTICES.txt"
cp -f "$ROOT/assets/v2t_256.png" "$STAGE/assets/v2t.png"
cp -f "$ROOT/installer/linux/uninstall.sh" "$STAGE/uninstall.sh"
chmod +x "$STAGE/uninstall.sh" "$STAGE/v2t.bin"

# Минимальная требуемая версия glibc для всех ELF-файлов комплекта.
max_glibc() {
    local ver="" f v
    for f in "$@"; do
        v="$(objdump -T "$f" 2>/dev/null | grep -o 'GLIBC_[0-9.]*' | sed 's/^GLIBC_//' | sort -Vu | tail -n 1 || true)"
        if [ -n "$v" ] && { [ -z "$ver" ] || [ "$(printf '%s\n%s\n' "$ver" "$v" | sort -V | tail -n 1)" = "$v" ]; }; then
            ver="$v"
        fi
    done
    printf '%s\n' "${ver:-2.17}"
}
GLIBC_REQ="$(max_glibc "$STAGE/v2t.bin" "$STAGE/lib/libvulkan.so.1" "$STAGE/lib/libstdc++.so.6" "$STAGE/lib/libgcc_s.so.1")"
echo "==> Требуемая glibc: >= $GLIBC_REQ"

UNPACKED_KB="$(du -sk "$STAGE" | awk '{print $1}')"

echo "==> Упаковка payload (tar.xz)…"
rm -f "$PAYLOAD"
tar -I 'xz -T0 -6' -C "$STAGE" -cf "$PAYLOAD" .
PAYLOAD_SHA256="$(sha256sum "$PAYLOAD" | awk '{print $1}')"
PAYLOAD_SIZE_BYTES="$(stat -c '%s' "$PAYLOAD")"

echo "==> Генерация заголовка скрипта…"
python3 - "$ROOT/installer/linux/installer.sh.in" "$HEADER" \
    "$VERSION" "$GLIBC_REQ" "$PAYLOAD_SHA256" "$PAYLOAD_SIZE_BYTES" "$UNPACKED_KB" <<'PY'
import sys
src, dst, version, glibc_req, sha, size, unpacked = sys.argv[1:8]
text = open(src, "r", encoding="utf-8").read()
repl = {
    "__V2T_VERSION__": version,
    "__GLIBC_REQ__": glibc_req,
    "__PAYLOAD_SHA256__": sha,
    "__PAYLOAD_SIZE_BYTES__": size,
    "__UNPACKED_KB__": unpacked,
}
for k, v in repl.items():
    text = text.replace(k, v)
if "__" in text.replace("__ARCHIVE_BELOW__", ""):
    # допустимы имена переменных/функций с двойным подчёркиванием
    pass
open(dst, "w", encoding="utf-8").write(text)
PY
bash -n "$HEADER" || die "Синтаксическая ошибка в сгенерированном заголовке"
if grep -q '__V2T_VERSION__\|__GLIBC_REQ__\|__PAYLOAD_SHA256__\|__PAYLOAD_SIZE_BYTES__\|__UNPACKED_KB__' "$HEADER"; then
    die "Не все плейсхолдеры заменены в заголовке"
fi

echo "==> Сборка .run…"
mkdir -p "$ROOT/dist"
rm -f "$OUT"
cat "$HEADER" "$PAYLOAD" > "$OUT"
chmod +x "$OUT"

echo "==> Готово: $OUT"
ls -lh "$OUT"
echo "SHA256: $(sha256sum "$OUT" | awk '{print $1}')"
