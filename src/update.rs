//! Проверка и установка обновлений V2T с GitHub Releases.
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const DEFAULT_RELEASES_URL: &str = "https://api.github.com/repos/wellpopoff/V2T/releases/latest";

#[derive(Clone, Debug)]
pub struct UpdateInfo {
    pub version: String,
    pub asset_name: String,
    pub asset_url: String,
    pub asset_size: u64,
    pub sha256: Option<String>,
    pub sha256_url: Option<String>,
    pub release_url: String,
    pub notes: String,
}

#[derive(Clone, Debug)]
pub struct CheckOutcome {
    pub latest_version: String,
    pub newer: bool,
    pub info: Option<UpdateInfo>,
    pub release_url: String,
}

#[allow(dead_code)]
pub enum ApplyResult {
    /// Linux/Unix: обновление установлено, новый процесс уже запущен.
    Restarted(String),
    /// Windows: установщик запущен после выхода приложения.
    ExitForUpdate(String),
    /// macOS: установщик/образ открыт, нужно завершить установку вручную.
    OpenedInstaller(String),
}

fn api_url() -> String {
    std::env::var("V2T_UPDATE_API_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_RELEASES_URL.to_string())
}

fn make_client(timeout_secs: Option<u64>) -> Result<reqwest::blocking::Client, String> {
    let mut builder = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(25))
        .user_agent(format!("v2t/{} (update-check)", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::limited(10));
    if let Some(secs) = timeout_secs {
        builder = builder.timeout(Duration::from_secs(secs));
    }
    builder
        .build()
        .map_err(|e| format!("HTTP-клиент: {e}"))
}

fn parse_version(s: &str) -> Vec<u64> {
    s.trim()
        .trim_start_matches('v')
        .split(|c: char| !c.is_ascii_digit())
        .filter(|x| !x.is_empty())
        .filter_map(|x| x.parse::<u64>().ok())
        .collect()
}

/// Возвращает true, если версия `a` новее `b`.
pub fn version_gt(a: &str, b: &str) -> bool {
    let (va, vb) = (parse_version(a), parse_version(b));
    let n = va.len().max(vb.len());
    for i in 0..n {
        let x = va.get(i).copied().unwrap_or(0);
        let y = vb.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

fn platform_asset<'a>(assets: &'a [serde_json::Value]) -> Option<&'a serde_json::Value> {
    let os = std::env::consts::OS;
    let find = |pred: &dyn Fn(&str) -> bool| -> Option<&serde_json::Value> {
        assets.iter().find(|a| {
            let name = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let url = a
                .get("browser_download_url")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            !name.is_empty()
                && !url.is_empty()
                && !name.ends_with(".sha256")
                && pred(name)
        })
    };
    match os {
        "linux" => find(&|n| n.ends_with(".run") && n.to_lowercase().contains("linux"))
            .or_else(|| find(&|n| n.ends_with(".run"))),
        "windows" => find(&|n| {
            let l = n.to_lowercase();
            l.ends_with(".exe") && (l.contains("setup") || l.contains("v2t"))
        })
        .or_else(|| find(&|n| n.to_lowercase().ends_with(".exe"))),
        "macos" => find(&|n| n.ends_with(".dmg")).or_else(|| find(&|n| n.ends_with(".pkg"))),
        _ => None,
    }
}

/// Проверяет последний релиз на GitHub: сначала через API (даёт описание,
/// digest и точные ассеты), а при лимите API — через редирект страницы релизов.
pub fn check_latest() -> Result<CheckOutcome, String> {
    let custom = std::env::var("V2T_UPDATE_API_URL")
        .ok()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    match check_latest_api() {
        Ok(outcome) => Ok(outcome),
        Err(api_err) => {
            if custom {
                return Err(api_err);
            }
            check_latest_redirect().map_err(|e| {
                format!(
                    "{api_err}. Не удалось проверить и через страницу релизов: {e}"
                )
            })
        }
    }
}

fn check_latest_redirect() -> Result<CheckOutcome, String> {
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(25))
        .timeout(Duration::from_secs(25))
        .user_agent(format!("v2t/{} (update-check)", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| format!("HTTP-клиент: {e}"))?;
    let resp = client
        .get("https://github.com/wellpopoff/V2T/releases/latest")
        .send()
        .map_err(|e| format!("Не удалось подключиться к GitHub: {e}"))?;
    let location = resp
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let tag = location
        .split("/tag/")
        .nth(1)
        .map(|s| s.split(['?', '#']).next().unwrap_or(s).trim_matches('/'))
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("GitHub не вернул тег последнего релиза (HTTP {})", resp.status()))?
        .to_string();
    let latest_version = tag.trim_start_matches('v').trim().to_string();
    let newer = version_gt(&latest_version, env!("CARGO_PKG_VERSION"));
    let release_url = format!("https://github.com/wellpopoff/V2T/releases/tag/{tag}");
    let info = if newer { fallback_asset(&tag, &latest_version) } else { None };
    Ok(CheckOutcome {
        latest_version,
        newer,
        info,
        release_url,
    })
}

