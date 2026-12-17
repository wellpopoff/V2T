//! V2T — портативная офлайн-расшифровка видео/аудио (Rust + whisper.cpp CUDA + GigaAM ONNX).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod audio;
mod config;
mod download;
mod engine;
mod gigaam;
mod gpu;
mod models;
mod paths;
mod subtitles;
mod ui;
mod update;
mod worker;
#[cfg(target_os = "linux")]
mod installer_gui;

use std::fs::OpenOptions;
use std::io::{IsTerminal, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

static VERBOSE: AtomicBool = AtomicBool::new(false);
static LOG_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

pub fn log_line(msg: &str) {
    let lock = LOG_LOCK.get_or_init(|| Mutex::new(()));
    let _guard = lock.lock();
    let path = paths::logs_dir().join("app.log");
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{msg}");
    }
    if VERBOSE.load(Ordering::Relaxed) {
        eprintln!("{msg}");
    }
}

/// В release-сборке у exe нет консоли; для CLI-режима подключаемся к консоли родителя.
#[cfg(all(windows, not(debug_assertions)))]
fn ensure_console() {
    use std::ffi::{c_void, OsStr};
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetStdHandle(n_std_handle: u32) -> *mut c_void;
        fn AttachConsole(dw_process_id: u32) -> i32;
        fn SetStdHandle(n_std_handle: u32, h_handle: *mut c_void) -> i32;
        fn CreateFileW(
            lp_file_name: *const u16,
            dw_desired_access: u32,
            dw_share_mode: u32,
            lp_security_attributes: *mut c_void,
            dw_creation_disposition: u32,
            dw_flags_and_attributes: u32,
            h_template_file: *mut c_void,
        ) -> *mut c_void;
    }

    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    unsafe {
        let out = GetStdHandle(STD_OUTPUT_HANDLE);
        if (out.is_null() || out as isize == -1) && AttachConsole(-1i32 as u32) != 0 {
            let name: Vec<u16> = OsStr::new("CONOUT$")
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let h = CreateFileW(
                name.as_ptr(),
                0xC000_0000,
                3,
                std::ptr::null_mut(),
                3,
                0,
                std::ptr::null_mut(),
            );
            if !h.is_null() && h as isize != -1 {
                SetStdHandle(STD_OUTPUT_HANDLE, h);
                SetStdHandle(STD_ERROR_HANDLE, h);
            }
        }
    }
}

#[cfg(not(all(windows, not(debug_assertions))))]
fn ensure_console() {}

fn parse_geometry(s: &str) -> Option<(f32, f32)> {
    let base = s.split('+').next().unwrap_or(s);
    let mut parts = base.split('x');
    let w: f32 = parts.next()?.parse().ok()?;
    let h: f32 = parts.next()?.parse().ok()?;
    if (300.0..=8000.0).contains(&w) && (300.0..=8000.0).contains(&h) {
        Some((w, h))
    } else {
        None
    }
}

fn print_usage() {
    println!(
        "V2T — офлайн-расшифровка видео и аудио\n\n\
         Использование:\n\
           v2t                           запустить графический интерфейс\n\
           v2t --selftest FILE [--model ID] [--language CODE] [--formats txt,srt]\n\
               [--json-out FILE] [--cpu] [--verbose]\n\
           v2t --download-model ID       скачать модель в models/ (--verbose для прогресса)\n\
           v2t --check-updates           проверить обновления на GitHub Releases\n\
           v2t --update                  скачать и установить доступное обновление\n"
    );
}

