//! Фоновые задачи: скачивание модели, декодирование, транскрибация, экспорт.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc::Sender, Arc, Mutex};
use std::time::Instant;

use crate::audio;
use crate::config::Config;
use crate::download;
use crate::engine::{Segment, WhisperEngine};
use crate::models::ModelSpec;
use crate::subtitles;

#[derive(Clone)]
pub struct DonePayload {
    pub outputs: Vec<String>,
    pub segments: Vec<Segment>,
    pub duration: f64,
    pub elapsed: f64,
    pub speed: f64,
    pub language: Option<String>,
    pub device: String,
}

pub enum Event {
    Log(String),
    Stage(String),
    Detail(String),
    Progress(Option<f32>),
    Gpu(Option<crate::gpu::GpuInfo>),
    FileInfo(String, audio::FileInfo),
    Done(DonePayload),
    Error(String),
    Cancelled,
    ModelDone(String),
    ModelError(String),
    UpdateChecked(crate::update::CheckOutcome, bool),
    UpdateCheckFailed(String, bool),
    UpdateProgress {
        stage: Option<String>,
        detail: Option<String>,
        progress: Option<f32>,
        done: Option<u64>,
        total: Option<u64>,
    },
    UpdateDone {
        message: String,
        close: bool,
    },
    UpdateError(String),
}

fn send(tx: &Sender<Event>, ctx: &eframe::egui::Context, ev: Event) {
    let _ = tx.send(ev);
    ctx.request_repaint();
}

pub fn spawn_gpu_detect(tx: Sender<Event>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || {
        let info = crate::gpu::nvidia_info();
        send(&tx, &ctx, Event::Gpu(info));
    });
}

pub fn spawn_update_check(tx: Sender<Event>, ctx: eframe::egui::Context, manual: bool) {
    std::thread::spawn(move || match crate::update::check_latest() {
        Ok(outcome) => send(&tx, &ctx, Event::UpdateChecked(outcome, manual)),
        Err(e) => send(&tx, &ctx, Event::UpdateCheckFailed(e, manual)),
    });
}

