# V2T — офлайн-расшифровка видео и аудио в текст

**V2T (Video to Text)** — нативное кроссплатформенное приложение на Rust (egui/eframe) для локальной расшифровки видео и аудио в текст и субтитры. Работает полностью офлайн: речь распознаётся на видеокарте NVIDIA (CUDA), Apple Silicon / Intel Mac (Metal) или CPU. Поддерживает Windows, Linux и macOS.

![Интерфейс V2T](docs/screenshot.png)

## Содержание

- [Возможности](#возможности)
- [Модели](#модели)
- [Как это работает](#как-это-работает)
- [Установка (Windows)](#установка-windows)
- [Сборка](#сборка)
- [CLI](#cli)
- [Настройки](#настройки)
- [Структура проекта](#структура-проекта)
- [Производительность](#производительность)
- [Решение проблем](#решение-проблем)
- [Лицензия](#лицензия)

## Возможности

- **Видео/аудио → текст**: MP4, MKV, MOV, AVI, WEBM, TS, MP3, WAV, M4A, FLAC, OGG и другие форматы (декодирование через `ffmpeg`).
- **Два движка распознавания:**
  - **GigaAM от Сбера** (ONNX Runtime, CPU) — три модели: `gigaam-v4` (CTC E2E, RU/EN, ~231 МБ, очень быстрый), `gigaam-v4-rnnt` (RNN-T, RU/EN, ~244 МБ, лучшее качество и форматирование), `gigaam-multilingual-v2` (RNN-T, **21 язык**, ~774 МБ).
  - **Whisper** (`whisper.cpp`, CUDA/Metal/Vulkan/CPU) — `large-v3`, `large-v3-turbo` (включая `q8_0`/`q5_0`), `medium`, `small`, `small-q5_1`, `base`, `tiny`; автоопределение языка, перевод на английский, VAD (Silero), beam search, Flash Attention, начальный промпт.
- **Форматы результата**: TXT (абзацы), SRT, VTT, JSON (сегменты с таймкодами и метаданными).
- **Сохранение** рядом с исходным файлом или в выбранную папку.
- **Современный интерфейс**: тёмная, светлая и системная тема (переключатель в шапке, выбор сохраняется в `config.json`), боковая панель, карточки и акцентные кнопки; drag-and-drop, прогресс с ETA и скоростью, вкладки «Результат»/«Журнал», копирование результата, отмена задачи, авт. открытие папки.
- **Управление моделями**: скачивание с прогрессом и докачкой (`.part`), удаление с диска.
- **Гибкие настройки**: VAD и порог VAD, GPU/CPU для Whisper, Flash Attention, учёт предыдущего текста, начальный промпт, Beam, потоки CPU, длина фрагмента GigaAM, форматы, режим, язык, папка вывода.
- **CLI-режим** для проверки без GUI: `v2t --selftest FILE --model ID --language ru --formats txt,srt,json [--cpu]`.
- **Обновления**: кнопка «Проверить обновления» в шапке и автопроверка при запуске (GitHub Releases репозитория `wellpopoff/V2T`); при наличии новой версии автоматически появляется компактная плашка, а по кнопке «Подробнее» — окно с версией, размером установщика, краткой сводкой изменений и кнопками «Обновить до X.Y.Z», «Позже», «Страница релиза». По согласию приложение скачивает установщик с прогрессом, скоростью и ETA, проверяет SHA-256, устанавливает (Linux `.run` → `--yes --dir`, Windows NSIS `/S /D=...` после выхода) и перезапускается. CLI: `v2t --check-updates`, `v2t --update`.
- **Никакой телеметрии и отправки данных**: аудио и результаты не покидают компьютер; интернет нужен только для скачивания моделей с HuggingFace.

## Модели

| ID | Движок | Размер | Назначение |
|---|---|---|---|
| `gigaam-v4` | GigaAM-v4 CTC E2E (ONNX, CPU) | ~231 МБ | Русский/английский, очень быстро, пунктуация |
| `gigaam-v4-rnnt` | GigaAM-v4 RNN-T (ONNX, CPU) | ~244 МБ | Русский/английский, лучшее качество и форматирование |
| `gigaam-multilingual-v2` | GigaAM Multilingual-v2 RNN-T (ONNX, CPU) | ~774 МБ | 21 язык: RU, EN, KK, KY, UZ, BE, FR, ES, BA, KA, HY, RO, TK, AZ, TG, DE, IT, NL, PL, PT, TT |
| `large-v3` | Whisper large-v3 (CUDA/Metal/CPU) | ~2,9 ГБ | Максимальное качество, перевод на английский |
| `large-v3-turbo` | Whisper large-v3-turbo | ~1,5 ГБ | Быстро + качество |
| `large-v3-turbo-q8_0` / `q5_0` | Whisper turbo квант | 0,8 / 0,55 ГБ | Быстрый вариант для слабых GPU |
| `large-v3-q5_0` | Whisper large квант | ~1 ГБ | Экономия VRAM |
| `medium` | Whisper medium | ~1,4 ГБ | Хорошее качество при меньших требованиях |
| `small` / `small-q5_1` | Whisper small | 465 / 181 МБ | Быстрый черновик |
| `base` / `tiny` | Whisper base / tiny | 141 / 74 МБ | Очень быстрый черновик |

Рекомендации:
- русский/английский без перевода — `gigaam-v4-rnnt` (лучшее качество) или `gigaam-v4` (самый быстрый);
- другие языки — `gigaam-multilingual-v2` или Whisper;
- перевод на английский/максимальное качество на GPU — `large-v3` / `large-v3-turbo`;
- слабая видеокарта/мало VRAM — `large-v3-turbo-q5_0`, `large-v3-q5_0`, `medium`.

Модели хранятся в `models/`, VAD-модель Silero (`ggml-silero-v5.1.2.bin`) — там же. Скачивание поддерживает докачку после обрыва и системный прокси Windows.

## Как это работает

1. **Декодирование**: `ffmpeg` (PyAV-подобный пайп) превращает любой видео/аудиофайл в mono float32 16 кГц; при отсутствии `ffmpeg` приложение подскажет его установить.
2. **GigaAM (ONNX Runtime)**:
   - CTC E2E: `preprocessor.onnx` (лог-мел) → `model.int8.onnx` → CTC-декодирование по `tokens.txt`;
   - RNN-T: собственный 64-канальный лог-мел на `rustfft` (фильтры GigaAM встроены в `assets/gigaam_mel_*.bin`) → `encoder.int8.onnx` → `advance.onnx` (жадный RNN-T декодер) → SentencePiece-декодер; для Multilingual-v2 передаётся one-hot `language_vector`.
   - Длинное аудио режется на фрагменты (по умолчанию ≤25 с, настраивается) по паузам; тишина отбрасывается при включённом VAD.
3. **Whisper (`whisper.cpp`)**:
   - модель GGML загружается в CUDA (или Metal/Vulkan/CPU) и кэшируется между запусками;
   - при ошибке ускорения автоматически переключается на CPU;
   - опционально применяется Silero VAD с настраиваемым порогом.
4. **Сегменты** (таймкоды + текст) экспортируются в TXT/SRT/VTT/JSON. Для CTC таймкоды берутся по позициям токенов, для RNN-T — пропорционально длине предложений внутри фрагмента.

## Установка

### Linux

Готовый установщик: **`dist/V2T-Setup-0.3.2-linux-x86_64.run`** (собирается `./make_installer_linux.sh --build`).

```bash
chmod +x V2T-Setup-0.3.2-linux-x86_64.run
./V2T-Setup-0.3.2-linux-x86_64.run
```

- Запускает **графический установщик** (стиль V2T): выбор папки установки (по умолчанию `~/.local/opt/V2T` или кнопка «Обзор…»), наглядная проверка требований (Linux x86_64, glibc, свободное место, права на запись, графическое окружение, Vulkan-драйвер), выбор дополнительных моделей для скачивания и прогресс установки. Если графического окружения нет или указан `--text`/`--yes`, работает консольный режим.
- **Выбор моделей:** GigaAM-v4 CTC и VAD Silero всегда в комплекте; в окне установщика можно отметить дополнительные модели — GigaAM-v4 RNN-T, GigaAM Multilingual-v2, любые Whisper-модели (`tiny`, `base`, `small`, `small-q5_1`, `medium`, `large-v3-turbo-q5_0`, `large-v3-turbo-q8_0`, `large-v3-turbo`, `large-v3-q5_0`, `large-v3`) — они скачиваются с HuggingFace при установке с прогрессом, отменой и кнопкой «Повторить» при ошибке (докачка `.part`). Уже установленные модели при обновлении помечаются и не скачиваются повторно; остальные можно докачать позже из интерфейса V2T.
- Проверяет целостность архива (SHA-256). Установка от обычного пользователя, без root. Создаёт ярлык в меню приложений, иконку и симлинк `~/.local/bin/v2t`; удаление — `<папка установки>/uninstall.sh`.
- Включает всё необходимое для работы офлайн: `v2t` (Whisper Vulkan+CPU и GigaAM ONNX), встроенный ONNX Runtime, библиотеки `libvulkan.so.1`/`libstdc++`/`libgcc_s`, статический `ffmpeg`, модель GigaAM-v4 CTC, VAD Silero, `LICENSE`, `README.md` и `THIRD_PARTY_NOTICES.txt`.
- Если Vulkan-драйвер не найден, установщик предупреждает и настраивает Whisper на CPU (`use_gpu=false`); GigaAM всегда работает на CPU.
- Опции: `--dir PATH` (задать/предзаполнить путь), `--models ID1,ID2` (доп. модели для консольного режима: загрузка с прогрессом в логе и предложением повтора при ошибке), `--text` (консольный режим), `--yes`, `--check`, `--uninstall`, `--help`. При обновлении сохраняются `config.json`, `logs/`, `output/` и скачанные модели.
- Бинарник собран в Debian 13 (trixie); требуется glibc >= 2.39 (Ubuntu 24.04+, Debian 13+, Fedora 40+ и новее) — установщик проверяет версию glibc. Причина: prebuilt ONNX Runtime требует glibc >= 2.38.

### Windows

Готовый установщик: **`dist\V2T-Setup-0.3.2.exe`** (собирается `make_installer.bat`; инструкция — в [BUILD.md](BUILD.md#windows)).

![Установщик V2T — выбор дополнительных моделей](docs/images/installer-models.png)

- Установка не требует прав администратора: по умолчанию в `%LOCALAPPDATA%\Programs\V2T`. Проверяется разрядность x64; мастер содержит страницы приветствия, выбора папки и **выбора компонентов/моделей**.
- **Выбор моделей:** в базовый комплект всегда входит GigaAM-v4 CTC. На странице «Выбор компонентов» можно отметить дополнительные модели — GigaAM-v4 RNN-T, GigaAM Multilingual-v2 и любые Whisper-модели (`tiny`, `base`, `small`, `small-q5_1`, `medium`, `large-v3-turbo-q5_0`, `large-v3-turbo-q8_0`, `large-v3-turbo`, `large-v3-q5_0`, `large-v3`) — они скачиваются с HuggingFace во время установки с прогрессом в журнале, докачкой после обрыва и кнопкой «Повторить» при ошибке.
- **Обновление:** уже скачанные модели не загружаются повторно, а `config.json`, `logs/`, `output/` и модели сохраняются.
- Базовый комплект: `v2t.exe`, библиотеки CUDA (`cublas64_13.dll`, `cublasLt64_13.dll`, `cudart64_13.dll`), `DirectML.dll`, VC++ Runtime, `bin\ffmpeg.exe`, модель GigaAM-v4 CTC, VAD Silero, `LICENSE`, `README.md` и `THIRD_PARTY_NOTICES.txt`.
- Создаёт ярлыки в меню «Пуск» и на рабочем столе, запись в «Установка и удаление программ» и деинсталлятор `uninstall.exe`.
- Тихая установка: `V2T-Setup-0.3.2.exe /S /D=C:\V2T`. Выбор моделей в тихом режиме: `V2T-Setup-0.3.2.exe /S /MODELS=tiny,medium /D=C:\V2T` (параметр `/D=` указывается последним).
- Встроенный механизм обновлений (`v2t --check-updates`, кнопка «Проверить обновления») использует этот же установщик для тихого обновления `/S /D=<папка установки>` с сохранением данных.

Остальные модели можно докачать позже из интерфейса V2T или командой `v2t.exe --download-model ID`.

### macOS

Готового установщика в релизе нет — сборка `.app`/`.dmg` из исходников описана в [BUILD.md](BUILD.md#macos): `cargo build --release` (Metal + CPU), `.app` с `Contents/MacOS/{v2t,bin/ffmpeg,models,config.json}`, иконка, ad-hoc подпись и `hdiutil create ... .dmg`.

## Сборка

- **Windows** — `build.bat`: собирает переносимый CUDA-kit из pip-пакетов NVIDIA в `tools\cuda13`, генерирует `cublas.lib`/`cublasLt.lib`, собирает release-сборку (CMake + Ninja + vcvars64) и копирует exe/DLL в корень. Нужны Rust (MSVC), VS Build Tools, CMake, Ninja, `libclang`. `make_installer.bat` собирает NSIS-установщик (мастер с выбором пути и компонентов/моделей).
- **Linux** — `cargo build --release` (CPU) или `cargo build --release --features vulkan` / `--features cuda` (GPU + CPU в одном бинарнике, выбор галочкой «Использовать GPU» в интерфейсе); нужны `build-essential`, `cmake`, `libssl-dev`, `libclang-dev`, `ffmpeg` и библиотеки X11/Wayland/OpenGL, для Vulkan — `vulkan-headers`, `libvulkan-dev`, `glslc`; установщик `.run` — `./make_installer_linux.sh --build` (Podman + Debian 13).
- **macOS** — `xcode-select --install`, `brew install cmake ffmpeg pkg-config`, затем `cargo build --release` (Metal включается автоматически в `Cargo.toml`); `.app`/`.dmg` и модели — в [BUILD.md](BUILD.md#macos).

Подробные пошаговые инструкции для всех трёх ОС — в [BUILD.md](BUILD.md).

`ffmpeg` приложение ищет в `PATH` или в `bin\ffmpeg.exe` (Windows) / `bin/ffmpeg` (Linux, macOS). Модели скачиваются в `models/` рядом с программой (при запуске из `target/release` — в корень проекта).

## CLI

```bash
./target/release/v2t --selftest "video.mp4" --model gigaam-v4-rnnt --language ru --formats txt,srt,vtt,json
./target/release/v2t --selftest "video.mp4" --model large-v3 --formats srt --cpu
```

Флаги: `--selftest FILE`, `--model ID`, `--language CODE`, `--formats txt,srt,vtt,json`, `--json-out FILE`, `--cpu`, `--verbose`, `--download-model ID`, `--check-updates`, `--update`, `--help`.

## Обновления

- При запуске (тихо, в фоне) и по кнопке **«Проверить обновления»** в верхней панели V2T запрашивает последний релиз на GitHub (`wellpopoff/V2T/releases`; при лимите GitHub API используется редирект `/releases/latest`).
- Если версия новее установленной, автопроверка показывает компактную плашку «Доступно обновление V2T X.Y.Z» с кнопками «Обновить», «Подробнее» и «×»; ручная проверка открывает компактное окно с установленной и новой версией, именем и размером установщика, краткой сводкой изменений (до трёх пунктов без сырого Markdown) и кнопками **«Обновить до X.Y.Z»**, «Позже», «Страница релиза».
- После подтверждения установщик скачивается с компактным окном прогресса (проценты, скачано/всего, скорость, оставшееся время, отмена), проверяется его SHA-256 (из digest релиза или ассета `.sha256`; проверка обязательна — без неё или при несовпадении загрузка отклоняется, а файл удаляется), затем применяется:
  - **Linux:** запускается новый `.run --yes --dir <папка установки>` (конфиг, логи, результаты и скачанные модели сохраняются), после чего новая версия запускается автоматически;
  - **Windows:** после закрытия приложения запускается тихий установщик NSIS `/S /D=<папка установки>` и V2T перезапускается; путь корректно экранируется (пробелы и спецсимволы), временный установщик удаляется после успешной установки;
  - **macOS:** скачанный образ/пакет открывается для установки; завершите установку и перезапустите приложение.
- Ошибки сети/обновления показываются в диалоге (при ручной проверке) или пишутся в журнал (при автопроверке).

## Настройки

Хранятся в `config.json` рядом с приложением:

| Поле | Описание | По умолчанию |
|---|---|---|
| `model` | ID модели | `gigaam-v4` |
| `language` | Код языка или `auto` | `auto` |
| `task` | `transcribe` / `translate` (Whisper) | `transcribe` |
| `formats` | `txt`, `srt`, `vtt`, `json` | `txt`, `srt` |
| `output_mode` | `beside` (рядом с файлом) / `folder` | `beside` |
| `output_dir` | Папка для результатов при `folder` | — |
| `vad` / `vad_threshold` | Фильтр тишины и порог VAD | `true` / `0.5` |
| `beam_size` | Beam search (Whisper) | `5` |
| `condition_on_previous_text` | Учитывать предыдущий текст (Whisper) | `false` |
| `initial_prompt` | Начальный промпт (Whisper) | — |
| `use_gpu` | Использовать GPU (CUDA/Metal/Vulkan) для Whisper | `true` |
| `flash_attn` | Flash Attention (Whisper) | `false` |
| `threads` | Потоки CPU (`0` = авто) | `0` |
| `gigaam_chunk_sec` | Максимальная длина фрагмента GigaAM, с (5–29) | `25` |
| `open_folder_after` | Открывать папку после готовности | `true` |
| `window_geometry` | Размер окна | `1080x860` |
| `theme` | Тема оформления: `dark` (тёмная), `light` (светлая), `system` (как в Windows; при неопределённой теме — тёмная) | `system` |

## Структура проекта

```
src/main.rs        точка входа, CLI (--selftest), логирование, иконка окна
src/ui.rs          интерфейс egui/eframe
src/worker.rs      фоновые потоки: скачивание, декодирование, транскрибация, экспорт
src/engine.rs      движок Whisper (whisper-rs, CUDA/Metal/Vulkan/CPU, VAD)
src/gigaam.rs      движок GigaAM (ONNX Runtime: CTC E2E, RNN-T v4 и Multilingual-v2, лог-мел, SentencePiece-декодер)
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

## Производительность

Ориентиры на RTX 5070 Ti (CUDA 13.5, `sm_120a`, 16 ГБ VRAM):
- Whisper `small-q5_1`: 30-секундный фрагмент — ~1.3 с (~23× realtime);
- GigaAM-v4 CTC: 30 с — ~1–2 с после загрузки модели (CPU);
- GigaAM-v4 RNN-T: 30 с — ~2.1 с после загрузки (CPU);
- GigaAM-v4 CTC: 150 с — ~7–9 с на CPU.

Скорость зависит от CPU/GPU, длины и качества аудио, выбранной модели и VAD.

## Решение проблем

- **«CUDA недоступна / используется CPU»** — проверьте драйвер NVIDIA и `nvidia-smi`; для сборки на Linux нужен CUDA Toolkit и `--features cuda`. Whisper также можно принудительно запустить на CPU (`--cpu` или снять галочку GPU в настройках).
- **«out of memory»** — выберите квантованную модель (`q5_0`, `medium`), закройте другие GPU-приложения или отключите GPU для Whisper.
- **Долго скачивается модель** — нужен доступ к `huggingface.co`; при блокировке включите VPN/прокси, загрузка продолжится с места обрыва (`.part`).
- **Не найден `ffmpeg`** — установите `ffmpeg` в `PATH` или положите исполняемый файл в `bin\ffmpeg.exe` (Windows) / `bin/ffmpeg` (Linux, macOS).
- **Установщик/антивирус ругается** — сборка без цифровой подписи; добавьте папку в исключения или соберите самостоятельно.
- **Не работает перетаскивание файлов на Wayland** — в `winit 0.30` drag-and-drop файлов реализован только для X11. Поэтому при наличии X11/XWayland (`DISPLAY`) V2T запускается через X11-бэкенд, и перетаскивание работает. На чистом Wayland без XWayland приложение остаётся на Wayland (drag-and-drop там недоступен); принудительно вернуться на Wayland можно переменной `V2T_FORCE_WAYLAND=1`.
- **Логи** — `logs/app.log` рядом с программой.

## Разработка с использованием ИИ

**Код, документация и скрипты сборки частично написаны с помощью
искусственного интеллекта** — ассистента OpenCode и больших языковых моделей —
под управлением, проверкой и редактурой автора проекта. ИИ-инструменты
использовались для черновиков кода, текстов, инструкций по сборке, разбора
ошибок и подготовки релизных материалов. Ответственность за итоговый код,
архитектурные решения, лицензирование и распространение несёт автор проекта;
ИИ не указан и не рассматривается как автор или правообладатель.

## Лицензия

Код V2T распространяется по лицензии [MIT](LICENSE). Сторонние компоненты (GigaAM, ONNX Runtime, whisper.cpp, FFmpeg, CUDA/cuBLAS, DirectML, VC++ Runtime, Rust-крейты) и их лицензии перечислены в [THIRD_PARTY_NOTICES.txt](THIRD_PARTY_NOTICES.txt).
