# Сборка V2T

V2T — обычное Rust-приложение (eframe/egui + whisper-rs + ONNX Runtime через `ort`). Ниже — сборка на Windows, Linux и macOS.

Общие требования:

- Rust stable (`rustup`, проверено на 1.97; минимум для `whisper-rs-sys` — 1.88);
- C++ компилятор и CMake (нужны для сборки `whisper.cpp` из `whisper-rs-sys`);
- `libclang` для bindgen (генерирует привязки `whisper-rs-sys`; при отсутствии используется встроенный `bindings.rs`, но на Windows он не подходит);
- `ffmpeg` — либо в `PATH`, либо рядом с приложением: `bin\ffmpeg.exe` (Windows) / `bin/ffmpeg` (Linux, macOS);
- интернет при первой сборке: `ort` скачивает prebuilt ONNX Runtime, `whisper-rs-sys` собирает `whisper.cpp`. Для работы приложения после сборки интернет нужен только для скачивания моделей.

## Windows

### Что понадобится

- Windows 10/11 x64;
- **Rust** (MSVC-тулчейн): https://rustup.rs (`rustup default stable-msvc`);
- **Visual Studio Build Tools 2022** с компонентом «Разработка классических приложений на C++» (MSVC + Windows SDK) — https://visualstudio.microsoft.com/visual-cpp-build-tools/;
- **CMake** и **Ninja** в `PATH` (`winget install Kitware.CMake Ninja-build.Ninja` или из Visual Studio Installer);
- **LLVM/libclang** для bindgen (`winget install LLVM.LLVM`) — либо положите библиотеки в `tools\libclang`, `build.ps1` сам выставит `LIBCLANG_PATH`;
- **Git** и **Python** (pip используется для сборки переносимого CUDA-kit);
- **NSIS 3.10** для установщика — `make_installer.bat` скачает его сам в `tools\nsis` или установите вручную.

### Шаг 1. Клонирование и зависимости

```powershell
git clone https://github.com/wellpopoff/V2T.git
cd V2T
```

CUDA-компоненты (если папки `tools\cuda13` ещё нет) — переносимый kit из pip-пакетов NVIDIA, системный CUDA Toolkit не нужен:

```powershell
python -m pip install --target tools\cuda13 nvidia-cuda-nvcc nvidia-cuda-runtime nvidia-cuda-cccl nvidia-cublas
```

`build.ps1` сам разложит `nvcc`, `nvvm/cicc`, заголовки и библиотеки в `tools\cuda13\kit`, сгенерирует `cublas.lib`/`cublasLt.lib` и соберёт проект.

### Шаг 2. Сборка приложения (CUDA + CPU)

```powershell
.\bootstrap.ps1          # скачает ffmpeg/ffprobe в bin\ (или .\bootstrap.bat)
.\build.bat              # запускает build.ps1: CUDA-kit + cargo build --release
```

Если PowerShell блокирует скрипты: `powershell -ExecutionPolicy Bypass -File .\build.ps1`.
В `Cargo.toml` для Windows `whisper-rs` уже подключён с фичей `cuda` (`[target.'cfg(target_os = "windows")'.dependencies]`), поэтому один `v2t.exe` умеет CUDA и CPU (переключение — в интерфейсе галочкой «Использовать GPU» или флагом `--cpu`).

Результат: `v2t.exe` и DLL (`cublas64_13.dll`, `cublasLt64_13.dll`, `cudart64_13.dll`, `DirectML.dll`) в корне проекта.

Проверка:

```powershell
.\start.bat              # GUI
.\v2t.exe --help
.\v2t.exe --selftest "video.mp4" --model gigaam-v4 --language ru --formats txt,srt
.\v2t.exe --download-model gigaam-v4-rnnt   # скачать модель в models\
```

### Шаг 3. Модели

