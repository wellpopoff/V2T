//! Настройки приложения (config.json рядом с программой).
use serde::{Deserialize, Serialize};

use crate::paths;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub model: String,
    pub language: String,
    pub task: String,
    pub vad: bool,
    pub vad_threshold: f32,
    pub beam_size: i32,
    pub condition_on_previous_text: bool,
    pub initial_prompt: String,
    pub use_gpu: bool,
    pub flash_attn: bool,
    /// Количество потоков CPU (0 = авто).
    pub threads: i32,
    /// Максимальная длина фрагмента для GigaAM, сек.
    pub gigaam_chunk_sec: i32,
    pub formats: Vec<String>,
    pub output_mode: String,
    pub output_dir: String,
    pub last_input_dir: String,
    pub open_folder_after: bool,
    pub window_geometry: String,
    /// Оформление: `dark`, `light` или `system`.
    pub theme: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            model: "gigaam-v4".into(),
            language: "auto".into(),
            task: "transcribe".into(),
            vad: true,
            vad_threshold: 0.5,
            beam_size: 5,
            condition_on_previous_text: false,
            initial_prompt: String::new(),
            use_gpu: true,
            flash_attn: false,
            threads: 0,
            gigaam_chunk_sec: 25,
            formats: vec!["txt".into(), "srt".into()],
            output_mode: "beside".into(),
            output_dir: String::new(),
            last_input_dir: String::new(),
            open_folder_after: true,
            window_geometry: "1080x860".into(),
            theme: "system".into(),
        }
    }
}

impl Config {
    pub fn load() -> Self {
        let mut cfg = Self::default();
        let path = paths::config_path();
        let Ok(text) = std::fs::read_to_string(&path) else {
            return cfg;
        };
        let text = text.trim_start_matches('\u{feff}');
        let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
            return cfg;
        };
        let Ok(mut parsed) = serde_json::from_value::<Config>(value) else {
            return cfg;
        };
        if parsed.model.is_empty() {
            parsed.model = cfg.model.clone();
        }
        if parsed.language.is_empty() {
            parsed.language = "auto".into();
        }
        if parsed.task != "translate" {
            parsed.task = "transcribe".into();
        }
        if parsed.formats.is_empty() {
            parsed.formats = cfg.formats.clone();
        }
        if parsed.beam_size < 1 {
            parsed.beam_size = 5;
        }
        parsed.beam_size = parsed.beam_size.clamp(1, 10);
        if parsed.output_mode != "folder" {
            parsed.output_mode = "beside".into();
        }
        if parsed.window_geometry.is_empty() {
            parsed.window_geometry = cfg.window_geometry.clone();
        }
        if !matches!(parsed.theme.as_str(), "dark" | "light" | "system") {
            parsed.theme = cfg.theme.clone();
        }
        if !parsed.vad_threshold.is_finite() {
            parsed.vad_threshold = 0.5;
        }
        parsed.vad_threshold = parsed.vad_threshold.clamp(0.05, 0.95);
        parsed.threads = parsed.threads.clamp(0, 64);
        parsed.gigaam_chunk_sec = parsed.gigaam_chunk_sec.clamp(5, 29);
        cfg = parsed;
        cfg
    }

    pub fn save(&self) {
        let path = paths::config_path();
        let tmp = path.with_extension("json.tmp");
        if let Ok(text) = serde_json::to_string_pretty(self) {
            if std::fs::write(&tmp, text).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    }
}
