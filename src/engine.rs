//! Движок транскрибации: whisper-rs (whisper.cpp, CUDA) с кэшированием модели.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperVadParams,
};

use crate::config::Config;
use crate::models::ModelSpec;

/// Аппаратный GPU-бэкенд whisper.cpp, скомпилированный в эту сборку.
/// Пустая строка — сборка только с CPU.
pub fn gpu_backend() -> &'static str {
    if cfg!(target_os = "windows") {
        "CUDA"
    } else if cfg!(target_os = "macos") {
        "Metal"
    } else if cfg!(feature = "cuda") {
        "CUDA"
    } else if cfg!(feature = "vulkan") {
        "Vulkan"
    } else {
        ""
    }
}

pub fn gpu_supported() -> bool {
    !gpu_backend().is_empty()
}

#[derive(Clone, Debug)]
pub struct Segment {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct TranscribeResult {
    pub segments: Vec<Segment>,
    pub language: Option<String>,
    pub language_probability: Option<f32>,
    pub duration: f64,
    pub elapsed: f64,
    pub cancelled: bool,
    pub device: String,
    pub compute_type: String,
}

struct LoadedModel {
    key: String,
    ctx: WhisperContext,
    device: String,
}

pub struct WhisperEngine {
    loaded: Mutex<Option<LoadedModel>>,
}

impl Default for WhisperEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl WhisperEngine {
    pub fn new() -> Self {
        Self {
            loaded: Mutex::new(None),
        }
    }

    fn ensure_loaded(
        &self,
        spec: &ModelSpec,
        use_gpu: bool,
        flash_attn: bool,
        log: &dyn Fn(&str),
    ) -> Result<String, String> {
        let model_path = spec
            .model_path()
            .ok_or_else(|| "У модели не найден файл модели".to_string())?;
        let key = format!("{}|{}|{}", model_path.display(), use_gpu, flash_attn);
        if let Ok(g) = self.loaded.lock() {
            if let Some(m) = g.as_ref() {
                if m.key == key {
                    return Ok(m.device.clone());
                }
            }
        }
        if !model_path.is_file() {
            return Err(format!(
                "Модель {} не скачана. Нажмите «Скачать» или запустите транскрибацию — она загрузится автоматически.",
                spec.id
            ));
        }
        let backend = gpu_backend();
        let want_gpu = use_gpu && gpu_supported();
        log(&format!(
            "Загрузка модели {} ({})…",
            spec.id,
            if want_gpu { backend } else { "CPU" }
        ));
        let started = Instant::now();
        let mut cparams = WhisperContextParameters::default();
        cparams.use_gpu(want_gpu);
        cparams.flash_attn(flash_attn);
        let (ctx, device) = match WhisperContext::new_with_params(&model_path, cparams) {
            Ok(ctx) => (
                ctx,
                if want_gpu { backend.to_string() } else { "CPU".to_string() },
            ),
            Err(e) if want_gpu => {
                log(&format!("Не удалось запустить GPU ({backend}): {e}"));
                log("Переключаюсь на CPU. Транскрибация будет медленной.");
                let mut cp = WhisperContextParameters::default();
                cp.use_gpu(false);
                cp.flash_attn(flash_attn);
                let ctx = WhisperContext::new_with_params(&model_path, cp)
                    .map_err(|e2| format!("Не удалось загрузить модель: {e2}"))?;
                (ctx, "CPU".to_string())
            }
            Err(e) => return Err(format!("Не удалось загрузить модель: {e}")),
        };
        log(&format!(
            "Модель загружена за {:.1} с ({}).",
            started.elapsed().as_secs_f64(),
            device
        ));
        if let Ok(mut g) = self.loaded.lock() {
            *g = Some(LoadedModel {
                key,
                ctx,
                device: device.clone(),
            });
        }
        Ok(device)
    }