/// Скачивание модели по ID (используется установщиком и для проверки).
fn run_download_model(id: &str, verbose: bool) -> i32 {
    paths::ensure_dirs();
    let Some(spec) = models::find_model(id) else {
        eprintln!("Неизвестная модель: {id}");
        return 2;
    };
    if spec.is_available() {
        println!("Модель {} уже скачана.", spec.id);
        return 0;
    }
    println!(
        "Скачивание модели {} (~{:.2} ГБ)…",
        spec.id,
        spec.size_mb / 1024.0
    );
    let cancel = AtomicBool::new(false);
    let tty = std::io::stdout().is_terminal();
    let last = Mutex::new((Instant::now(), -1i32));
    let progress = |done: u64, total: u64| {
        if !verbose {
            return;
        }
        let frac = if total > 0 {
            (done as f64 / total as f64).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let pct = (frac * 100.0 * 10.0).round() as i32; // десятые доли процента
        let bucket = if tty { pct / 10 } else { pct / 50 }; // 1% в терминале, 5% в логе
        let Ok(mut state) = last.lock() else {
            return;
        };
        let now = Instant::now();
        let due = tty && now.duration_since(state.0) >= Duration::from_millis(400);
        if bucket == state.1 && !due {
            return;
        }
        if bucket <= state.1 && !due {
            return;
        }
        state.0 = now;
        state.1 = bucket;
        if tty {
            print!(
                "\r  модель: {:5.1}%  ({} / {})",
                frac * 100.0,
                download::human_size(done),
                download::human_size(total)
            );
        } else {
            println!(
                "  модель: {:5.1}%  ({} / {})",
                frac * 100.0,
                download::human_size(done),
                download::human_size(total)
            );
        }
        let _ = std::io::stdout().flush();
    };
    match download::download_model(&spec, &progress, &cancel) {
        Ok(()) => {
            if tty && verbose {
                println!();
            }
            println!("Готово: модель {} скачана.", spec.id);
            0
        }
        Err(e) => {
            if tty && verbose {
                println!();
            }
            eprintln!("Ошибка загрузки модели: {e}");
            1
        }
    }
}

fn run_selftest(
    file: &str,
    model_arg: Option<String>,
    language_arg: Option<String>,
    formats_arg: Option<String>,
    json_out: Option<String>,
    use_gpu: bool,
) -> i32 {
    let mut cfg = config::Config::load();
    if let Some(m) = model_arg {
        cfg.model = m;
    }
    if let Some(l) = language_arg {
        cfg.language = l;
    }
    if let Some(f) = formats_arg {
        cfg.formats = f
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
    }
    cfg.output_mode = "beside".into();
    cfg.use_gpu = use_gpu;
    cfg.flash_attn = false;

    let spec = match models::find_model(&cfg.model) {
        Some(s) => s,
        None => {
            eprintln!("Неизвестная модель: {}", cfg.model);
            return 1;
        }
    };

    if !spec.is_available() {
        println!("Скачивание модели {} (~{:.2} ГБ)…", spec.id, spec.size_mb / 1024.0);
        let cancel = AtomicBool::new(false);
        let progress = |done: u64, total: u64| {
            let frac = if total > 0 { done as f64 / total as f64 } else { 0.0 };
            print!(
                "\r  модель: {:5.1}%  ({} / {})",
                frac * 100.0,
                download::human_size(done),
                download::human_size(total)
            );
            let _ = std::io::stdout().flush();
        };
        if let Err(e) = download::download_model(&spec, &progress, &cancel) {
            println!();
            eprintln!("Ошибка загрузки модели: {e}");
            return 1;
        }
        println!();
    }

    println!("Декодирование: {file}");
    let cancel = AtomicBool::new(false);
    let (samples, duration) = match audio::decode_audio(file, &cancel) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    println!("Длительность: {} с", duration);

    let engine = engine::WhisperEngine::new();
    let log = |msg: &str| {
        println!("{msg}");
        log_line(msg);
    };
    println!("Транскрибация…");
    let started = Instant::now();
    let progress = Arc::new(|p: i32| {
        print!("\r  {:5.1}%", p as f64);
        let _ = std::io::stdout().flush();
    });
    let result = if spec.engine == models::EngineKind::GigaAm {
        gigaam::transcribe(
            &spec,
            &samples,
            duration,
            &cfg,
            Arc::new(AtomicBool::new(false)),
            progress,
            &log,
        )
    } else {
        engine.transcribe(
            &spec,
            &samples,
            duration,
            &cfg,
            Arc::new(AtomicBool::new(false)),
            progress,
            &log,
        )
    };
    let result = match result {
        Ok(r) => r,
        Err(e) => {
            println!();
            eprintln!("Ошибка транскрибации: {e}");
            return 1;
        }
    };
    println!();
    if result.cancelled {
        println!("Отменено.");
        return 1;
    }
    let outputs = match subtitles::write_all(file, &result, &cfg.formats, &cfg, &log) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("Ошибка сохранения: {e}");
            return 1;
        }
    };
    if let Some(json_path) = json_out {
        let payload = serde_json::json!({
            "outputs": outputs,
            "result": {
                "segments": result.segments.iter().map(|s| serde_json::json!({
                    "start": s.start, "end": s.end, "text": s.text
                })).collect::<Vec<_>>(),
                "language": result.language,
                "duration": result.duration,
                "elapsed": result.elapsed,
                "device": result.device,
                "compute_type": result.compute_type,
            }
        });
        if let Err(e) = std::fs::write(&json_path, serde_json::to_string_pretty(&payload).unwrap_or_default()) {
            eprintln!("Не удалось записать {json_path}: {e}");
        }
    }
    println!(
        "Готово. Сегментов: {}, время: {:.1} с",
        result.segments.len(),
        started.elapsed().as_secs_f64()
    );
    0
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    #[cfg(target_os = "linux")]
    {
        if args.get(1).map(|s| s.as_str()) == Some("--installer-gui") {
            if args.len() < 5 {
                eprintln!("Использование: v2t --installer-gui STAGE_DIR VERSION GLIBC_REQ [TARGET]");
                std::process::exit(2);
            }
            let code = installer_gui::run_gui(
                std::path::PathBuf::from(&args[2]),
                args[3].clone(),
                args[4].clone(),
                args.get(5).cloned(),
            );
            std::process::exit(code);
        }
        if args.get(1).map(|s| s.as_str()) == Some("--installer-apply") {
            if args.len() < 5 {
                eprintln!(
                    "Использование: v2t --installer-apply STAGE_DIR VERSION TARGET [MODEL_ID...]"
                );
                std::process::exit(2);
            }
            let models: Vec<String> = args[5..].to_vec();
            let code = installer_gui::run_cli(
                std::path::Path::new(&args[2]),
                &args[3],
                std::path::Path::new(&args[4]),
                &models,
            );
            std::process::exit(code);
        }
    }
    if args.len() > 1 {
        ensure_console();
    }
    let mut selftest: Option<String> = None;
    let mut download_model_arg: Option<String> = None;
    let mut check_updates_flag = false;
    let mut update_flag = false;
    let mut model_arg: Option<String> = None;
    let mut language_arg: Option<String> = None;
    let mut formats_arg: Option<String> = None;
    let mut json_out: Option<String> = None;
    let mut verbose = false;
    let mut use_gpu = true;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--selftest" => {
                i += 1;
                selftest = args.get(i).cloned();
                if selftest.is_none() {
                    eprintln!("Не указан файл для --selftest");
                    print_usage();
                    std::process::exit(2);
                }
            }
            "--model" => {
                i += 1;
                model_arg = args.get(i).cloned();
            }
            "--language" => {
                i += 1;
                language_arg = args.get(i).cloned();
            }
            "--formats" => {
                i += 1;
                formats_arg = args.get(i).cloned();
            }
            "--json-out" => {
                i += 1;
                json_out = args.get(i).cloned();
            }
            "--download-model" => {
                i += 1;
                download_model_arg = args.get(i).cloned();
                if download_model_arg.is_none() {
                    eprintln!("Не указан ID модели для --download-model");
                    print_usage();
                    std::process::exit(2);
                }
            }
            "--check-updates" => check_updates_flag = true,
            "--update" => update_flag = true,
            "--verbose" => verbose = true,
            "--cpu" => use_gpu = false,
            "--help" | "-h" => {
                print_usage();
                return;
            }
            other => {
                eprintln!("Неизвестный аргумент: {other}");
                print_usage();
                std::process::exit(2);
            }
        }
        i += 1;
    }

    VERBOSE.store(verbose, Ordering::Relaxed);
    paths::ensure_dirs();

    if let Some(id) = download_model_arg {
        std::process::exit(run_download_model(&id, verbose));
    }

    if check_updates_flag || update_flag {
        match update::check_latest() {
            Ok(outcome) => {
                println!("Текущая версия: {}", env!("CARGO_PKG_VERSION"));
                if let Some(info) = outcome.info {
                    if check_updates_flag {
                        println!(
                            "Доступно обновление: {} ({}, {:.1} МБ)",
                            info.version,
                            info.asset_name,
                            info.asset_size as f64 / (1024.0 * 1024.0)
                        );
                        std::process::exit(0);
                    }
                    println!("Скачивание обновления V2T {}…", info.version);
                    let cancel = AtomicBool::new(false);
                    let dest = std::env::temp_dir().join(&info.asset_name);
                    let progress = |done: u64, total: u64| {
                        if verbose {
                            let frac = if total > 0 {
                                done as f64 / total as f64
                            } else {
                                0.0
                            };
                            print!(
                                "\r  обновление: {:5.1}%  ({} / {})",
                                frac * 100.0,
                                download::human_size(done),
                                download::human_size(total)
                            );
                            let _ = std::io::stdout().flush();
                        }
                    };
                    if let Err(e) =
                        update::download_update_verified(&info, &dest, &progress, &cancel)
                    {
                        println!();
                        eprintln!("Ошибка загрузки обновления: {e}");
                        std::process::exit(1);
                    }
                    println!();
                    let log = |msg: &str| println!("{msg}");
                    match update::apply_update(&dest, &paths::base_dir(), &log) {
                        Ok(result) => {
                            let msg = match result {
                                update::ApplyResult::Restarted(m)
                                | update::ApplyResult::ExitForUpdate(m)
                                | update::ApplyResult::OpenedInstaller(m) => m,
                            };
                            println!("{msg}");
                            std::process::exit(0);
                        }
                        Err(e) => {
                            eprintln!("Ошибка установки обновления: {e}");
                            std::process::exit(1);
                        }
                    }
                } else if outcome.newer {
                    println!(
                        "Вышла версия V2T {}, но в релизе нет установщика для вашей платформы: {}",
                        outcome.latest_version, outcome.release_url
                    );
                    std::process::exit(0);
                } else if update::version_gt(env!("CARGO_PKG_VERSION"), &outcome.latest_version) {
                    println!(
                        "Установлена версия {} — новее последнего релиза на GitHub ({}).",
                        env!("CARGO_PKG_VERSION"),
                        outcome.latest_version
                    );
                    std::process::exit(0);
                } else {
                    println!(
                        "Установлена последняя версия (последний релиз: {}).",
                        outcome.latest_version
                    );
                    std::process::exit(0);
                }
            }
            Err(e) => {
                eprintln!("Ошибка проверки обновлений: {e}");
                std::process::exit(1);
            }
        }
    }

    if let Some(file) = selftest {
        let code = run_selftest(
            &file,
            model_arg,
            language_arg,
            formats_arg,
            json_out,
            use_gpu,
        );
        std::process::exit(code);
    }

    // Служебные каталоги и проверка ffmpeg выполняются в UI.
    let cfg = config::Config::load();
    let (w, h) = parse_geometry(&cfg.window_geometry).unwrap_or((860.0, 820.0));
    let icon = eframe::egui::IconData {
        rgba: include_bytes!("../assets/icon_128.rgba").to_vec(),
        width: 128,
        height: 128,
    };
    let mut options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("V2T — офлайн-расшифровка видео")
            .with_icon(std::sync::Arc::new(icon))
            .with_inner_size([w, h])
            .with_min_inner_size([940.0, 700.0]),
        centered: true,
        ..Default::default()
    };
    // winit 0.30 не поддерживает drag-and-drop файлов в Wayland-бэкенде.
    // Если доступен X11/XWayland (DISPLAY), запускаем окно через X11 — тогда
    // перетаскивание файлов работает; на чистом Wayland без XWayland остаётся Wayland.
    // Отключить принудительный X11 можно переменной V2T_FORCE_WAYLAND=1.
    #[cfg(target_os = "linux")]
    {
        let has_x11 = std::env::var_os("DISPLAY")
            .map(|v| !v.is_empty())
            .unwrap_or(false);
        let force_wayland = std::env::var_os("V2T_FORCE_WAYLAND")
            .map(|v| !v.is_empty())
            .unwrap_or(false);
        if has_x11 && !force_wayland {
            use winit::platform::x11::EventLoopBuilderExtX11;
            options.event_loop_builder = Some(Box::new(|builder| {
                builder.with_x11();
            }));
        }
    }
    let result = eframe::run_native(
        "V2T — офлайн-расшифровка видео",
        options,
        Box::new(|cc| {
            Ok(Box::new(ui::V2tApp::new(cc)) as Box<dyn eframe::App>)
        }),
    );
    if let Err(e) = result {
        eprintln!("Ошибка запуска интерфейса: {e}");
        std::process::exit(1);
    }
}
