//! Экспорт результата: TXT, SRT, VTT, JSON.
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::json;

use crate::config::Config;
use crate::engine::{Segment, TranscribeResult};
use crate::paths;

fn ms(seconds: f64) -> u64 {
    (seconds.max(0.0) * 1000.0).round() as u64
}

pub fn srt_time(seconds: f64) -> String {
    let total = ms(seconds);
    let milli = total % 1000;
    let total = total / 1000;
    let s = total % 60;
    let total = total / 60;
    let m = total % 60;
    let h = total / 60;
    format!("{h:02}:{m:02}:{s:02},{milli:03}")
}

pub fn vtt_time(seconds: f64) -> String {
    srt_time(seconds).replace(',', ".")
}

fn paragraphs(segments: &[Segment], gap: f64, max_chars: usize) -> Vec<String> {
    let mut paras: Vec<String> = Vec::new();
    let mut buf: Vec<String> = Vec::new();
    let mut last_end: Option<f64> = None;
    for seg in segments {
        let text = seg.text.trim();
        if text.is_empty() {
            continue;
        }
        let len: usize = buf.iter().map(|x| x.chars().count() + 1).sum();
        if !buf.is_empty()
            && ((seg.start - last_end.unwrap_or(0.0)) >= gap || len >= max_chars)
        {
            paras.push(buf.join(" "));
            buf.clear();
        }
        buf.push(text.to_string());
        last_end = Some(seg.end);
    }
    if !buf.is_empty() {
        paras.push(buf.join(" "));
    }
    paras
}

fn save_error(path: &str, e: impl std::fmt::Display) -> String {
    format!(
        "Не удалось сохранить файл {path}: {e}. Проверьте права на запись или выберите другую папку для результатов в настройках."
    )
}

pub fn write_txt(path: &str, segments: &[Segment]) -> Result<(), String> {
    let text = paragraphs(segments, 2.0, 700).join("\r\n\r\n");
    let body = format!("{}\r\n", text.trim());
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(body.as_bytes());
    fs::write(path, bytes).map_err(|e| save_error(path, e))
}

pub fn write_srt(path: &str, segments: &[Segment]) -> Result<(), String> {
    let mut out = String::new();
    for (i, seg) in segments.iter().enumerate() {
        out.push_str(&format!(
            "{}\r\n{} --> {}\r\n{}\r\n\r\n",
            i + 1,
            srt_time(seg.start),
            srt_time(seg.end),
            seg.text.trim()
        ));
    }
    fs::write(path, out.trim_end().to_string() + "\r\n").map_err(|e| save_error(path, e))
}

pub fn write_vtt(path: &str, segments: &[Segment]) -> Result<(), String> {
    let mut out = String::from("WEBVTT\r\n\r\n");
    for seg in segments {
        out.push_str(&format!(
            "{} --> {}\r\n{}\r\n\r\n",
            vtt_time(seg.start),
            vtt_time(seg.end),
            seg.text.trim()
        ));
    }
    fs::write(path, out.trim_end().to_string() + "\r\n").map_err(|e| save_error(path, e))
}

/// Проверяет, что в папку можно записать файл (без создания постоянных файлов).
fn dir_writable(dir: &std::path::Path) -> bool {
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let probe = dir.join(format!(".v2t_write_test_{}_{}", std::process::id(), nanos));
    match fs::OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn now_iso() -> String {
    // Простое локальное время через std::time (UTC) — достаточно для метаданных.
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = secs / 86400;
    let rem = secs % 86400;
    let h = rem / 3600;
    let m = (rem % 3600) / 60;
    let s = rem % 60;
    // Дата по алгоритму civil_from_days (Howard Hinnant)
    let z = days as i64 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    format!("{year:04}-{month:02}-{d:02}T{h:02}:{m:02}:{s:02}")
}

pub fn write_all(
    source_file: &str,
    result: &TranscribeResult,
    formats: &[String],
    cfg: &Config,
    log: &dyn Fn(&str),
) -> Result<Vec<String>, String> {
    let requested_dir = if cfg.output_mode == "folder" && !cfg.output_dir.is_empty() {
        cfg.output_dir.clone()
    } else {
        let parent = std::path::Path::new(source_file)
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        // У относительного пути без каталога parent() возвращает пустую строку.
        if parent.is_empty() {
            ".".into()
        } else {
            parent
        }
    };
    let out_dir = if dir_writable(std::path::Path::new(&requested_dir)) {
        requested_dir
    } else {
        // Нет прав на запись рядом с исходником или в выбранную папку —
        // сохраняем в папку программы, чтобы не терять результат транскрибации.
        let fallback = paths::output_dir();
        if !dir_writable(&fallback) {
            return Err(format!(
                "Нет прав на запись в папку «{requested_dir}». Выберите другую папку для результатов в настройках."
            ));
        }
        let fb = fallback.to_string_lossy().to_string();
        log(&format!(
            "Нет прав на запись в «{requested_dir}». Результаты сохраняются в «{fb}»."
        ));
        fb
    };
    let base = std::path::Path::new(source_file)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "result".into());
    let mut outputs = Vec::new();

    let payload = json!({
        "source": std::fs::canonicalize(source_file).map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|_| source_file.to_string()),
        "model": cfg.model,
        "task": cfg.task,
        "language": result.language,
        "language_probability": result.language_probability,
        "duration": result.duration,
        "created": now_iso(),
        "device": result.device,
        "compute_type": result.compute_type,
        "elapsed": result.elapsed,
        "segments": result.segments.iter().map(|s| json!({
            "start": s.start,
            "end": s.end,
            "text": s.text,
        })).collect::<Vec<_>>(),
    });

    for fmt in formats {
        let path = std::path::Path::new(&out_dir)
            .join(format!("{base}.{fmt}"))
            .to_string_lossy()
            .to_string();
        let res = match fmt.as_str() {
            "txt" => write_txt(&path, &result.segments),
            "srt" => write_srt(&path, &result.segments),
            "vtt" => write_vtt(&path, &result.segments),
            "json" => fs::write(
                &path,
                serde_json::to_string_pretty(&payload).unwrap_or_default(),
            )
            .map_err(|e| save_error(&path, e)),
            _ => continue,
        };
        res?;
        log(&format!("Сохранено: {path}"));
        outputs.push(path);
    }
    Ok(outputs)
}