/// Собирает информацию об установщике по стандартному имени ассета релиза.
fn fallback_asset(tag: &str, version: &str) -> Option<UpdateInfo> {
    let name = match std::env::consts::OS {
        "linux" => format!("V2T-Setup-{version}-linux-x86_64.run"),
        "windows" => format!("V2T-Setup-{version}.exe"),
        _ => return None,
    };
    let base = format!("https://github.com/wellpopoff/V2T/releases/download/{tag}/{name}");
    Some(UpdateInfo {
        version: version.to_string(),
        asset_name: name,
        asset_url: base.clone(),
        asset_size: 0,
        sha256: None,
        sha256_url: Some(format!("{base}.sha256")),
        release_url: format!("https://github.com/wellpopoff/V2T/releases/tag/{tag}"),
        notes: String::new(),
    })
}

fn check_latest_api() -> Result<CheckOutcome, String> {
    let client = make_client(Some(25))?;
    let resp = client
        .get(api_url())
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|e| format!("Не удалось подключиться к GitHub: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        let code = status.as_u16();
        if code == 403 || code == 429 {
            return Err(format!(
                "GitHub API временно ограничил запросы (HTTP {code}). Попробуйте позже."
            ));
        }
        return Err(format!("GitHub вернул HTTP {code}"));
    }
    let text = resp
        .text()
        .map_err(|e| format!("Не удалось прочитать ответ GitHub: {e}"))?;
    let value: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("Не удалось разобрать ответ GitHub: {e}"))?;
    let tag = value
        .get("tag_name")
        .and_then(|v| v.as_str())
        .ok_or("В ответе GitHub нет информации о версии релиза")?
        .to_string();
    let latest_version = tag.trim_start_matches('v').trim().to_string();
    let release_url = value
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or("https://github.com/wellpopoff/V2T/releases")
        .to_string();
    let notes = value
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let empty = Vec::new();
    let assets = value
        .get("assets")
        .and_then(|v| v.as_array())
        .unwrap_or(&empty);
    let newer = version_gt(&latest_version, env!("CARGO_PKG_VERSION"));
    let mut info = None;
    if newer {
        if let Some(asset) = platform_asset(assets) {
            let asset_name = asset
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let asset_url = asset
                .get("browser_download_url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let asset_size = asset.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
            let sha256 = asset
                .get("digest")
                .and_then(|v| v.as_str())
                .and_then(|s| s.strip_prefix("sha256:"))
                .map(|s| s.to_string());
            let sha256_url = assets
                .iter()
                .find(|a| {
                    a.get("name").and_then(|v| v.as_str())
                        == Some(format!("{asset_name}.sha256").as_str())
                })
                .and_then(|a| a.get("browser_download_url"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            info = Some(UpdateInfo {
                version: latest_version.clone(),
                asset_name,
                asset_url,
                asset_size,
                sha256,
                sha256_url,
                release_url: release_url.clone(),
                notes,
            });
        }
    }
    Ok(CheckOutcome {
        latest_version,
        newer,
        info,
        release_url,
    })
}

// ---------------------------------------------------------------- SHA-256

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
    0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
    0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
    0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
    0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
    0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
    0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
    0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
    0xc67178f2,
];

struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Sha256 {
    fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c,
                0x1f83d9ab, 0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finalize(mut self) -> [u8; 32] {
        let bit_len = self.total_len.wrapping_mul(8);
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            for b in &mut self.buf[self.buf_len..64] {
                *b = 0;
            }
            let block = self.buf;
            self.compress(&block);
            self.buf_len = 0;
        }
        for b in &mut self.buf[self.buf_len..56] {
            *b = 0;
        }
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buf;
        self.compress(&block);
        let mut out = [0u8; 32];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }
}

