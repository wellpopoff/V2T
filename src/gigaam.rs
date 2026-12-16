//! GigaAM (Сбер): CTC E2E и RNN-T (v4 RU/EN, Multilingual-v2 21 язык) через ONNX Runtime (CPU).
//! Модели: https://huggingface.co/ai-babai/gigaam-v4-onnx и gigaam-multilingual-v2-onnx (MIT).
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use ort::environment::Environment;
use ort::session::Session;
use ort::value::Tensor;
use rustfft::num_complex::Complex32;
use rustfft::FftPlanner;

use crate::audio::SAMPLE_RATE;
use crate::config::Config;
use crate::engine::{Segment, TranscribeResult};
use crate::models::ModelSpec;
use crate::paths;

const MIN_SAMPLES: usize = 320; // 20 мс

static ORT_ENV: OnceLock<Result<Environment, String>> = OnceLock::new();
static MEL_CONSTANTS: OnceLock<(Vec<f32>, Vec<f32>)> = OnceLock::new();

fn ort_env() -> Result<&'static Environment, String> {
    let res = ORT_ENV.get_or_init(|| {
        ort::init()
            .with_name("v2t")
            .build()
            .map_err(|e| format!("ONNX Runtime: {e}"))
    });
    match res {
        Ok(env) => Ok(env),
        Err(e) => Err(e.clone()),
    }
}

fn cpu_threads(cfg_threads: i32) -> usize {
    if cfg_threads > 0 {
        cfg_threads as usize
    } else {
        std::thread::available_parallelism()
            .map(|n| n.get().clamp(2, 4))
            .unwrap_or(3)
    }
}

fn build_session(env: &Environment, path: &std::path::Path, threads: usize) -> Result<Session, String> {
    let mut builder = Session::builder(env)
        .map_err(|e| format!("ONNX Runtime: {e}"))?
        .with_intra_threads(threads)
        .map_err(|e| format!("ONNX Runtime: {e}"))?;
    builder
        .commit_from_file(path)
        .map_err(|e| format!("Не удалось загрузить {}: {e}", path.display()))
}

// ---------------------------------------------------------------- общие утилиты

fn is_punct_end(s: &str) -> bool {
    matches!(s.trim_end().chars().last(), Some('.' | '!' | '?' | '…'))
}

/// Разбивает длинное аудио на фрагменты <= `max_sec` секунд, по возможности по паузам.
fn split_chunks(samples: &[f32], max_sec: i32) -> Vec<(usize, usize)> {
    let max_sec = max_sec.clamp(5, 29) as usize;
    let max_len = max_sec * SAMPLE_RATE;
    let sr = SAMPLE_RATE;
    let frame = sr / 50; // 20 мс
    let mut chunks = Vec::new();
    let mut start = 0usize;
    let total = samples.len();
    while start < total {
        let mut end = (start + max_len).min(total);
        if end < total {
            let search_len = 4 * sr;
            let search_start = end
                .saturating_sub(search_len)
                .max(start + 5 * sr)
                .min(end);
            if search_start < end {
                let mut best_pos = end;
                let mut best_energy = f64::MAX;
                let mut pos = search_start;
                while pos + frame <= end {
                    let mut sum = 0.0f64;
                    for &s in &samples[pos..pos + frame] {
                        sum += (s as f64) * (s as f64);
                    }
                    let energy = sum / frame as f64;
                    if energy < best_energy {
                        best_energy = energy;
                        best_pos = pos + frame / 2;
                    }
                    pos += frame;
                }
                if best_energy < 0.001 {
                    end = best_pos;
                }
            }
        }
        if end - start >= MIN_SAMPLES {
            chunks.push((start, end));
        }
        start = end.max(start + 1);
    }
    chunks
}

fn is_silent_chunk(chunk: &[f32]) -> bool {
    let mut peak = 0.0f32;
    for &s in chunk {
        let a = s.abs();
        if a > peak {
            peak = a;
        }
    }
    peak < 0.0015
}

