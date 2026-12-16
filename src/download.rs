//! Скачивание моделей с HuggingFace с докачкой и прогрессом.
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::models::{ModelSpec, RemoteFile};
use crate::paths;

fn system_proxy() -> Option<String> {
    #[cfg(windows)]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = hkcu
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings")
            .ok()?;
        let enabled: u32 = key.get_value("ProxyEnable").unwrap_or(0);
        if enabled == 0 {
            return None;
        }
        let server: String = key.get_value("ProxyServer").ok()?;
        if server.is_empty() || server.contains('=') {
            return None;
        }
        Some(format!("http://{server}"))
    }
    #[cfg(not(windows))]
    {
        None
    }
}

fn build_client() -> Result<reqwest::blocking::Client, String> {
    let mut builder = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(30))
        .user_agent("v2t/0.1")
        .redirect(reqwest::redirect::Policy::limited(10));
    if let Some(proxy) = system_proxy() {
        if let Ok(p) = reqwest::Proxy::all(&proxy) {
            builder = builder.proxy(p);
        }
    }
    builder.build().map_err(|e| format!("HTTP-клиент: {e}"))
}

pub fn human_size(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1024.0 {
        format!("{:.1} ГБ", mb / 1024.0)
    } else {
        format!("{:.0} МБ", mb)
    }
}

/// Скачивает отсутствующие файлы модели.
/// `progress(done_bytes, total_bytes)` вызывается по мере загрузки.
pub fn download_model(
    spec: &ModelSpec,
    progress: &(dyn Fn(u64, u64) + Sync),
    cancel: &AtomicBool,
) -> Result<(), String> {
    let missing = spec.missing_files();
    if missing.is_empty() {
        progress(1, 1);
        return Ok(());
    }
    fs::create_dir_all(paths::models_dir()).map_err(|e| format!("Не удалось создать models: {e}"))?;
    let client = build_client()?;

    let total_expected: u64 = (spec.size_mb * 1024.0 * 1024.0) as u64;
    let mut done_before: u64 = spec
        .files
        .iter()
        .filter(|f| !missing.iter().any(|m| m.local == f.local))
        .filter_map(|f| spec.local_path(f).metadata().ok().map(|m| m.len()))
        .sum();

    for file in &missing {
        if cancel.load(Ordering::Relaxed) {
            return Err("Отменено".into());
        }
        let final_path = spec.local_path(file);
        if let Some(parent) = final_path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let part_path = part_path_for(&final_path);
        download_file(
            &client,
            file,
            &final_path,
            &part_path,
            done_before,
            total_expected,
            progress,
            cancel,
        )?;
        done_before += fs::metadata(&final_path).map(|m| m.len()).unwrap_or(0);
        progress(done_before.min(total_expected), total_expected);
    }
    Ok(())
}

fn part_path_for(path: &Path) -> PathBuf {
    PathBuf::from(format!("{}.part", path.display()))
}

#[allow(clippy::too_many_arguments)]
fn download_file(
    client: &reqwest::blocking::Client,
    file: &RemoteFile,
    final_path: &PathBuf,
    part_path: &PathBuf,
    done_before: u64,
    total_expected: u64,
    progress: &(dyn Fn(u64, u64) + Sync),
    cancel: &AtomicBool,
) -> Result<(), String> {
    let mut downloaded: u64 = fs::metadata(part_path).map(|m| m.len()).unwrap_or(0);
    let mut req = client.get(&file.url);
    if downloaded > 0 {
        req = req.header(reqwest::header::RANGE, format!("bytes={downloaded}-"));
    }
    let mut resp = req
        .send()
        .map_err(|e| format!("Не удалось скачать {}: {e}", file.local))?;
    let status = resp.status();
    if !(status.is_success() || status == reqwest::StatusCode::PARTIAL_CONTENT) {
        return Err(format!(
            "Не удалось скачать {}: HTTP {}",
            file.local, status.as_u16()
        ));
    }
    let resumed = status == reqwest::StatusCode::PARTIAL_CONTENT && downloaded > 0;
    if !resumed {
        downloaded = 0;
    }
    let content_len = resp.content_length().unwrap_or(0);
    let file_total = if resumed {
        downloaded + content_len
    } else if content_len > 0 {
        content_len
    } else {
        (file.size_mb * 1024.0 * 1024.0) as u64
    };
    let mut out = if resumed {
        OpenOptions::new()
            .append(true)
            .open(part_path)
            .map_err(|e| e.to_string())?
    } else {
        File::create(part_path).map_err(|e| e.to_string())?
    };

    let mut buf = vec![0u8; 256 * 1024];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Отменено".into());
        }
        let n = resp
            .read(&mut buf)
            .map_err(|e| format!("Ошибка загрузки {}: {e}", file.local))?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        downloaded += n as u64;
        // Общий прогресс: уже скачанные файлы + текущий файл (в пределах ожидаемого размера).
        let overall_total = total_expected.max(done_before + file_total);
        let cur = (done_before + downloaded).min(overall_total);
        progress(cur, overall_total);
    }
    out.flush().ok();
    drop(out);
    if file_total > 0 && downloaded < file_total {
        return Err(format!(
            "Файл {} скачан не полностью ({}/{} байт). Запустите ещё раз — загрузка продолжится.",
            file.local, downloaded, file_total
        ));
    }
    fs::rename(part_path, final_path).map_err(|e| format!("Не удалось переименовать {}: {e}", file.local))?;
    Ok(())
}