Модели скачиваются в `models\` командой `v2t.exe --download-model ID` или из интерфейса приложения. ID: `gigaam-v4`, `gigaam-v4-rnnt`, `gigaam-multilingual-v2`, `tiny`, `base`, `small`, `small-q5_1`, `medium`, `large-v3-turbo-q5_0`, `large-v3-turbo-q8_0`, `large-v3-turbo`, `large-v3-q5_0`, `large-v3`.

### Шаг 4. Сборка установщика (NSIS, графический мастер)

```powershell
.\make_installer.bat
```

Скрипт `installer\build_installer.ps1` проверит обязательные файлы (`v2t.exe`, DLL, `bin\ffmpeg.exe`, `models\gigaam-v4\...`, `models\ggml-silero-v5.1.2.bin`, `config.json`, `LICENSE`, `README.md`, `THIRD_PARTY_NOTICES.txt`, иконки), скачает при необходимости NSIS 3.10 и соберёт **`dist\V2T-Setup-<версия>.exe`** (версия берётся из `!define APP_VERSION` в `installer\V2T.nsi`, сейчас `0.3.2`).

Мастер установки содержит страницы приветствия, **выбора папки установки** (`MUI_PAGE_DIRECTORY`), **выбора компонентов/моделей** (`MUI_PAGE_COMPONENTS`), ярлыки в меню «Пуск» и на рабочем столе, деинсталлятор и тихую установку `/S /D=C:\V2T`.

**Выбор моделей в установщике:** в базовую секцию всегда входит GigaAM-v4 CTC. Дополнительные модели (GigaAM-v4 RNN-T, GigaAM Multilingual-v2 и все Whisper-модели) — это необязательные секции `/o`, которые не упаковываются в `.exe`, а скачиваются с HuggingFace во время установки через `v2t.exe --download-model ID --verbose` (докачка `.part`, системный прокси, прогресс в окне деталей). Уже установленные модели при обновлении пропускаются, `config.json`, `logs/`, `output/` и `models/` сохраняются.

- Тихая установка только с базовой моделью:
  ```powershell
  .\dist\V2T-Setup-0.3.2.exe /S /D=C:\V2T
  ```
- Тихая установка с дополнительными моделями (список ID через запятую; `/D=` — последним):
  ```powershell
  .\dist\V2T-Setup-0.3.2.exe /S /MODELS=tiny,medium,large-v3-turbo /D=C:\V2T
  ```
- Проверка после установки:
  ```powershell
  C:\V2T\v2t.exe --download-model gigaam-v4-rnnt   # «уже скачана» или докачка
  C:\V2T\v2t.exe --selftest "video.mp4" --model gigaam-v4-rnnt --language ru --formats txt,srt
  ```

**Как добавить новую модель в мастер установщика:** добавьте её в каталог `src/models.rs` (ID и файлы) и в `installer\V2T.nsi` вставьте секцию по образцу существующих:
```nsis
!insertmacro ModelSection SecMyModel "Моя модель — 100 МБ" "my-model-id" 102400
```
и опишите её в блоке `MUI_FUNCTION_DESCRIPTION_BEGIN/END`:
```nsis
!insertmacro MUI_DESCRIPTION_TEXT ${SecMyModel} "Описание модели."
```
Затем пересоберите установщик `.\make_installer.bat` — новая галочка появится на странице «Выбор компонентов», а загрузка выполнится через `v2t.exe --download-model my-model-id`. В массив `$required` в `installer\build_installer.ps1` дополнительные модели добавлять не нужно: они не входят в `.exe`.

Примечание: `src/installer_gui.rs` (окно установщика с выбором моделей на Linux) помечен `#[cfg(target_os = "linux")]` и в Windows/macOS-сборку не входит; на Windows его роль выполняет NSIS-мастер.

## Linux (Ubuntu / Debian / Fedora)

### Зависимости

Ubuntu / Debian:

```bash
sudo apt update
sudo apt install -y build-essential cmake pkg-config libssl-dev libclang-dev clang \
    libx11-dev libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
    libxkbcommon-dev libgl1-mesa-dev ffmpeg \
    vulkan-headers libvulkan-dev glslc glslang-tools
```

Fedora:

```bash
sudo dnf install -y gcc-c++ cmake ninja-build clang clang-devel openssl-devel \
    libxkbcommon-devel mesa-libGL-devel libX11-devel libxcb-devel \
    wayland-devel wayland-protocols-devel ffmpeg-free \
    vulkan-headers vulkan-loader-devel glslc glslang
```

- `libssl-dev` / `openssl-devel` нужен для `native-tls` (скачивание ONNX Runtime при сборке). Можно заменить фичу `ort` на `tls-rustls` в `Cargo.toml`, тогда OpenSSL не потребуется.
- `ffmpeg` из пакета — приложение найдёт его в `PATH`. Если хотите держать всё в папке: `mkdir -p bin && cp "$(command -v ffmpeg)" bin/ffmpeg`.
- Для окна на Wayland/X11 обычно уже достаточно пакетов выше; если система минимальная (сервер/докер), поставьте также `libwayland-dev`/`wayland-devel` и `mesa-utils`.
- Для Vulkan-сборки нужны заголовки Vulkan, загрузчик и компилятор шейдеров (`glslc`); драйвер GPU (NVIDIA/AMD/Intel) должен быть установлен в системе.