pub fn sha256_file_hex(path: &Path) -> Result<String, String> {
    let mut file =
        File::open(path).map_err(|e| format!("Не удалось открыть {}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 128 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("Ошибка чтения {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut s = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut s, "{b:02x}");
    }
    Ok(s)
}

// ---------------------------------------------------------------- загрузка и установка

pub fn download_update_verified(
    info: &UpdateInfo,
    dest: &Path,
    progress: &(dyn Fn(u64, u64) + Sync),
    cancel: &AtomicBool,
) -> Result<(), String> {
    let client = make_client(None)?;
    let resp = client
        .get(&info.asset_url)
        .send()
        .map_err(|e| format!("Не удалось скачать обновление: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("Не удалось скачать обновление: HTTP {}", status.as_u16()));
    }
    let total = resp.content_length().unwrap_or(info.asset_size);
    let part = PathBuf::from(format!("{}.part", dest.display()));
    let _ = fs::remove_file(&part);
    let mut out =
        File::create(&part).map_err(|e| format!("Не удалось создать {}: {e}", part.display()))?;
    let mut reader = resp;
    let mut buf = vec![0u8; 256 * 1024];
    let mut done: u64 = 0;
    loop {
        if cancel.load(Ordering::Relaxed) {
            drop(out);
            let _ = fs::remove_file(&part);
            return Err("Отменено".into());
        }
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("Ошибка загрузки обновления: {e}"))?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])
            .map_err(|e| format!("Не удалось записать обновление: {e}"))?;
        done += n as u64;
        progress(done, total);
    }
    out.flush().ok();
    drop(out);
    if info.asset_size > 0 && done != info.asset_size {
        let _ = fs::remove_file(&part);
        return Err(format!(
            "Файл обновления скачан не полностью ({done} из {} байт)",
            info.asset_size
        ));
    }
    let _ = fs::remove_file(dest);
    fs::rename(&part, dest)
        .map_err(|e| format!("Не удалось сохранить обновление {}: {e}", dest.display()))?;

    // Проверка SHA-256 обязательна: digest из API релиза или ассет .sha256.
    let mut expected = info
        .sha256
        .as_deref()
        .map(|s| s.trim().to_string())
        .filter(|s| is_sha256_hex(s));
    let mut checksum_error: Option<String> = None;
    if expected.is_none() {
        match &info.sha256_url {
            Some(url) => match client.get(url).timeout(Duration::from_secs(20)).send() {
                Ok(resp) if resp.status().is_success() => match resp.text() {
                    Ok(text) => {
                        if let Some(tok) = text.split_whitespace().next().filter(|t| is_sha256_hex(t)) {
                            expected = Some(tok.to_string());
                        } else {
                            checksum_error = Some(format!(
                                "файл {} не содержит корректный SHA-256",
                                url
                            ));
                        }
                    }
                    Err(e) => {
                        checksum_error = Some(format!("не удалось прочитать {}: {e}", url));
                    }
                },
                Ok(resp) => {
                    checksum_error = Some(format!(
                        "не удалось скачать {}: HTTP {}",
                        url,
                        resp.status().as_u16()
                    ));
                }
                Err(e) => {
                    checksum_error = Some(format!("не удалось скачать {}: {e}", url));
                }
            },
            None => {
                checksum_error =
                    Some("в релизе отсутствует digest и ассет .sha256".to_string());
            }
        }
    }
    let Some(exp) = expected else {
        let _ = fs::remove_file(dest);
        return Err(format!(
            "Не удалось проверить контрольную сумму обновления: {}",
            checksum_error.unwrap_or_else(|| "SHA-256 отсутствует".into())
        ));
    };
    let actual = match sha256_file_hex(dest) {
        Ok(v) => v,
        Err(e) => {
            let _ = fs::remove_file(dest);
            return Err(e);
        }
    };
    if !actual.eq_ignore_ascii_case(&exp) {
        let _ = fs::remove_file(dest);
        return Err(format!(
            "Контрольная сумма обновления не совпадает (ожидалось {exp}, получено {actual})"
        ));
    }
    Ok(())
}

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())
}

#[cfg(windows)]
fn batch_escape_quoted(s: &str) -> String {
    s.replace('%', "%%")
}