/// Делит текст на предложения и распределяет время пропорционально длине.
fn text_to_segments(text: &str, chunk_start: f64, chunk_end: f64) -> Vec<Segment> {
    let text = text.trim();
    if text.is_empty() {
        return Vec::new();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut pieces: Vec<String> = Vec::new();
    let mut cur = String::new();
    // Позиция последнего пробела в символах (не в байтах UTF-8).
    let mut last_space_len = 0usize;
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        cur.push(ch);
        let cur_len = cur.chars().count();
        if ch == ' ' {
            last_space_len = cur_len;
        }
        let next_is_boundary = i + 1 >= chars.len() || chars[i + 1].is_whitespace();
        let next_is_upper_or_end = i + 1 >= chars.len()
            || chars[i + 1].is_whitespace()
            || chars[i + 1].is_uppercase();
        if matches!(ch, '.' | '!' | '?' | '…') && next_is_boundary && cur_len >= 12 && next_is_upper_or_end {
            pieces.push(cur.trim().to_string());
            cur.clear();
            last_space_len = 0;
        } else if cur_len >= 220 {
            if last_space_len > 40 {
                let tail: String = cur.chars().skip(last_space_len).collect();
                let head: String = cur.chars().take(last_space_len).collect();
                pieces.push(head.trim().to_string());
                cur = tail;
                last_space_len = 0;
            } else {
                pieces.push(cur.trim().to_string());
                cur.clear();
                last_space_len = 0;
            }
        }
        i += 1;
    }
    if !cur.trim().is_empty() {
        pieces.push(cur.trim().to_string());
    }
    pieces.retain(|p| !p.is_empty());
    if pieces.is_empty() {
        return Vec::new();
    }
    let weights: Vec<usize> = pieces
        .iter()
        .map(|p| p.chars().filter(|c| !c.is_whitespace()).count().max(1))
        .collect();
    let total_w: usize = weights.iter().sum::<usize>().max(1);
    let dur = (chunk_end - chunk_start).max(0.1);
    let mut t = chunk_start;
    let mut segs = Vec::with_capacity(pieces.len());
    for (idx, p) in pieces.iter().enumerate() {
        let mut end = if idx + 1 == pieces.len() {
            chunk_end
        } else {
            t + dur * (weights[idx] as f64 / total_w as f64)
        };
        if end <= t {
            end = (t + 0.05).min(chunk_end);
        }
        segs.push(Segment {
            start: t,
            end: end.max(t + 0.01),
            text: p.clone(),
        });
        t = end;
    }
    segs
}

// ---------------------------------------------------------------- лог-мел для RNN-T

#[allow(clippy::chunks_exact_to_as_chunks)]
fn mel_constants() -> &'static (Vec<f32>, Vec<f32>) {
    MEL_CONSTANTS.get_or_init(|| {
        let win_bytes = include_bytes!("../assets/gigaam_mel_window.bin");
        let fb_bytes = include_bytes!("../assets/gigaam_mel_filterbank.bin");
        let win: Vec<f32> = win_bytes
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        let fb: Vec<f32> = fb_bytes
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        (win, fb)
    })
}

/// 64-канальный лог-мел (GigaAM): выход [1, 64, frames] в row-major.
fn compute_mel(samples: &[f32]) -> Vec<f32> {
    let (window, fb) = mel_constants();
    let n_fft = 320usize;
    let hop = 160usize;
    let win_len = window.len().min(n_fft);
    let fb_bins = (n_fft / 2 + 1).min(fb.len() / 64); // 161
    let n_mels = 64usize;
    let frames = if samples.len() >= win_len {
        (samples.len() - win_len) / hop + 1
    } else {
        1
    };
    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(n_fft);
    let mut buf: Vec<Complex32> = vec![Complex32::new(0.0, 0.0); n_fft];
    let mut power = vec![0.0f32; fb_bins];
    let mut out = vec![0.0f32; n_mels * frames];
    for f in 0..frames {
        let start = f * hop;
        buf.fill(Complex32::new(0.0, 0.0));
        for i in 0..win_len {
            let s = samples.get(start + i).copied().unwrap_or(0.0);
            buf[i] = Complex32::new(s * window[i], 0.0);
        }
        fft.process(&mut buf);
        for i in 0..fb_bins {
            power[i] = buf[i].norm_sqr();
        }
        for c in 0..n_mels {
            let mut sum = 0.0f32;
            for i in 0..fb_bins {
                sum += power[i] * fb[i * 64 + c];
            }
            out[c * frames + f] = sum.clamp(1e-9, 1e9).ln();
        }
    }
    out
}