### Сборка CPU-версии

```bash
git clone <URL-репозитория> V2T
cd V2T
cargo build --release
./target/release/v2t
```

По умолчанию на Linux `whisper-rs` собирается без GPU (CPU). GigaAM-модели всегда работают на CPU через ONNX Runtime и не требуют CUDA.

### Сборка с CUDA (NVIDIA)

Нужны драйвер NVIDIA и CUDA Toolkit с `nvcc` и cuBLAS (например, `nvidia-cuda-toolkit` из репозиториев Ubuntu или Toolkit с сайта NVIDIA). cuDNN не требуется.

```bash
nvcc --version   # проверить, что toolkit виден
cargo build --release --features cuda
./target/release/v2t
```

Если CUDA Toolkit установлен не в `/usr/local/cuda`, задайте `CUDA_PATH` / `CUDACXX` и `PATH` перед сборкой. При ошибке загрузки CUDA приложение всё равно запустится и переключится на CPU.

### Сборка с Vulkan (AMD/Intel/NVIDIA, без CUDA)

```bash
# Ubuntu / Debian
sudo apt install -y vulkan-headers libvulkan-dev glslc glslang-tools vulkan-tools
# Fedora
sudo dnf install -y vulkan-headers vulkan-loader-devel glslc glslang vulkan-tools

cargo build --release --features vulkan
./target/release/v2t
```

Один бинарник с Vulkan поддерживает и GPU, и CPU: в интерфейсе выбор задаётся галочкой «Использовать GPU (Vulkan)» в «Дополнительных настройках» (`use_gpu` в `config.json`), в CLI — флагом `--cpu`. При ошибке инициализации GPU Whisper автоматически переключается на CPU. В логе и результате (`device`) указывается фактически использованный бэкенд (`Vulkan` / `CPU`).

Можно собрать с `--features "cuda vulkan"`, но обычно достаточно одного бэкенда.

### Запуск и модели

- Модели скачиваются из интерфейса (кнопка «Скачать») или автоматически при первом запуске транскрибации в `models/` рядом с программой (при запуске из `target/release` — в корень проекта, где лежит `Cargo.toml`).
- Для переносимой папки на Linux скопируйте `target/release/v2t`, `bin/ffmpeg` и `models/` в отдельный каталог и запускайте `./v2t`.
- Проверка без GUI: `./target/release/v2t --selftest file.mp4 --model gigaam-v4 --language ru --formats txt,srt`.

### Сборка установщика `.run`

Установщик `dist/V2T-Setup-<версия>-linux-x86_64.run` — self-extracting скрипт (bash + `tar.xz`): проверяет базовые требования (архитектура/glibc/утилиты/место в `/tmp`/SHA-256), распаковывает компоненты во временную папку и запускает **графический установщик** (`v2t.bin --installer-gui`, egui/eframe в том же бинарнике): выбор пути (по умолчанию `~/.local/opt/V2T`, кнопка «Обзор…»), проверка требований (glibc, права, место, Vulkan ICD), выбор дополнительных моделей (GigaAM-v4 RNN-T, GigaAM Multilingual-v2, все Whisper-модели — скачиваются с HuggingFace через `download.rs` с прогрессом, отменой и кнопкой «Повторить» при ошибке), копирование приложения/библиотек/ffmpeg/модели `gigaam-v4` и VAD Silero, создание `.desktop`, иконки, симлинка и `uninstall.sh`. При отсутствии дисплея или с `--text`/`--yes`/`--models` работает консольный режим (в нём `--download-model --verbose` показывает прогресс 5%-строчками в логе, при ошибке в интерактивном режиме предлагается повтор). Служебные флаги бинарника: `--download-model ID`, `--installer-gui STAGE VERSION GLIBC_REQ [TARGET]`, `--installer-apply STAGE VERSION TARGET [MODEL_ID...]` (для автотестов).

Сборка в контейнере Podman на Debian 13 (trixie, glibc 2.41; бинарник требует glibc >= 2.39, так как prebuilt ONNX Runtime требует glibc >= 2.38; на Fedora 45 получалось 2.43):

