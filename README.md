# V2T — офлайн-расшифровка видео и аудио в текст

**V2T (Video to Text)** — нативное кроссплатформенное приложение на Rust (egui/eframe) для локальной расшифровки видео и аудио в текст и субтитры. Работает офлайн: речь распознаётся на видеокарте NVIDIA (CUDA), Metal (macOS) или CPU. Поддерживает Windows, Linux и macOS.

![Интерфейс V2T](docs/screenshot.png)

## Возможности

- **Видео/аудио → текст**: MP4, MKV, MOV, AVI, WEBM, TS, MP3, WAV, M4A, FLAC, OGG и другие форматы (декодирование через ffmpeg).
- **Два движка распознавания:**
  - **GigaAM от Сбера** (ONNX Runtime, CPU) — три модели:
    - `gigaam-v4` — CTC E2E (RU/EN), ~231 МБ, очень быстрый (~30–40× realtime);
    - `gigaam-v4-rnnt` — RNN-T (RU/EN), ~244 МБ, лучшее качество и форматирование;
    - `gigaam-multilingual-v2` — RNN-T на 21 язык (RU, EN, KK, KY, UZ, BE, FR, ES, BA, KA, HY, RO, TK, AZ, TG, DE, IT, NL, PL, PT, TT), ~774 МБ.
  - **Whisper** (`whisper.cpp`, CUDA/Metal/Vulkan/CPU) — `large-v3`, `large-v3-turbo` (включая `q8_0`/`q5_0`), `medium`, `small`, `small-q5_1`, `base`, `tiny`; автоопределение языка, перевод на английский, VAD (Silero), beam search, Flash Attention, начальный промпт.
- **Форматы результата**: TXT (абзацы), SRT, VTT, JSON (сегменты с таймкодами).
- **Сохранение** рядом с исходным файлом или в выбранную папку.
- **Современный интерфейс**: тёмная тема с боковой панелью, карточками и акцентными кнопками; drag-and-drop, прогресс с ETA и скоростью, вкладки «Результат»/«Журнал», копирование текста, отмена задачи, авт. открытие папки.
- **Управление моделями**: скачивание с прогрессом и докачкой (`.part`), удаление с диска.
- **Настройки** (`config.json`): модель, язык, режим, форматы, VAD и его порог, GPU/CPU для Whisper, Flash Attention, учёт предыдущего текста, начальный промпт, Beam, потоки CPU, длина фрагмента GigaAM, папка вывода и др.
- **CLI-режим**: `v2t --selftest FILE --model ID --language ru --formats txt,srt,json [--cpu]`.

## Установка (Windows)

Готовый установщик: **`dist\V2T-Setup-0.1.0.exe`** (собирается `make_installer.bat`).

- Установка не требует прав администратора: по умолчанию в `%LOCALAPPDATA%\Programs\V2T`.
- Включает `v2t.exe`, библиотеки CUDA/DirectML/VC++ Runtime, `bin\ffmpeg.exe`, модель GigaAM-v4 CTC, VAD Silero, модель Whisper `small-q5_1` (опциональный компонент), `config.json`, README и уведомления о лицензиях.
- Создаёт ярлыки в меню «Пуск» и на рабочем столе, запись в «Установка и удаление программ» и деинсталлятор.
- Тихая установка: `V2T-Setup-0.1.0.exe /S /D=C:\V2T`.

Остальные модели GigaAM и Whisper скачиваются из приложения при выборе.

## Сборка

- **Windows** — `build.bat` (собирает переносимый CUDA-kit из pip-пакетов NVIDIA в `tools\cuda13`, затем release-сборку и копирует exe/DLL в корень). Подробности — в [BUILD.md](BUILD.md).
- **Linux** — `cargo build --release` (CPU) или `cargo build --release --features cuda` / `--features vulkan`; нужны `build-essential`, `cmake`, `libssl-dev`, `libclang-dev`, `ffmpeg` и библиотеки X11/Wayland/OpenGL. Пошагово — в [BUILD.md](BUILD.md).
- **macOS** — `xcode-select --install`, `brew install cmake ffmpeg pkg-config`, затем `cargo build --release` (Metal включается автоматически в `Cargo.toml`). Пошагово — в [BUILD.md](BUILD.md).