    /// Запускает транскрибацию. Прогресс — проценты 0..=100 (общий по аудио).
    #[allow(clippy::too_many_arguments)]
    pub fn transcribe(
        &self,
        spec: &ModelSpec,
        samples: &[f32],
        duration: f64,
        cfg: &Config,
        cancel: Arc<AtomicBool>,
        progress: Arc<dyn Fn(i32) + Send + Sync>,
        log: &dyn Fn(&str),
    ) -> Result<TranscribeResult, String> {
        let device = self.ensure_loaded(spec, cfg.use_gpu, cfg.flash_attn, log)?;

        let language = cfg.language.trim();
        let lang_opt = if language.is_empty() || language == "auto" {
            None
        } else {
            Some(language)
        };

        let mut params = FullParams::new(SamplingStrategy::BeamSearch {
            beam_size: cfg.beam_size.max(1),
            patience: -1.0,
        });
        let threads = if cfg.threads > 0 {
            cfg.threads
        } else {
            std::thread::available_parallelism()
                .map(|n| n.get().saturating_sub(1).max(1))
                .unwrap_or(4) as i32
        };
        params.set_n_threads(threads);
        params.set_language(lang_opt);
        params.set_translate(cfg.task == "translate");
        params.set_no_context(!cfg.condition_on_previous_text);
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        if !cfg.initial_prompt.trim().is_empty() {
            params.set_initial_prompt(cfg.initial_prompt.trim());
        }

        if cfg.vad {
            let vad_path = spec.vad_path();
            if let Some(vp) = vad_path.to_str() {
                if vad_path.is_file() {
                    params.set_vad_model_path(Some(vp));
                    let mut vparams = WhisperVadParams::new();
                    vparams.set_threshold(cfg.vad_threshold.clamp(0.05, 0.95));
                    vparams.set_min_speech_duration(250);
                    vparams.set_min_silence_duration(500);
                    vparams.set_max_speech_duration(30.0);
                    vparams.set_speech_pad(30);
                    params.set_vad_params(vparams);
                    params.enable_vad(true);
                } else {
                    log("Модель VAD не найдена — транскрибация без фильтра тишины.");
                }
            }
        }

        let progress_cb = progress.clone();
        params.set_progress_callback_safe(move |p| {
            progress_cb(p);
        });
        // В whisper-rs 0.16 set_abort_callback_safe содержит UB (неверный тип user_data),
        // поэтому ставим C-callback напрямую с корректным указателем на AtomicBool.
        unsafe extern "C" fn abort_trampoline(user_data: *mut std::ffi::c_void) -> bool {
            let flag = &*(user_data as *const AtomicBool);
            flag.load(Ordering::Relaxed)
        }
        let cancel_ptr = Arc::as_ptr(&cancel) as *mut std::ffi::c_void;
        unsafe {
            params.set_abort_callback(Some(abort_trampoline));
            params.set_abort_callback_user_data(cancel_ptr);
        }

        let mut state = {
            let guard = self.loaded.lock().map_err(|_| "Модель занята")?;
            let m = guard.as_ref().ok_or("Модель не загружена")?;
            m.ctx.create_state().map_err(|e| format!("Состояние модели: {e}"))?
        };

        let started = Instant::now();
        let full_result = state.full(params, samples);
        let elapsed = started.elapsed().as_secs_f64();
        let was_cancelled = cancel.load(Ordering::Relaxed);

        if let Err(e) = full_result {
            if !was_cancelled {
                return Err(format!("Ошибка транскрибации: {e}"));
            }
        }

        let mut segments = Vec::new();
        for seg in state.as_iter() {
            let text = seg.to_str_lossy().unwrap_or_default().trim().to_string();
            if text.is_empty() {
                continue;
            }
            segments.push(Segment {
                start: seg.start_timestamp() as f64 / 100.0,
                end: seg.end_timestamp() as f64 / 100.0,
                text,
            });
        }
        let detected_lang = whisper_rs::get_lang_str(state.full_lang_id_from_state())
            .map(|s| s.to_string());

        let compute_type = spec
            .model_path()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
            .unwrap_or_default();

        Ok(TranscribeResult {
            segments,
            language: detected_lang.or_else(|| lang_opt.map(|s| s.to_string())),
            language_probability: None,
            duration,
            elapsed,
            cancelled: was_cancelled,
            device,
            compute_type,
        })
    }
}