// ---------------------------------------------------------------- SentencePiece (минимальный декодер)

struct SpTokenizer {
    /// (piece, type): type 1=normal, 2=unknown, 3=control, 4=user_defined, 5=unused, 6=byte
    pieces: Vec<(String, u32)>,
}

fn read_varint(data: &[u8], pos: &mut usize) -> Option<u64> {
    let mut result: u64 = 0;
    let mut shift = 0u32;
    loop {
        if *pos >= data.len() || shift >= 64 {
            return None;
        }
        let b = data[*pos];
        *pos += 1;
        result |= ((b & 0x7F) as u64) << shift;
        if b & 0x80 == 0 {
            return Some(result);
        }
        shift += 7;
    }
}

fn skip_field(data: &[u8], pos: &mut usize, wire: u64) -> bool {
    match wire {
        0 => read_varint(data, pos).is_some(),
        1 => {
            if *pos + 8 <= data.len() {
                *pos += 8;
                true
            } else {
                false
            }
        }
        2 => {
            let Some(len) = read_varint(data, pos) else {
                return false;
            };
            let len = len as usize;
            if *pos + len <= data.len() {
                *pos += len;
                true
            } else {
                false
            }
        }
        5 if *pos + 4 <= data.len() => {
            *pos += 4;
            true
        }
        _ => false,
    }
}

impl SpTokenizer {
    fn load(path: &std::path::Path) -> Result<Self, String> {
        let data = std::fs::read(path)
            .map_err(|e| format!("Не удалось прочитать tokenizer {}: {e}", path.display()))?;
        let mut pieces: Vec<(String, u32)> = Vec::new();
        let mut pos = 0usize;
        while pos < data.len() {
            let Some(key) = read_varint(&data, &mut pos) else {
                break;
            };
            let field = key >> 3;
            let wire = key & 7;
            if field == 1 && wire == 2 {
                let Some(len) = read_varint(&data, &mut pos) else {
                    break;
                };
                let len = len as usize;
                if pos + len > data.len() {
                    break;
                }
                let sub = &data[pos..pos + len];
                pos += len;
                let mut piece = String::new();
                let mut ptype: u32 = 1;
                let mut sp = 0usize;
                while sp < sub.len() {
                    let Some(k) = read_varint(sub, &mut sp) else {
                        break;
                    };
                    let f = k >> 3;
                    let w = k & 7;
                    if f == 1 && w == 2 {
                        let Some(slen) = read_varint(sub, &mut sp) else {
                            break;
                        };
                        let slen = slen as usize;
                        if sp + slen <= sub.len() {
                            piece = String::from_utf8_lossy(&sub[sp..sp + slen]).to_string();
                            sp += slen;
                        } else {
                            break;
                        }
                    } else if f == 3 && w == 0 {
                        ptype = read_varint(sub, &mut sp).unwrap_or(1) as u32;
                    } else if !skip_field(sub, &mut sp, w) {
                        break;
                    }
                }
                pieces.push((piece, ptype));
            } else if !skip_field(&data, &mut pos, wire) {
                break;
            }
        }
        if pieces.is_empty() {
            return Err(format!(
                "Не удалось разобрать SentencePiece tokenizer {}",
                path.display()
            ));
        }
        Ok(Self { pieces })
    }

    fn decode(&self, ids: &[i64]) -> String {
        let mut out: Vec<u8> = Vec::new();
        for &id in ids {
            if id < 0 {
                continue;
            }
            let Some((piece, ptype)) = self.pieces.get(id as usize) else {
                continue;
            };
            match *ptype {
                2 | 3 | 5 => continue,
                6 => {
                    if let Some(hex) = piece
                        .strip_prefix("<0x")
                        .and_then(|s| s.strip_suffix('>'))
                    {
                        if let Ok(b) = u8::from_str_radix(hex, 16) {
                            out.push(b);
                            continue;
                        }
                    }
                    append_piece(&mut out, piece);
                }
                _ => append_piece(&mut out, piece),
            }
        }
        String::from_utf8_lossy(&out).trim().to_string()
    }
}

fn append_piece(out: &mut Vec<u8>, piece: &str) {
    for ch in piece.chars() {
        if ch == '\u{2581}' {
            out.push(b' ');
        } else {
            let mut buf = [0u8; 4];
            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
        }
    }
}

