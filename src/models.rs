//! Каталог моделей Whisper (GGML) и GigaAM (ONNX).
use crate::paths;

pub const HF_WHISPER_BASE: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main";
pub const HF_VAD_URL: &str =
    "https://huggingface.co/ggml-org/whisper-vad/resolve/main/ggml-silero-v5.1.2.bin";
pub const VAD_FILE: &str = "ggml-silero-v5.1.2.bin";
pub const HF_GIGAAM_V4: &str = "https://huggingface.co/ai-babai/gigaam-v4-onnx/resolve/v0.3.1";
pub const HF_GIGAAM_MULTI: &str =
    "https://huggingface.co/ai-babai/gigaam-multilingual-v2-onnx/resolve/v0.3.1";

#[derive(Clone, Debug)]
pub struct RemoteFile {
    pub url: String,
    /// Путь файла относительно `models/`.
    pub local: String,
    pub size_mb: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineKind {
    Whisper,
    GigaAm,
}

#[derive(Clone, Debug)]
pub struct ModelSpec {
    pub id: String,
    pub label: String,
    pub description: &'static str,
    pub engine: EngineKind,
    pub files: Vec<RemoteFile>,
    pub size_mb: f64,
    /// Допустимые коды языков (первый — "auto").
    pub languages: &'static [&'static str],
    pub supports_translate: bool,
}

pub fn whisper_file(file: &str, size_mb: f64) -> RemoteFile {
    RemoteFile {
        url: format!("{HF_WHISPER_BASE}/{file}"),
        local: file.to_string(),
        size_mb,
    }
}

pub fn vad_file() -> RemoteFile {
    RemoteFile {
        url: HF_VAD_URL.to_string(),
        local: VAD_FILE.to_string(),
        size_mb: 0.8,
    }
}

fn giga_file(base: &str, remote: &str, local: &str, size_mb: f64) -> RemoteFile {
    RemoteFile {
        url: format!("{base}/{remote}"),
        local: local.to_string(),
        size_mb,
    }
}