pub fn spawn_update_install(
    tx: Sender<Event>,
    ctx: eframe::egui::Context,
    info: crate::update::UpdateInfo,
    base_dir: std::path::PathBuf,
    cancel: Arc<AtomicBool>,
) {
    std::thread::spawn(move || {
        send(
            &tx,
            &ctx,
            Event::UpdateProgress {
                stage: Some("Скачивание обновления…".into()),
                detail: None,
                progress: Some(0.0),
                done: None,
                total: None,
            },
        );
        send(
            &tx,
            &ctx,
            Event::Log(format!(
                "Скачивание обновления V2T {} ({})…",
                info.version,
                info.asset_name
            )),
        );
        let dest = std::env::temp_dir().join(&info.asset_name);
        let progress = |done: u64, total: u64| {
            let frac = if total > 0 {
                (done as f64 / total as f64).clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
            let _ = tx.send(Event::UpdateProgress {
                stage: None,
                detail: Some(format!(
                    "{} / {}",
                    download::human_size(done),
                    download::human_size(total)
                )),
                progress: Some(frac * 0.8),
                done: Some(done),
                total: Some(total),
            });
            ctx.request_repaint();
        };
        if let Err(e) = crate::update::download_update_verified(&info, &dest, &progress, &cancel) {
            if cancel.load(Ordering::Relaxed) || e == "Отменено" {
                send(
                    &tx,
                    &ctx,
                    Event::UpdateError("Загрузка обновления отменена.".into()),
                );
            } else {
                send(&tx, &ctx, Event::UpdateError(e));
            }
            return;
        }
        if cancel.load(Ordering::Relaxed) {
            send(
                &tx,
                &ctx,
                Event::UpdateError("Загрузка обновления отменена.".into()),
            );
            return;
        }
        send(
            &tx,
            &ctx,
            Event::Log(format!(
                "SHA-256 обновления V2T {} проверен.",
                info.version
            )),
        );
        send(
            &tx,
            &ctx,
            Event::UpdateProgress {
                stage: Some("Установка обновления…".into()),
                detail: None,
                progress: Some(0.85),
                done: None,
                total: None,
            },
        );
        ctx.request_repaint();
        let log = |msg: &str| send(&tx, &ctx, Event::Log(msg.to_string()));
        match crate::update::apply_update(&dest, &base_dir, &log) {
            Ok(result) => {
                let (message, close) = match result {
                    crate::update::ApplyResult::Restarted(m) => (m, true),
                    crate::update::ApplyResult::ExitForUpdate(m) => (m, true),
                    crate::update::ApplyResult::OpenedInstaller(m) => (m, false),
                };
                send(
                    &tx,
                    &ctx,
                    Event::UpdateProgress {
                        stage: Some("Готово".into()),
                        detail: None,
                        progress: Some(1.0),
                        done: None,
                        total: None,
                    },
                );
                send(&tx, &ctx, Event::UpdateDone { message, close });
            }
            Err(e) => send(&tx, &ctx, Event::UpdateError(e)),
        }
    });
}

pub fn spawn_probe(tx: Sender<Event>, ctx: eframe::egui::Context, path: String) {
    std::thread::spawn(move || {
        let info = audio::probe(&path);
        send(&tx, &ctx, Event::FileInfo(path, info));
    });
}

pub fn spawn_download_model(
    tx: Sender<Event>,
    ctx: eframe::egui::Context,
    spec: ModelSpec,
    cancel: Arc<AtomicBool>,
) {
    std::thread::spawn(move || {
        send(
            &tx,
            &ctx,
            Event::Stage(format!("Скачивание модели {}…", spec.id)),
        );
        send(&tx, &ctx, Event::Progress(Some(0.0)));
        let progress = |done: u64, total: u64| {
            let frac = if total > 0 {
                (done as f64 / total as f64).clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
            let _ = tx.send(Event::Progress(Some(frac)));
            let _ = tx.send(Event::Detail(format!(
                "{} / {}",
                download::human_size(done),
                download::human_size(total)
            )));
            ctx.request_repaint();
        };
        match download::download_model(&spec, &progress, &cancel) {
            Ok(()) => {
                send(
                    &tx,
                    &ctx,
                    Event::Log(format!("Модель {} готова.", spec.id)),
                );
                send(&tx, &ctx, Event::ModelDone(spec.id));
            }
            Err(e) => {
                if cancel.load(Ordering::Relaxed) || e == "Отменено" {
                    send(&tx, &ctx, Event::Cancelled);
                } else {
                    send(&tx, &ctx, Event::ModelError(e));
                }
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_transcribe(
    tx: Sender<Event>,
    ctx: eframe::egui::Context,
    engine: Arc<Mutex<WhisperEngine>>,
    spec: ModelSpec,
    cfg: Config,
    src: String,
    formats: Vec<String>,
    cancel: Arc<AtomicBool>,
) {
    std::thread::spawn(move || {
        let started = Instant::now();
        let log = |msg: &str| send(&tx, &ctx, Event::Log(msg.to_string()));

        // 1. Модель
        if !spec.is_available() {
            send(
                &tx,
                &ctx,
                Event::Stage(format!("Скачивание модели {}…", spec.id)),
            );
            send(&tx, &ctx, Event::Progress(Some(0.0)));
            log(&format!(
                "Скачивание модели {} (~{:.1} ГБ)…",
                spec.id, spec.size_mb / 1024.0
            ));
            let progress = |done: u64, total: u64| {
                let frac = if total > 0 {
                    (done as f64 / total as f64).clamp(0.0, 1.0) as f32
                } else {
                    0.0
                };
                let _ = tx.send(Event::Progress(Some(frac * 0.30)));
                let _ = tx.send(Event::Detail(format!(
                    "{} / {}",
                    download::human_size(done),
                    download::human_size(total)
                )));
                ctx.request_repaint();
            };
            if let Err(e) = download::download_model(&spec, &progress, &cancel) {
                if cancel.load(Ordering::Relaxed) || e == "Отменено" {
                    send(&tx, &ctx, Event::Cancelled);
                } else {
                    send(&tx, &ctx, Event::Error(e));
                }
                return;
            }
            log("Модель скачана");
        }
        if cancel.load(Ordering::Relaxed) {
            send(&tx, &ctx, Event::Cancelled);
            return;
        }

        // 2. Загрузка модели и декодирование
        send(&tx, &ctx, Event::Stage("Декодирование аудио…".into()));
        send(&tx, &ctx, Event::Detail(String::new()));
        send(&tx, &ctx, Event::Progress(Some(0.31)));

        let (samples, duration) = match audio::decode_audio(&src, &cancel) {
            Ok(v) => v,
            Err(e) => {
                if cancel.load(Ordering::Relaxed) || e == "Отменено" {
                    send(&tx, &ctx, Event::Cancelled);
                } else {
                    send(&tx, &ctx, Event::Error(e));
                }
                return;
            }
        };
        log(&format!(
            "Длительность: {}",
            audio::format_duration(duration)
        ));
        if cancel.load(Ordering::Relaxed) {
            send(&tx, &ctx, Event::Cancelled);
            return;
        }

        send(&tx, &ctx, Event::Stage("Загрузка модели…".into()));
        send(&tx, &ctx, Event::Progress(Some(0.36)));

        send(&tx, &ctx, Event::Progress(Some(0.42)));
        send(&tx, &ctx, Event::Stage("Транскрибация…".into()));

        let progress_tx = tx.clone();
        let progress_ctx = ctx.clone();
        let progress_start = Instant::now();
        let progress_cb = Arc::new(move |p: i32| {
            let frac = (p as f32 / 100.0).clamp(0.0, 1.0);
            let elapsed = progress_start.elapsed().as_secs_f64().max(0.001);
            let _ = progress_tx.send(Event::Progress(Some(0.42 + 0.56 * frac)));
            let done_secs = duration * frac as f64;
            let mut parts = vec![format!(
                "{} / {}",
                audio::format_duration(done_secs),
                audio::format_duration(duration)
            )];
            if frac > 0.01 && elapsed > 0.2 {
                let speed = done_secs / elapsed;
                if speed > 0.01 {
                    let eta = (duration - done_secs) / speed;
                    parts.push(format!("осталось ~{}", audio::format_duration(eta)));
                    parts.push(format!("{speed:.1}× realtime"));
                }
            }
            let _ = progress_tx.send(Event::Detail(parts.join(" · ")));
            progress_ctx.request_repaint();
        });

        let result = if spec.engine == crate::models::EngineKind::GigaAm {
            crate::gigaam::transcribe(
                &spec,
                &samples,
                duration,
                &cfg,
                cancel.clone(),
                progress_cb,
                &log,
            )
        } else {
            let engine = match engine.lock() {
                Ok(g) => g,
                Err(_) => {
                    send(&tx, &ctx, Event::Error("Движок недоступен".into()));
                    return;
                }
            };
            let r = engine.transcribe(
                &spec,
                &samples,
                duration,
                &cfg,
                cancel.clone(),
                progress_cb,
                &log,
            );
            drop(engine);
            r
        };
        let result = match result {
            Ok(r) => r,
            Err(e) => {
                if cancel.load(Ordering::Relaxed) {
                    send(&tx, &ctx, Event::Cancelled);
                } else {
                    send(&tx, &ctx, Event::Error(e));
                }
                return;
            }
        };
        drop(samples);

        if result.cancelled || cancel.load(Ordering::Relaxed) {
            send(&tx, &ctx, Event::Cancelled);
            return;
        }

        // 3. Сохранение
        send(&tx, &ctx, Event::Stage("Сохранение файлов…".into()));
        send(&tx, &ctx, Event::Progress(Some(0.99)));
        let outputs = match subtitles::write_all(&src, &result, &formats, &cfg, &log) {
            Ok(o) => o,
            Err(e) => {
                send(&tx, &ctx, Event::Error(e));
                return;
            }
        };
        let speed = if result.elapsed > 0.0 {
            duration / result.elapsed
        } else {
            0.0
        };
        send(
            &tx,
            &ctx,
            Event::Done(DonePayload {
                outputs,
                segments: result.segments,
                duration,
                elapsed: started.elapsed().as_secs_f64(),
                speed,
                language: result.language,
                device: result.device,
            }),
        );
    });
}