// ---------------------------------------------------------------- GigaAM CTC E2E

struct CtcModel {
    frontend: Session,
    asr: Session,
    tokens: HashMap<usize, String>,
    blank: usize,
}

fn ctc_dir() -> std::path::PathBuf {
    paths::models_dir().join("gigaam-v4/ctc-e2e")
}

fn ctc_model_path(file: &str) -> std::path::PathBuf {
    ctc_dir().join(file)
}

impl CtcModel {
    fn load(log: &dyn Fn(&str), threads: usize) -> Result<Self, String> {
        let env = ort_env()?;
        log("Загрузка GigaAM-v4 CTC (ONNX Runtime, CPU)…");
        let frontend = build_session(env, &ctc_model_path("preprocessor.onnx"), 1)?;
        let asr = build_session(env, &ctc_model_path("model.int8.onnx"), threads)?;
        let blank = asr
            .metadata()
            .ok()
            .and_then(|m| m.custom("blank_id"))
            .and_then(|s| s.trim().parse::<usize>().ok())
            .unwrap_or(145);
        let tokens_text = std::fs::read_to_string(ctc_model_path("tokens.txt"))
            .map_err(|e| format!("Не удалось прочитать tokens.txt: {e}"))?;
        let mut tokens = HashMap::new();
        for line in tokens_text.lines() {
            if let Some((tok, idx)) = line.rsplit_once(' ') {
                if let Ok(id) = idx.trim().parse::<usize>() {
                    tokens.insert(id, tok.replace('\u{2581}', " "));
                }
            }
        }
        if tokens.is_empty() {
            return Err("tokens.txt пуст или повреждён".into());
        }
        Ok(Self {
            frontend,
            asr,
            tokens,
            blank,
        })
    }