pub fn models() -> Vec<ModelSpec> {
    let whisper_langs: &[&str] = &[
        "auto", "ru", "en", "uk", "de", "fr", "es", "it", "pt", "pl", "tr", "zh", "ja", "ko",
        "ar", "hi",
    ];
    let multi_langs: &[&str] = &[
        "auto", "ru", "en", "kk", "ky", "uz", "be", "fr", "es", "ba", "ka", "hy", "ro", "tk",
        "az", "tg", "de", "it", "nl", "pl", "pt", "tt",
    ];
    let mut list = Vec::new();

    // GigaAM-v4 CTC E2E (RU/EN) — быстрый CTC-движок
    list.push(ModelSpec {
        id: "gigaam-v4".into(),
        label: "GigaAM-v4 CTC (RU/EN) — 0,23 ГБ, быстро".into(),
        description: "GigaAM-v4 CTC E2E · ONNX Runtime · CPU · русский/английский · пунктуация",
        engine: EngineKind::GigaAm,
        files: vec![
            giga_file(HF_GIGAAM_V4, "ctc-e2e/model.int8.onnx", "gigaam-v4/ctc-e2e/model.int8.onnx", 230.9),
            giga_file(HF_GIGAAM_V4, "ctc-e2e/preprocessor.onnx", "gigaam-v4/ctc-e2e/preprocessor.onnx", 0.4),
            giga_file(HF_GIGAAM_V4, "ctc-e2e/tokens.txt", "gigaam-v4/ctc-e2e/tokens.txt", 0.01),
            giga_file(HF_GIGAAM_V4, "ctc-e2e/LICENSE", "gigaam-v4/LICENSE", 0.01),
        ],
        size_mb: 231.4,
        languages: &["auto", "ru", "en"],
        supports_translate: false,
    });

    // GigaAM-v4 RNN-T (RU/EN) — лучшее качество и форматирование
    list.push(ModelSpec {
        id: "gigaam-v4-rnnt".into(),
        label: "GigaAM-v4 RNN-T (RU/EN) — 0,24 ГБ, качество".into(),
        description: "GigaAM-v4 RNN-T · ONNX Runtime · CPU · русский/английский · пунктуация и заглавные",
        engine: EngineKind::GigaAm,
        files: vec![
            giga_file(HF_GIGAAM_V4, "rnnt/v4_rnnt_encoder.int8.onnx", "gigaam-v4-rnnt/v4_rnnt_encoder.int8.onnx", 231.3),
            giga_file(HF_GIGAAM_V4, "rnnt/v4_rnnt_advance.onnx", "gigaam-v4-rnnt/v4_rnnt_advance.onnx", 12.16),
            giga_file(HF_GIGAAM_V4, "rnnt/v4_rnnt_e2e_tokenizer.model", "gigaam-v4-rnnt/v4_rnnt_e2e_tokenizer.model", 0.014),
            giga_file(HF_GIGAAM_V4, "rnnt/manifest.json", "gigaam-v4-rnnt/manifest.json", 0.0025),
            giga_file(HF_GIGAAM_V4, "rnnt/LICENSE", "gigaam-v4-rnnt/LICENSE", 0.001),
        ],
        size_mb: 243.5,
        languages: &["auto", "ru", "en"],
        supports_translate: false,
    });

    // GigaAM Multilingual-v2 RNN-T — 21 язык
    list.push(ModelSpec {
        id: "gigaam-multilingual-v2".into(),
        label: "GigaAM Multilingual-v2 — 0,78 ГБ, 21 язык".into(),
        description: "GigaAM Multilingual-v2 RNN-T · ONNX Runtime · CPU · 21 язык (RU, EN, KZ, UZ и др.)",
        engine: EngineKind::GigaAm,
        files: vec![
            giga_file(
                HF_GIGAAM_MULTI,
                "multilingual_v2_rnnt_encoder.int8.onnx",
                "gigaam-multilingual-v2/multilingual_v2_rnnt_encoder.int8.onnx",
                751.3,
            ),
            giga_file(
                HF_GIGAAM_MULTI,
                "multilingual_v2_rnnt_advance.onnx",
                "gigaam-multilingual-v2/multilingual_v2_rnnt_advance.onnx",
                21.94,
            ),
            giga_file(
                HF_GIGAAM_MULTI,
                "multilingual_v2_rnnt_e2e_tokenizer.model",
                "gigaam-multilingual-v2/multilingual_v2_rnnt_e2e_tokenizer.model",
                0.054,
            ),
            giga_file(
                HF_GIGAAM_MULTI,
                "manifest.json",
                "gigaam-multilingual-v2/manifest.json",
                0.0027,
            ),
            giga_file(
                HF_GIGAAM_MULTI,
                "config.json",
                "gigaam-multilingual-v2/config.json",
                0.0036,
            ),
            giga_file(HF_GIGAAM_MULTI, "LICENSE", "gigaam-multilingual-v2/LICENSE", 0.001),
        ],
        size_mb: 773.5,
        languages: multi_langs,
        supports_translate: false,
    });

    let items: &[(&str, &str, &str, f64)] = &[
        ("large-v3", "large-v3 — 2,9 ГБ, максимальное качество", "ggml-large-v3.bin", 2951.7),
        ("large-v3-turbo", "large-v3-turbo — 1,5 ГБ, быстро + качество", "ggml-large-v3-turbo.bin", 1549.3),
        ("large-v3-turbo-q8_0", "large-v3-turbo q8_0 — 0,8 ГБ, быстрый, почти без потерь", "ggml-large-v3-turbo-q8_0.bin", 833.7),
        ("large-v3-turbo-q5_0", "large-v3-turbo q5_0 — 0,55 ГБ, самый быстрый из large", "ggml-large-v3-turbo-q5_0.bin", 547.4),
        ("large-v3-q5_0", "large-v3 q5_0 — 1,0 ГБ, квантованный large", "ggml-large-v3-q5_0.bin", 1031.1),
        ("medium", "medium — 1,4 ГБ, хорошее качество", "ggml-medium.bin", 1462.7),
        ("small", "small — 0,45 ГБ, быстро", "ggml-small.bin", 465.0),
        ("small-q5_1", "small q5_1 — 0,18 ГБ, компактный и быстрый", "ggml-small-q5_1.bin", 181.3),
        ("base", "base — 0,14 ГБ, черновик", "ggml-base.bin", 141.1),
        ("tiny", "tiny — 0,07 ГБ, очень быстро, черновик", "ggml-tiny.bin", 74.1),
    ];
    for (id, label, file, mb) in items {
        list.push(ModelSpec {
            id: (*id).to_string(),
            label: (*label).to_string(),
            description: "Whisper · whisper.cpp · CUDA/CPU · перевод на английский · VAD",
            engine: EngineKind::Whisper,
            files: vec![whisper_file(file, *mb), vad_file()],
            size_mb: mb + 0.8,
            languages: whisper_langs,
            supports_translate: true,
        });
    }
    list
}

pub fn find_model(id: &str) -> Option<ModelSpec> {
    models().into_iter().find(|m| m.id == id)
}

pub fn models_root() -> std::path::PathBuf {
    paths::models_dir()
}

impl ModelSpec {
    pub fn local_path(&self, file: &RemoteFile) -> std::path::PathBuf {
        paths::models_dir().join(&file.local)
    }

    pub fn missing_files(&self) -> Vec<RemoteFile> {
        self.files
            .iter()
            .filter(|f| {
                let p = self.local_path(f);
                !(p.is_file() && p.metadata().map(|m| m.len() > 0).unwrap_or(false))
            })
            .cloned()
            .collect()
    }

    pub fn is_available(&self) -> bool {
        self.missing_files().is_empty()
    }

    pub fn model_path(&self) -> Option<std::path::PathBuf> {
        self.files
            .iter()
            .find(|f| f.local.starts_with("ggml-") && f.local != VAD_FILE)
            .map(|f| self.local_path(f))
    }

    /// Путь к файлу модели, имя которого заканчивается на `suffix`.
    pub fn file_ending(&self, suffix: &str) -> Option<std::path::PathBuf> {
        self.files
            .iter()
            .find(|f| f.local.ends_with(suffix))
            .map(|f| self.local_path(f))
    }

    pub fn vad_path(&self) -> std::path::PathBuf {
        paths::models_dir().join(VAD_FILE)
    }

    pub fn is_rnnt(&self) -> bool {
        self.id.contains("rnnt") || self.id.contains("multilingual")
    }

    pub fn is_multilingual(&self) -> bool {
        self.id.contains("multilingual")
    }
}