```bash
# нужен podman; собирает v2t.bin и библиотеки в tools/linux/
./make_installer_linux.sh --build
# при медленном deb.debian.org можно указать зеркало:
V2T_APT_MIRROR=http://mirror.yandex.ru ./make_installer_linux.sh --build
# результат: dist/V2T-Setup-0.3.2-linux-x86_64.run
```

Только пересобрать `.run` из уже готовых компонентов (`tools/linux/v2t.bin`, `tools/linux/libs/`, `tools/linux/ffmpeg`):

```bash
./make_installer_linux.sh
```

- `installer/linux/build_podman.sh` — сборка V2T в `mirror.gcr.io/library/rust:1.100-trixie` с установкой зависимостей сборки в контейнер, подстановкой свежих заголовков Khronos Vulkan-Headers (в Debian 13 старые заголовки без `LayerSettingEXT`) и извлечением бинарника/библиотек. Кэши apt/cargo/сборки лежат в `tools/linux/`.
- `installer/linux/build_run.sh` — сборка staging-каталога, `tar.xz`, расчёт требуемой glibc и SHA-256, генерация `.run`; при отсутствии `tools/linux/ffmpeg` скачивает статический ffmpeg (John Van Sickle).
- `installer/linux/installer.sh.in` — шаблон скрипта установщика (preflight, GUI/текстовый режимы, `--models`), `installer/linux/uninstall.sh` — деинсталлятор.
- `src/installer_gui.rs` — графический установщик (egui): проверки, выбор пути/моделей, копирование и загрузка моделей в фоновом потоке; компилируется только на Linux.
- Проверка установщика: `./dist/V2T-Setup-0.3.2-linux-x86_64.run --check`, графический запуск `./dist/V2T-Setup-0.3.2-linux-x86_64.run`, консольный `--text`/`--yes --dir /tmp/v2t-test --models tiny`, удаление `uninstall.sh --yes`.

## macOS

### Что понадобится

- macOS 12+ (Apple Silicon или Intel);
- **Xcode Command Line Tools** (компилятор C/C++, SDK, libclang): `xcode-select --install`;
- **Homebrew**: https://brew.sh ;
- пакеты: `brew install cmake ffmpeg pkg-config` (при проблемах с bindgen: `brew install llvm`);
- **Rust** через rustup:
  ```bash
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
  source "$HOME/.cargo/env"
  ```
- **Git**.

Если bindgen не находит `libclang`:
```bash
brew install llvm
export LIBCLANG_PATH="$(brew --prefix llvm)/lib"
```

### Шаг 1. Сборка приложения (Metal + CPU)

```bash
git clone https://github.com/wellpopoff/V2T.git
cd V2T
cargo build --release
./target/release/v2t --help
```

В `Cargo.toml` для macOS `whisper-rs` уже подключён с фичей `metal` (`[target.'cfg(target_os = "macos")'.dependencies]`): на Apple Silicon и Intel Mac Whisper использует Metal, при ошибке загрузки автоматически откатывается на CPU. GigaAM-модели (ONNX Runtime CPU) работают без дополнительных настроек.

`ffmpeg` из Homebrew находится через `PATH`; для переносимой папки положите его рядом: `mkdir -p bin && cp "$(brew --prefix ffmpeg)/bin/ffmpeg" bin/ffmpeg`.

Проверка CLI:
```bash
./target/release/v2t --selftest "video.mp4" --model gigaam-v4 --language ru --formats txt,srt
./target/release/v2t --selftest "video.mp4" --model small-q5_1 --formats srt
./target/release/v2t --download-model gigaam-v4-rnnt   # модели в models/
```

### Шаг 2. Сборка .app-бандла

Приложение ищет `bin/ffmpeg`, `models/`, `config.json`, `logs/`, `output/` **рядом с исполняемым файлом**, поэтому в `.app` их нужно класть в `Contents/MacOS/` (а не в `Contents/Resources/`):

```bash
APP=dist/V2T.app
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS/bin" "$APP/Contents/MacOS/models" "$APP/Contents/MacOS/logs" "$APP/Contents/MacOS/output" "$APP/Contents/Resources"

# Бинарник (arm64 или x86_64 — под текущий Mac)
cp target/release/v2t "$APP/Contents/MacOS/v2t"

# ffmpeg
cp "$(brew --prefix ffmpeg)/bin/ffmpeg" "$APP/Contents/MacOS/bin/ffmpeg"

# Модели: можно скопировать уже скачанные или докачать после сборки
cp -R models/. "$APP/Contents/MacOS/models/" 2>/dev/null || true
cp config.json "$APP/Contents/MacOS/config.json"
cp README.md LICENSE THIRD_PARTY_NOTICES.txt "$APP/Contents/Resources/"
```

