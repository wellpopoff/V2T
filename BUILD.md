# Сборка V2T

V2T — обычное Rust-приложение (eframe/egui + whisper-rs + ONNX Runtime через `ort`). Ниже — сборка на Windows, Linux и macOS.

Общие требования:

- Rust stable (`rustup`, проверено на 1.97; минимум для `whisper-rs-sys` — 1.88);
- C++ компилятор и CMake (нужны для сборки `whisper.cpp` из `whisper-rs-sys`);
- `libclang` для bindgen (генерирует привязки `whisper-rs-sys`; при отсутствии используется встроенный `bindings.rs`, но на Windows он не подходит);
- `ffmpeg` — либо в `PATH`, либо рядом с приложением: `bin\ffmpeg.exe` (Windows) / `bin/ffmpeg` (Linux, macOS);
- интернет при первой сборке: `ort` скачивает prebuilt ONNX Runtime, `whisper-rs-sys` собирает `whisper.cpp`. Для работы приложения после сборки интернет нужен только для скачивания моделей.

## Windows

Подробности и скрипты уже в репозитории:

1. Установите Rust (MSVC), Visual Studio Build Tools (MSVC + Windows SDK), CMake, Ninja.
2. CUDA-компоненты для `ggml-cuda` лежат в `tools\cuda13` (или восстановите их по командам из `README.md`), `libclang` — в `tools\libclang`.
3. `build.bat` — соберёт CUDA-kit, выполнит `cargo build --release --features ...` (в `Cargo.toml` для Windows `whisper-rs` уже включён с `cuda`), скопирует `v2t.exe` и DLL в корень.
4. `start.bat` — запуск; `make_installer.bat` — сборка NSIS-установщика в `dist\`.

`whisper-rs` для Windows объявлен с фичей `cuda` в `[target.'cfg(target_os = "windows")'.dependencies]`.

## Linux (Ubuntu / Debian)

### Зависимости

```bash
sudo apt update
sudo apt install -y build-essential cmake pkg-config libssl-dev libclang-dev clang \
    libx11-dev libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
    libxkbcommon-dev libgl1-mesa-dev ffmpeg
```

- `libssl-dev` нужен для `native-tls` (скачивание ONNX Runtime при сборке). Можно заменить фичу `ort` на `tls-rustls` в `Cargo.toml`, тогда OpenSSL не потребуется.
- `ffmpeg` из пакета — приложение найдёт его в `PATH`. Если хотите держать всё в папке: `mkdir -p bin && cp "$(command -v ffmpeg)" bin/ffmpeg`.
- Для окна на Wayland/X11 обычно уже достаточно пакетов выше; если система минимальная (сервер/докер), поставьте также `libwayland-dev libxkbcommon-x11-dev` и `mesa-utils`.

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
sudo apt install -y libvulkan-dev glslc vulkan-tools
cargo build --release --features vulkan
./target/release/v2t
```

Можно собрать с `--features "cuda vulkan"`, но обычно достаточно одного бэкенда.

### Запуск и модели

- Модели скачиваются из интерфейса (кнопка «Скачать») или автоматически при первом запуске транскрибации в `models/` рядом с программой (при запуске из `target/release` — в корень проекта, где лежит `Cargo.toml`).
- Для переносимой папки на Linux скопируйте `target/release/v2t`, `bin/ffmpeg` и `models/` в отдельный каталог и запускайте `./v2t`.
- Проверка без GUI: `./target/release/v2t --selftest file.mp4 --model gigaam-v4 --language ru --formats txt,srt`.

## macOS

### Зависимости

```bash
xcode-select --install          # компилятор C/C++, SDK, libclang
brew install cmake ffmpeg pkg-config
# Rust: https://rustup.rs
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

`ffmpeg` из Homebrew будет найден через `PATH`; либо скопируйте его в `bin/ffmpeg`:
`mkdir -p bin && cp "$(brew --prefix ffmpeg)/bin/ffmpeg" bin/ffmpeg`.

Если bindgen не находит `libclang`:

```bash
brew install llvm
export LIBCLANG_PATH="$(brew --prefix llvm)/lib"
```

### Сборка и запуск

```bash
git clone <URL-репозитория> V2T
cd V2T
cargo build --release
./target/release/v2t
```

Для macOS в `Cargo.toml` `whisper-rs` уже подключён с фичей `metal` — на Apple Silicon (M1–M5) и Intel Mac используется Metal, при ошибке загрузки — автоматический откат на CPU. GigaAM-модели (ONNX Runtime CPU) работают на macOS без дополнительных настроек.

Если macOS блокирует неподписанный бинарник, скачанный из интернета:

```bash
xattr -dr com.apple.quarantine ./target/release/v2t
```

Для распространения в виде `.app` создайте бандл вручную:

```
V2T.app/Contents/MacOS/v2t
V2T.app/Contents/MacOS/bin/ffmpeg
V2T.app/Contents/Resources/models/...
```

(приложение ищет `bin/ffmpeg` и `models/` рядом с исполняемым файлом).

## Общие замечания

- Конфигурация хранится в `config.json` рядом с исполняемым файлом (при запуске из `target/release` — в корне проекта).
- Первая сборка занимает несколько минут: компилируется `whisper.cpp` (CPU/CUDA/Metal/Vulkan) и скачивается ONNX Runtime для вашей платформы.
- Если `whisper-rs-sys` не может сгенерировать привязки, установите `libclang` и пересоберите; на Windows переменную `LIBCLANG_PATH` выставляет `build.ps1`.
- CUDA-сборка на Windows требует CUDA Toolkit; готовый скрипт `build.ps1` собирает переносимый kit из pip-пакетов NVIDIA без системной установки CUDA Toolkit.
- Все сторонние компоненты и их лицензии перечислены в `THIRD_PARTY_NOTICES.txt`.