`ffmpeg` приложение ищет в `PATH` или в `bin\ffmpeg.exe` (Windows) / `bin/ffmpeg` (Linux, macOS). Модели скачиваются в `models/` рядом с программой (при запуске из `target/release` — в корень проекта).

## CLI

```bash
./target/release/v2t --selftest "video.mp4" --model gigaam-v4-rnnt --language ru --formats txt,srt,vtt,json
./target/release/v2t --selftest "video.mp4" --model large-v3 --formats srt --cpu
```

## Модели

| ID | Движок | Размер | Назначение |
|---|---|---|---|
| `gigaam-v4` | GigaAM-v4 CTC E2E (ONNX, CPU) | ~231 МБ | Русский/английский, очень быстро |
| `gigaam-v4-rnnt` | GigaAM-v4 RNN-T (ONNX, CPU) | ~244 МБ | Русский/английский, лучшее качество и форматирование |
| `gigaam-multilingual-v2` | GigaAM Multilingual-v2 RNN-T (ONNX, CPU) | ~774 МБ | 21 язык |
| `large-v3` | Whisper large-v3 (CUDA/Metal/CPU) | ~2,9 ГБ | Максимальное качество, перевод на английский |
| `large-v3-turbo` | Whisper large-v3-turbo | ~1,5 ГБ | Быстро + качество |
| `large-v3-turbo-q8_0` / `q5_0` | Whisper turbo квант | 0,8 / 0,55 ГБ | Быстрый вариант для слабых GPU |
| `large-v3-q5_0` | Whisper large квант | ~1 ГБ | Экономия VRAM |
| `medium` / `small` / `small-q5_1` / `base` / `tiny` | Whisper | 1,4 ГБ … 74 МБ | Компромисс скорость/качество |

Модели хранятся в `models/`, VAD-модель Silero (`ggml-silero-v5.1.2.bin`) — там же. Скачивание поддерживает докачку после обрыва.

## Структура проекта

```
src/main.rs        точка входа, CLI (--selftest), логирование, иконка окна
src/ui.rs          интерфейс egui/eframe
src/worker.rs      фоновые потоки: скачивание, декодирование, транскрибация, экспорт
src/engine.rs      движок Whisper (whisper-rs, CUDA/Metal/Vulkan/CPU, VAD)
src/gigaam.rs      движок GigaAM (ONNX Runtime: CTC E2E, RNN-T v4 и Multilingual-v2)
src/audio.rs       декодирование через ffmpeg (16 кГц mono f32), probe
src/subtitles.rs   экспорт TXT/SRT/VTT/JSON
src/models.rs      каталог моделей и URL
src/download.rs    загрузка с HuggingFace (докачка, прогресс, прокси)
src/config.rs      config.json
src/gpu.rs         определение NVIDIA GPU через nvidia-smi
src/paths.rs       пути внутри папки программы
build.rs           встраивание иконки в exe на Windows (rc.exe)
assets/            иконка v2t.ico, PNG-превью, RGBA для окна egui, мел-фильтры GigaAM
installer/         NSIS-скрипт, сборка установщика, генератор иконки
bootstrap.ps1      скачивание ffmpeg в bin\ (Windows)
build.ps1          сборка CUDA-kit и release-сборка (Windows)
make_installer.bat сборка установщика NSIS в dist\
start.bat          запуск GUI (Windows)
start_debug.bat    запуск с консолью и --verbose (Windows)
BUILD.md           инструкция по сборке для Windows, Linux и macOS
```

## Лицензия

Код V2T распространяется по лицензии [MIT](LICENSE). Сторонние компоненты (GigaAM, ONNX Runtime, whisper.cpp, FFmpeg, CUDA/cuBLAS, DirectML, VC++ Runtime, Rust-крейты) и их лицензии перечислены в [THIRD_PARTY_NOTICES.txt](THIRD_PARTY_NOTICES.txt).

## Заметки

- При ошибке загрузки CUDA/Metal модель Whisper автоматически переключается на CPU.
- GigaAM: длинное аудио режется на фрагменты (по умолчанию до 25 с, настраивается) по паузам; для CTC таймкоды SRT — по позициям токенов, для RNN-T — приближённые (пропорционально длине предложений внутри фрагмента).
- Логи пишутся в `logs/app.log`.