Универсальный бинарник (arm64 + x86_64) — по желанию:
```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin
lipo -create \
  target/aarch64-apple-darwin/release/v2t \
  target/x86_64-apple-darwin/release/v2t \
  -output "$APP/Contents/MacOS/v2t"
```

Иконка `v2t.icns` из `assets/v2t_256.png`:
```bash
mkdir -p icon.iconset
for s in 16 32 128 256 512; do
  sips -z $s $s assets/v2t_256.png --out "icon.iconset/icon_${s}x${s}.png" >/dev/null
  sips -z $((s*2)) $((s*2)) assets/v2t_256.png --out "icon.iconset/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns icon.iconset -o "$APP/Contents/Resources/v2t.icns"
```

`Info.plist` (`$APP/Contents/Info.plist`):
```xml
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>V2T</string>
  <key>CFBundleDisplayName</key><string>V2T</string>
  <key>CFBundleIdentifier</key><string>io.github.wellpopoff.v2t</string>
  <key>CFBundleVersion</key><string>0.3.2</string>
  <key>CFBundleShortVersionString</key><string>0.3.2</string>
  <key>CFBundleExecutable</key><string>v2t</string>
  <key>CFBundleIconFile</key><string>v2t.icns</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
```

Подпись (ad-hoc, если нет Apple Developer ID):
```bash
codesign --force --deep --sign - "$APP"
xattr -cr "$APP"   # снять карантин после сборки/копирования
```

### Шаг 3. Сборка DMG

```bash
hdiutil create -volname "V2T 0.3.2" -srcfolder "$APP" -ov -format UDZO \
  "dist/V2T-Setup-0.3.2-macos-$(uname -m).dmg"
shasum -a 256 "dist/V2T-Setup-0.3.2-macos-$(uname -m).dmg" | tee "dist/V2T-Setup-0.3.2-macos-$(uname -m).dmg.sha256"
```
Либо `brew install create-dmg` и `create-dmg ... dist/V2T.app dist/`. Для распространения в интернете подпишите и нотаризуйте (`codesign --sign "Developer ID Application: ..."`, `xcrun notarytool submit`, `xcrun stapler staple "$APP"`).

### Модели и выбор моделей на macOS

- В `.app` можно заранее положить модели в `Contents/MacOS/models/` (скачанные через `--download-model ID` или из интерфейса), тогда они работают офлайн сразу после установки.
- Выбор моделей для пользователя: приложение само предлагает скачать любую модель из каталога (кнопки «Скачать» / автозагрузка при старте транскрибации), а при сборке можно сделать несколько DMG или `.pkg` с разными наборами моделей (`pkgbuild --root ... --identifier ... V2T.pkg`).
- Готовый графический установщик с выбором пути и галочками моделей (`src/installer_gui.rs`) сейчас реализован только для Linux; на macOS его аналог — `.dmg` с `.app`, а выбор моделей выполняется в самом приложении. Если нужно точное повторение Linux-мастера на macOS/Windows, портируйте `installer_gui.rs` (уберите `#[cfg(target_os = "linux")]`, замените Unix-специфичные вызовы `symlink`/`PermissionsExt` на кроссплатформенные аналоги и запускайте его из платформенного установщика).

## Общие замечания

- Конфигурация хранится в `config.json` рядом с исполняемым файлом (при запуске из `target/release` — в корне проекта).
- Первая сборка занимает несколько минут: компилируется `whisper.cpp` (CPU/CUDA/Metal/Vulkan) и скачивается ONNX Runtime для вашей платформы.
- Если `whisper-rs-sys` не может сгенерировать привязки, установите `libclang` и пересоберите; на Windows переменную `LIBCLANG_PATH` выставляет `build.ps1`.
- CUDA-сборка на Windows требует CUDA Toolkit; готовый скрипт `build.ps1` собирает переносимый kit из pip-пакетов NVIDIA без системной установки CUDA Toolkit.
- Все сторонние компоненты и их лицензии перечислены в `THIRD_PARTY_NOTICES.txt`.