#[cfg(windows)]
fn batch_escape_unquoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '%' => out.push_str("%%"),
            '^' | '&' | '|' | '<' | '>' | '(' | ')' => {
                out.push('^');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

pub fn apply_update(
    file: &Path,
    base_dir: &Path,
    log: &dyn Fn(&str),
) -> Result<ApplyResult, String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        let pid = std::process::id();
        let bat = std::env::temp_dir().join(format!("v2t-update-{pid}.bat"));
        let base_raw = base_dir.display().to_string();
        let base_d = batch_escape_unquoted(&base_raw);
        let base_q = batch_escape_quoted(&base_raw);
        let installer_q = batch_escape_quoted(&file.display().to_string());
        let exe_name = std::env::current_exe()
            .ok()
            .and_then(|p| p.file_name().map(|s| s.to_string_lossy().to_string()))
            .unwrap_or_else(|| "v2t.exe".to_string());
        let exe_q = batch_escape_quoted(&exe_name);
        let content = format!(
            "@echo off\r\npowershell -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -Command \"Wait-Process -Id {pid} -ErrorAction SilentlyContinue\"\r\n\"{installer_q}\" /S /D={base_d}\r\nif errorlevel 1 goto launch\r\ndel /f /q \"{installer_q}\" >nul 2>nul\r\n:launch\r\nstart \"\" \"{base_q}\\{exe_q}\"\r\ndel \"%~f0\" >nul 2>nul\r\n"
        );
        fs::write(&bat, content)
            .map_err(|e| format!("Не удалось создать скрипт обновления {}: {e}", bat.display()))?;
        let _ = log("Запуск установщика обновления после закрытия приложения…");
        Command::new("cmd")
            .args(["/D", "/C", "call"])
            .arg(&bat)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
            .spawn()
            .map_err(|e| format!("Не удалось запустить установщик обновления: {e}"))?;
        return Ok(ApplyResult::ExitForUpdate(
            "Установщик обновления запущен. Приложение закроется и V2T перезапустится автоматически.".into(),
        ));
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(file)
            .map_err(|e| format!("Не найден файл обновления {}: {e}", file.display()))?
            .permissions();
        perms.set_mode(0o755);
        fs::set_permissions(file, perms)
            .map_err(|e| format!("Не удалось сделать установщик исполняемым: {e}"))?;

        log("Установка обновления (это может занять несколько секунд)…");
        let output = Command::new(file)
            .arg("--text")
            .arg("--yes")
            .arg("--dir")
            .arg(base_dir)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("Не удалось запустить установщик обновления: {e}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            let details = if !stderr.trim().is_empty() {
                stderr.trim().to_string()
            } else {
                stdout.trim().to_string()
            };
            return Err(format!(
                "Установщик обновления завершился с ошибкой: {}",
                details.lines().rev().take(3).collect::<Vec<_>>().join(" ")
            ));
        }
        let _ = fs::remove_file(file);

        let launcher = if base_dir.join("v2t").is_file() {
            base_dir.join("v2t")
        } else {
            std::env::current_exe().map_err(|e| format!("Не удалось определить путь к V2T: {e}"))?
        };
        Command::new(&launcher)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| {
                format!(
                    "Обновление установлено, но не удалось перезапустить {}: {e}",
                    launcher.display()
                )
            })?;
        return Ok(ApplyResult::Restarted(
            "Обновление установлено. Запущена новая версия V2T.".into(),
        ));
    }

    #[cfg(target_os = "macos")]
    {
        let status = Command::new("open")
            .arg(file)
            .status()
            .map_err(|e| format!("Не удалось открыть установщик обновления: {e}"))?;
        if !status.success() {
            return Err("Не удалось открыть установщик обновления".into());
        }
        return Ok(ApplyResult::OpenedInstaller(format!(
            "Установщик обновления загружен и открыт: {}.\nЗавершите установку и перезапустите V2T.",
            file.display()
        )));
    }

    #[allow(unreachable_code)]
    Err("Автоматическая установка обновлений не поддерживается на этой платформе".into())
}

pub fn open_url(url: &str) {
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(url).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::Sha256;

    fn hex(data: &[u8]) -> String {
        let mut h = Sha256::new();
        h.update(data);
        let mut s = String::new();
        for b in h.finalize() {
            use std::fmt::Write as _;
            let _ = write!(&mut s, "{b:02x}");
        }
        s
    }

    #[test]
    fn sha256_vectors() {
        assert_eq!(
            hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }
}
