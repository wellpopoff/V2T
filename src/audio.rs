//! Декодирование видео/аудио в mono float32 16 кГц через ffmpeg.
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use crate::paths;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
pub const SAMPLE_RATE: usize = 16000;

#[derive(Clone, Debug, Default)]
pub struct FileInfo {
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub has_audio: bool,
}

pub fn ffmpeg_path() -> PathBuf {
    let exe_name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    let local = paths::bin_dir().join(exe_name);
    if local.is_file() {
        return local;
    }
    let local2 = paths::base_dir().join(exe_name);
    if local2.is_file() {
        return local2;
    }
    PathBuf::from("ffmpeg")
}

pub fn ffmpeg_available() -> bool {
    let p = ffmpeg_path();
    if p.is_absolute() {
        return p.is_file();
    }
    let mut cmd = Command::new(&p);
    cmd.arg("-version");
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn parse_hms(s: &str) -> Option<f64> {
    let mut parts = s.split(':');
    let h: f64 = parts.next()?.parse().ok()?;
    let m: f64 = parts.next()?.parse().ok()?;
    let sec: f64 = parts.next()?.parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + sec)
}

fn parse_dimensions(line: &str) -> Option<(u32, u32)> {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'x' || bytes[i] == b'X') {
                let w_str = &line[start..i];
                let h_start = i + 1;
                let mut j = h_start;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                if j > h_start {
                    if let (Ok(w), Ok(h)) = (
                        w_str.parse::<u32>(),
                        line[h_start..j].parse::<u32>(),
                    ) {
                        if (16..=16384).contains(&w) && (16..=16384).contains(&h) {
                            return Some((w, h));
                        }
                    }
                }
                i = j;
            }
        } else {
            i += 1;
        }
    }
    None
}

/// Быстрая информация о файле через `ffmpeg -i`.
pub fn probe(path: &str) -> FileInfo {
    let mut info = FileInfo::default();
    let mut cmd = Command::new(ffmpeg_path());
    cmd.args(["-hide_banner", "-nostdin", "-i", path]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = match cmd.output() {
        Ok(o) => o,
        Err(_) => return info,
    };
    let stderr = String::from_utf8_lossy(&out.stderr);
    for line in stderr.lines() {
        if let Some(pos) = line.find("Duration:") {
            let rest = line[pos + "Duration:".len()..].trim();
            if let Some(dur_str) = rest.split(',').next() {
                if let Some(sec) = parse_hms(dur_str.trim()) {
                    if sec > 0.0 {
                        info.duration = sec;
                    }
                }
            }
        }
        if line.contains("Video:") && info.width == 0 {
            if let Some((w, h)) = parse_dimensions(line) {
                info.width = w;
                info.height = h;
            }
        }
        if line.contains("Audio:") {
            info.has_audio = true;
        }
    }
    info
}

/// Декодирует файл в mono f32 16 кГц. Возвращает (сэмплы, длительность_сек).
#[allow(clippy::chunks_exact_to_as_chunks)]
pub fn decode_audio(path: &str, cancel: &AtomicBool) -> Result<(Vec<f32>, f64), String> {
    let mut cmd = Command::new(ffmpeg_path());
    cmd.args([
        "-hide_banner",
        "-nostdin",
        "-loglevel",
        "error",
        "-i",
        path,
        "-vn",
        "-ac",
        "1",
        "-ar",
        "16000",
        "-f",
        "f32le",
        "pipe:1",
    ]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Не удалось запустить ffmpeg ({}): {e}", ffmpeg_path().display()))?;
    let mut stdout = child.stdout.take().ok_or("Нет stdout у ffmpeg")?;
    let stderr = child.stderr.take();
    let stderr_thread = thread::spawn(move || {
        let mut s = String::new();
        if let Some(mut e) = stderr {
            let _ = e.read_to_string(&mut s);
        }
        s
    });

    let mut samples: Vec<f32> = Vec::new();
    let mut leftover: Vec<u8> = Vec::with_capacity(4);
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stderr_thread.join();
            return Err("Отменено".into());
        }
        let n = match stdout.read(&mut buf) {
            Ok(n) => n,
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stderr_thread.join();
                return Err(format!("Ошибка чтения ffmpeg: {e}"));
            }
        };
        if n == 0 {
            break;
        }
        leftover.extend_from_slice(&buf[..n]);
        let full = leftover.len() / 4 * 4;
        if full > 0 {
            samples.reserve(full / 4);
            for chunk in leftover[..full].chunks_exact(4) {
                samples.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
            }
            leftover.drain(..full);
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let err_text = stderr_thread.join().unwrap_or_default();
    if !status.success() {
        return Err(format!(
            "ffmpeg не смог декодировать файл: {}",
            err_text.trim()
        ));
    }
    if samples.is_empty() {
        return Err("Не удалось декодировать аудио (пустая дорожка)".into());
    }
    let duration = samples.len() as f64 / SAMPLE_RATE as f64;
    Ok((samples, duration))
}

pub fn format_duration(seconds: f64) -> String {
    let total = seconds.max(0.0).round() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}