    fn recognize_chunk(
        &mut self,
        samples: &[f32],
        chunk_start: f64,
        chunk_duration: f64,
    ) -> Result<Vec<(String, f64)>, String> {
        let n = samples.len();
        let waveform = Tensor::from_array(([1usize, n], samples.to_vec().into_boxed_slice()))
            .map_err(|e| format!("ONNX tensor: {e}"))?;
        let wlen = Tensor::from_array(([1usize], vec![n as i64].into_boxed_slice()))
            .map_err(|e| format!("ONNX tensor: {e}"))?;
        let front_out = self
            .frontend
            .run(ort::inputs![
                "waveforms" => waveform,
                "waveform_lengths" => wlen
            ])
            .map_err(|e| format!("GigaAM preprocessor: {e}"))?;
        let features_val = front_out
            .get("features")
            .ok_or("GigaAM: нет выхода features")?;
        let (f_shape, f_data) = features_val
            .try_extract_tensor::<f32>()
            .map_err(|e| format!("GigaAM features: {e}"))?;
        let length_val = front_out
            .get("feature_lengths")
            .ok_or("GigaAM: нет выхода feature_lengths")?;
        let (_, l_data) = length_val
            .try_extract_tensor::<i64>()
            .map_err(|e| format!("GigaAM feature_lengths: {e}"))?;
        let f_shape: Vec<usize> = f_shape.iter().map(|&d| d as usize).collect();
        let f_data: Vec<f32> = f_data.to_vec();
        let flen: i64 = *l_data.first().unwrap_or(&0);

        let features = Tensor::from_array((f_shape, f_data.into_boxed_slice()))
            .map_err(|e| format!("ONNX tensor: {e}"))?;
        let feature_lengths = Tensor::from_array(([1usize], vec![flen].into_boxed_slice()))
            .map_err(|e| format!("ONNX tensor: {e}"))?;
        let asr_out = self
            .asr
            .run(ort::inputs![
                "features" => features,
                "feature_lengths" => feature_lengths
            ])
            .map_err(|e| format!("GigaAM: {e}"))?;
        let log_probs_val = asr_out
            .get("log_probs")
            .ok_or("GigaAM: нет выхода log_probs")?;
        let (lp_shape, lp_data) = log_probs_val
            .try_extract_tensor::<f32>()
            .map_err(|e| format!("GigaAM log_probs: {e}"))?;
        let lp_shape: Vec<usize> = lp_shape.iter().map(|&d| d as usize).collect();
        let enc_len_val = asr_out
            .get("encoded_lengths")
            .ok_or("GigaAM: нет выхода encoded_lengths")?;
        let (_, enc_len) = enc_len_val
            .try_extract_tensor::<i64>()
            .map_err(|e| format!("GigaAM encoded_lengths: {e}"))?;
        let classes = lp_shape.get(2).copied().unwrap_or(0);
        let frames = (*enc_len.first().unwrap_or(&0) as usize)
            .min(lp_shape.get(1).copied().unwrap_or(0));
        if classes == 0 || frames == 0 {
            return Ok(Vec::new());
        }
        let frames = frames.min(lp_data.len() / classes);

        let mut out: Vec<(String, f64)> = Vec::new();
        let mut prev_label: Option<usize> = None;
        for t in 0..frames {
            let row = &lp_data[t * classes..(t + 1) * classes];
            let mut best_i = 0usize;
            let mut best_v = f32::NEG_INFINITY;
            for (i, v) in row.iter().enumerate() {
                if *v > best_v {
                    best_v = *v;
                    best_i = i;
                }
            }
            if prev_label == Some(best_i) {
                continue;
            }
            prev_label = Some(best_i);
            if best_i == self.blank {
                continue;
            }
            if let Some(text) = self.tokens.get(&best_i) {
                if !text.is_empty() {
                    let time = chunk_start + (t as f64 / frames.max(1) as f64) * chunk_duration;
                    out.push((text.clone(), time));
                }
            }
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------- GigaAM RNN-T

struct RnntModel {
    encoder: Session,
    advance: Session,
    tokenizer: SpTokenizer,
    head_idx: usize,
    multilingual: bool,
    lang_slots: HashMap<String, usize>,
    num_slots: usize,
    audio_input: String,
    length_input: String,
    lang_input: Option<String>,
}

impl RnntModel {
    fn load(spec: &ModelSpec, log: &dyn Fn(&str), threads: usize) -> Result<Self, String> {
        let env = ort_env()?;
        let encoder_path = spec
            .file_ending("encoder.int8.onnx")
            .ok_or("GigaAM RNN-T: не найден encoder.int8.onnx")?;
        let advance_path = spec
            .file_ending("_advance.onnx")
            .ok_or("GigaAM RNN-T: не найден *_advance.onnx")?;
        let tokenizer_path = spec
            .file_ending("_e2e_tokenizer.model")
            .ok_or("GigaAM RNN-T: не найден *_e2e_tokenizer.model")?;
        let manifest_path = spec
            .file_ending("manifest.json")
            .ok_or("GigaAM RNN-T: не найден manifest.json")?;

        log(&format!(
            "Загрузка {} (ONNX Runtime, CPU)…",
            spec.id
        ));
        let tokenizer = SpTokenizer::load(&tokenizer_path)?;
        let manifest_text = std::fs::read_to_string(&manifest_path)
            .map_err(|e| format!("Не удалось прочитать manifest.json: {e}"))?;
        let manifest: serde_json::Value =
            serde_json::from_str(&manifest_text).map_err(|e| format!("manifest.json: {e}"))?;
        let mut head_idx = 0usize;
        if let Some(arr) = manifest.get("head_order").and_then(|v| v.as_array()) {
            if let Some(pos) = arr.iter().position(|v| v.as_str() == Some("e2e")) {
                head_idx = pos;
            }
        }

        let multilingual = spec.is_multilingual();
        let mut lang_slots: HashMap<String, usize> = HashMap::new();
        let mut num_slots = 32usize;
        if multilingual {
            lang_slots.insert("auto".into(), 0);
            let default_langs = [
                "ru", "en", "kk", "ky", "uz", "be", "fr", "es", "ba", "ka", "hy", "ro", "tk",
                "az", "tg", "de", "it", "nl", "pl", "pt", "tt",
            ];
            let mut placed = false;
            if let Some(cfg_path) = spec.file_ending("config.json") {
                if let Ok(text) = std::fs::read_to_string(&cfg_path) {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                        if let Some(lc) = v.get("cfg").and_then(|c| c.get("language_conditioning")) {
                            if let Some(ns) = lc.get("num_slots").and_then(|x| x.as_u64()) {
                                num_slots = ns as usize;
                            }
                            if let Some(arr) = lc.get("languages").and_then(|x| x.as_array()) {
                                lang_slots.clear();
                                lang_slots.insert("auto".into(), 0);
                                for (i, item) in arr.iter().enumerate() {
                                    if let Some(code) = item.as_str() {
                                        lang_slots.insert(code.to_string(), i + 1);
                                        placed = true;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if !placed {
                for (i, code) in default_langs.iter().enumerate() {
                    lang_slots.insert((*code).to_string(), i + 1);
                }
            }
        }

        let encoder = build_session(env, &encoder_path, threads)?;
        let advance = build_session(env, &advance_path, threads)?;
        let inputs = encoder.inputs();
        if inputs.len() < 2 {
            return Err("GigaAM RNN-T: у encoder меньше двух входов".into());
        }
        let audio_input = inputs[0].name().to_string();
        let length_input = inputs[1].name().to_string();
        let lang_input = if inputs.len() >= 3 {
            Some(inputs[2].name().to_string())
        } else {
            None
        };
        if multilingual && lang_input.is_none() {
            return Err("GigaAM Multilingual: encoder не принимает language_vector".into());
        }
        Ok(Self {
            encoder,
            advance,
            tokenizer,
            head_idx,
            multilingual,
            lang_slots,
            num_slots,
            audio_input,
            length_input,
            lang_input,
        })
    }

    fn recognize_chunk(&mut self, samples: &[f32], language: &str) -> Result<String, String> {
        let frames = compute_mel(samples);
        let n_frames = if samples.len() >= 320 {
            (samples.len() - 320) / 160 + 1
        } else {
            1
        };
        let audio_tensor = Tensor::from_array((
            [1usize, 64usize, n_frames],
            frames.into_boxed_slice(),
        ))
        .map_err(|e| format!("ONNX tensor: {e}"))?;
        let len_tensor = Tensor::from_array(([1usize], vec![n_frames as i64].into_boxed_slice()))
            .map_err(|e| format!("ONNX tensor: {e}"))?;
        let in0 = self.audio_input.clone();
        let in1 = self.length_input.clone();
        let enc_out = if self.multilingual {
            let mut slot = 0usize;
            let lang_norm = if language == "kz" { "kk" } else { language };
            if let Some(&idx) = self.lang_slots.get(lang_norm) {
                slot = idx;
            }
            let slit = slot.min(self.num_slots.saturating_sub(1));
            let mut lv = vec![0.0f32; self.num_slots];
            lv[slit] = 1.0;
            let lang_tensor = Tensor::from_array(([1usize, self.num_slots], lv.into_boxed_slice()))
                .map_err(|e| format!("ONNX tensor: {e}"))?;
            let lang_name = self
                .lang_input
                .clone()
                .unwrap_or_else(|| "language_vector".into());
            self.encoder
                .run(ort::inputs![
                    in0.as_str() => audio_tensor,
                    in1.as_str() => len_tensor,
                    lang_name.as_str() => lang_tensor
                ])
                .map_err(|e| format!("GigaAM encoder: {e}"))?
        } else {
            self.encoder
                .run(ort::inputs![
                    in0.as_str() => audio_tensor,
                    in1.as_str() => len_tensor
                ])
                .map_err(|e| format!("GigaAM encoder: {e}"))?
        };

        let enc_len_val = enc_out
            .get("encoded_len")
            .or_else(|| enc_out.get("lengths"))
            .unwrap_or(&enc_out[0]);
        let (_, enc_len_data) = enc_len_val
            .try_extract_tensor::<i64>()
            .map_err(|e| format!("GigaAM encoded_len: {e}"))?;
        let encoded_len: i64 = *enc_len_data.first().unwrap_or(&1);
        let head_val = enc_out
            .get("head_outputs")
            .or_else(|| enc_out.get("projected"))
            .unwrap_or(&enc_out[1]);
        let (h_shape, h_data) = head_val
            .try_extract_tensor::<f32>()
            .map_err(|e| format!("GigaAM head_outputs: {e}"))?;
        let h_shape: Vec<usize> = h_shape.iter().map(|&d| d as usize).collect();
        let h_data: Vec<f32> = h_data.to_vec();
        drop(enc_out);

        let projected = Tensor::from_array((h_shape, h_data.into_boxed_slice()))
            .map_err(|e| format!("ONNX tensor: {e}"))?;
        let lengths = Tensor::from_array(([1usize], vec![encoded_len].into_boxed_slice()))
            .map_err(|e| format!("ONNX tensor: {e}"))?;
        let adv_out = self
            .advance
            .run(ort::inputs![
                "projected" => projected,
                "lengths" => lengths
            ])
            .map_err(|e| format!("GigaAM decoder: {e}"))?;
        let tokens_val = adv_out.get("tokens").unwrap_or(&adv_out[0]);
        let (t_shape, t_data) = tokens_val
            .try_extract_tensor::<i64>()
            .map_err(|e| format!("GigaAM tokens: {e}"))?;
        let t_shape: Vec<usize> = t_shape.iter().map(|&d| d as usize).collect();
        let steps = *t_shape.first().unwrap_or(&0);
        let heads = *t_shape.get(1).unwrap_or(&1);
        let batch = (*t_shape.get(2).unwrap_or(&1)).max(1);
        let head = self.head_idx.min(heads.saturating_sub(1));
        let mut ids: Vec<i64> = Vec::new();
        for t in 0..steps {
            let idx = (t * heads + head) * batch;
            if idx < t_data.len() {
                let v = t_data[idx];
                if v >= 0 {
                    ids.push(v);
                }
            }
        }
        Ok(self.tokenizer.decode(&ids))
    }
}

// ---------------------------------------------------------------- публичная точка входа

pub fn transcribe(
    spec: &ModelSpec,
    samples: &[f32],
    duration: f64,
    cfg: &Config,
    cancel: Arc<AtomicBool>,
    progress: Arc<dyn Fn(i32) + Send + Sync>,
    log: &dyn Fn(&str),
) -> Result<TranscribeResult, String> {
    if spec.is_rnnt() {
        transcribe_rnnt(spec, samples, duration, cfg, cancel, progress, log)
    } else {
        transcribe_ctc(spec, samples, duration, cfg, cancel, progress, log)
    }
}

fn transcribe_ctc(
    spec: &ModelSpec,
    samples: &[f32],
    duration: f64,
    cfg: &Config,
    cancel: Arc<AtomicBool>,
    progress: Arc<dyn Fn(i32) + Send + Sync>,
    log: &dyn Fn(&str),
) -> Result<TranscribeResult, String> {
    if !spec.is_available() {
        return Err("Модель GigaAM-v4 не скачана".into());
    }
    let started = Instant::now();
    let load_started = Instant::now();
    let threads = cpu_threads(cfg.threads);
    let mut model = CtcModel::load(log, threads)?;
    log(&format!(
        "GigaAM-v4 CTC загружена за {:.1} с (CPU, ONNX int8).",
        load_started.elapsed().as_secs_f64()
    ));

    let chunks = split_chunks(samples, cfg.gigaam_chunk_sec);
    let total = samples.len().max(1);
    let mut segments: Vec<Segment> = Vec::new();
    let mut cancelled = false;
    let mut empty_chunks = 0usize;

    for (idx, (start, end)) in chunks.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        let chunk = &samples[*start..*end];
        if cfg.vad && is_silent_chunk(chunk) {
            let done = (*end as f64 / total as f64 * 100.0).min(100.0);
            progress(done as i32);
            continue;
        }
        let chunk_start = *start as f64 / SAMPLE_RATE as f64;
        let chunk_dur = chunk.len() as f64 / SAMPLE_RATE as f64;
        let tokens = match model.recognize_chunk(chunk, chunk_start, chunk_dur) {
            Ok(t) => t,
            Err(e) => {
                if empty_chunks == 0 && segments.is_empty() {
                    return Err(e);
                }
                log(&format!("GigaAM: ошибка на фрагменте {idx}: {e}"));
                empty_chunks += 1;
                continue;
            }
        };

        let mut cur_text = String::new();
        let mut cur_start: Option<f64> = None;
        let mut last_time: Option<f64> = None;
        let chunk_end = chunk_start + chunk_dur;
        for (tok, t) in tokens {
            if cur_start.is_none() {
                cur_start = Some(t);
            }
            if let Some(lt) = last_time {
                let gap = t - lt;
                let cur_len = cur_text.chars().count();
                let ends_sentence = is_punct_end(&cur_text);
                let next_is_space = tok.starts_with(' ');
                if !cur_text.trim().is_empty()
                    && ((gap > 1.2)
                        || (ends_sentence && next_is_space && cur_len >= 20)
                        || cur_len >= 240)
                {
                    let text = cur_text.trim().to_string();
                    if !text.is_empty() && text.chars().any(|c| c.is_alphanumeric()) {
                        let seg_start = cur_start.unwrap_or(lt);
                        let seg_end = (lt + 0.25).min(chunk_end).max(seg_start + 0.1);
                        segments.push(Segment {
                            start: seg_start,
                            end: seg_end,
                            text,
                        });
                    }
                    cur_text.clear();
                    cur_start = Some(t);
                }
            }
            cur_text.push_str(&tok);
            last_time = Some(t);
        }
        let text = cur_text.trim().to_string();
        if !text.is_empty() && text.chars().any(|c| c.is_alphanumeric()) {
            let seg_start = cur_start.unwrap_or(chunk_start);
            let seg_end = chunk_end.max(seg_start + 0.1);
            segments.push(Segment {
                start: seg_start,
                end: seg_end,
                text,
            });
        }
        let done = (*end as f64 / total as f64 * 100.0).min(100.0);
        progress(done as i32);
    }

    let language = match cfg.language.as_str() {
        "ru" => "ru".to_string(),
        "en" => "en".to_string(),
        _ => "ru/en".to_string(),
    };
    Ok(TranscribeResult {
        segments,
        language: Some(language),
        language_probability: None,
        duration,
        elapsed: started.elapsed().as_secs_f64(),
        cancelled,
        device: "cpu (onnx)".into(),
        compute_type: "int8".into(),
    })
}

fn transcribe_rnnt(
    spec: &ModelSpec,
    samples: &[f32],
    duration: f64,
    cfg: &Config,
    cancel: Arc<AtomicBool>,
    progress: Arc<dyn Fn(i32) + Send + Sync>,
    log: &dyn Fn(&str),
) -> Result<TranscribeResult, String> {
    if !spec.is_available() {
        return Err(format!("Модель {} не скачана", spec.id));
    }
    let started = Instant::now();
    let load_started = Instant::now();
    let threads = cpu_threads(cfg.threads);
    let mut model = RnntModel::load(spec, log, threads)?;
    log(&format!(
        "{} загружена за {:.1} с (CPU, ONNX int8).",
        spec.id,
        load_started.elapsed().as_secs_f64()
    ));

    let chunks = split_chunks(samples, cfg.gigaam_chunk_sec);
    let total = samples.len().max(1);
    let mut segments: Vec<Segment> = Vec::new();
    let mut cancelled = false;
    let lang = cfg.language.as_str();

    for (idx, (start, end)) in chunks.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        let chunk = &samples[*start..*end];
        if cfg.vad && is_silent_chunk(chunk) {
            let done = (*end as f64 / total as f64 * 100.0).min(100.0);
            progress(done as i32);
            continue;
        }
        let chunk_start = *start as f64 / SAMPLE_RATE as f64;
        let chunk_end = *end as f64 / SAMPLE_RATE as f64;
        let text = match model.recognize_chunk(chunk, lang) {
            Ok(t) => t,
            Err(e) => {
                if idx == 0 && segments.is_empty() {
                    return Err(e);
                }
                log(&format!("GigaAM RNN-T: ошибка на фрагменте {idx}: {e}"));
                continue;
            }
        };
        if !text.trim().is_empty() {
            segments.extend(text_to_segments(&text, chunk_start, chunk_end));
        }
        let done = (*end as f64 / total as f64 * 100.0).min(100.0);
        progress(done as i32);
    }

    let language = if spec.is_multilingual() {
        if lang.is_empty() || lang == "auto" {
            "multi".to_string()
        } else {
            lang.to_string()
        }
    } else {
        match lang {
            "ru" => "ru".to_string(),
            "en" => "en".to_string(),
            _ => "ru/en".to_string(),
        }
    };

    Ok(TranscribeResult {
        segments,
        language: Some(language),
        language_probability: None,
        duration,
        elapsed: started.elapsed().as_secs_f64(),
        cancelled,
        device: "cpu (onnx)".into(),
        compute_type: "int8 (rnnt)".into(),
    })
}
