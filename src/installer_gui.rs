//! Графический установщик V2T для Linux (egui/eframe).
//! Запускается из self-extracting .run: `v2t.bin --installer-gui STAGE VERSION GLIBC_REQ [TARGET]`.
#![cfg(target_os = "linux")]

use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use eframe::egui::{
    self, Align, Color32, CornerRadius, FontFamily, FontId, Layout, Margin, RichText, Stroke,
};

use crate::download;
use crate::models::{self, ModelSpec};
use crate::paths;

const BG: Color32 = Color32::from_rgb(13, 17, 23);
const PANEL: Color32 = Color32::from_rgb(18, 23, 31);
const CARD: Color32 = Color32::from_rgb(23, 29, 39);
const CARD_HOVER: Color32 = Color32::from_rgb(31, 39, 52);
const INPUT_BG: Color32 = Color32::from_rgb(14, 19, 26);
const PANEL2: Color32 = Color32::from_rgb(33, 41, 54);
const FG: Color32 = Color32::from_rgb(232, 236, 243);
const MUTED: Color32 = Color32::from_rgb(142, 153, 171);
const ACCENT: Color32 = Color32::from_rgb(34, 197, 94);
const ACCENT_FG: Color32 = Color32::from_rgb(5, 22, 12);
const ERR: Color32 = Color32::from_rgb(248, 113, 113);
const WARN: Color32 = Color32::from_rgb(251, 191, 36);
const BORDER: Color32 = Color32::from_rgb(43, 53, 69);

const ICON_RGBA: &[u8] = include_bytes!("../assets/icon_128.rgba");

// ---------------------------------------------------------------- модель событий установки

pub struct InstallOutcome {
    pub target: PathBuf,
    pub models_installed: usize,
}

pub enum InstallEvent {
    Stage(String),
    Detail(String),
    Log(String),
    Progress(f32),
    Done(InstallOutcome),
    Error(String),
    Cancelled,
}

// ---------------------------------------------------------------- установка (без GUI)

fn home_dir() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/root".into()))
}

fn is_root() -> bool {
    std::process::Command::new("id")
        .arg("-u")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "0")
        .unwrap_or(false)
}

fn copy_entry(src: &Path, dst: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(src)
        .map_err(|e| format!("Не удалось прочитать {}: {e}", src.display()))?;
    if meta.is_dir() {
        fs::create_dir_all(dst)
            .map_err(|e| format!("Не удалось создать папку {}: {e}", dst.display()))?;
        let entries = fs::read_dir(src)
            .map_err(|e| format!("Не удалось прочитать папку {}: {e}", src.display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| e.to_string())?;
            copy_entry(&entry.path(), &dst.join(entry.file_name()))?;
        }
    } else if meta.file_type().is_symlink() {
        let link_target = fs::read_link(src).map_err(|e| e.to_string())?;
        let _ = fs::remove_file(dst);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        symlink(&link_target, dst).map_err(|e| format!("Симлинк {}: {e}", dst.display()))?;
    } else if meta.is_file() {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        if dst.exists() {
            if dst.is_dir() {
                let _ = fs::remove_dir_all(dst);
            } else {
                // Сначала удаляем старый файл: на Linux это позволяет заменить
                // даже запущенный в данный момент бинарник (unlink вместо ETXTBSY).
                let _ = fs::remove_file(dst);
            }
        }
        fs::copy(src, dst).map_err(|e| {
            format!(
                "Не удалось скопировать {} → {}: {e}",
                src.display(),
                dst.display()
            )
        })?;
    }
    Ok(())
}

fn make_executable(path: &Path) {
    if let Ok(meta) = fs::metadata(path) {
        let mut perms = meta.permissions();
        perms.set_mode(0o755);
        let _ = fs::set_permissions(path, perms);
    }
}

fn escape_desktop_exec(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
}

fn create_shortcuts(target: &Path) -> Result<(), String> {
    let (data_dir, bin_dir) = if is_root() {
        (PathBuf::from("/usr/share"), PathBuf::from("/usr/local/bin"))
    } else {
        let home = home_dir();
        let data = std::env::var("XDG_DATA_HOME")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local/share"));
        (data, home.join(".local/bin"))
    };
    let menu_dir = data_dir.join("applications");
    let icon_dir = data_dir.join("icons/hicolor/256x256/apps");
    fs::create_dir_all(&menu_dir)
        .map_err(|e| format!("Не удалось создать {}: {e}", menu_dir.display()))?;
    fs::create_dir_all(&icon_dir)
        .map_err(|e| format!("Не удалось создать {}: {e}", icon_dir.display()))?;
    fs::create_dir_all(&bin_dir)
        .map_err(|e| format!("Не удалось создать {}: {e}", bin_dir.display()))?;

    let icon_src = target.join("assets/v2t.png");
    if icon_src.is_file() {
        let _ = fs::copy(&icon_src, icon_dir.join("v2t.png"));
    }
    let exec = escape_desktop_exec(&target.join("v2t"));
    let desktop = format!(
        "[Desktop Entry]\nType=Application\nVersion=1.0\nName=V2T\nGenericName=Speech to Text\nComment=Офлайн-расшифровка видео и аудио в текст и субтитры\nExec=\"{exec}\" %F\nIcon=v2t\nTerminal=false\nCategories=AudioVideo;Audio;Video;Utility;\nMimeType=video/mp4;video/x-matroska;video/webm;video/quicktime;audio/mpeg;audio/x-wav;audio/flac;audio/ogg;audio/mp4;\nStartupNotify=true\n"
    );
    fs::write(menu_dir.join("v2t.desktop"), desktop)
        .map_err(|e| format!("Не удалось записать v2t.desktop: {e}"))?;

    let link = bin_dir.join("v2t");
    let _ = fs::remove_file(&link);
    symlink(target.join("v2t"), &link)
        .map_err(|e| format!("Не удалось создать симлинк {}: {e}", link.display()))?;

    if std::process::Command::new("update-desktop-database")
        .arg(&menu_dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_err()
    {
        // утилита необязательна
    }
    Ok(())
}

fn disable_gpu_in_config(target: &Path) {
    let path = target.join("config.json");
    let Ok(text) = fs::read_to_string(&path) else {
        return;
    };
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return;
    };
    if let Some(obj) = value.as_object_mut() {
        obj.insert("use_gpu".into(), serde_json::Value::Bool(false));
        if let Ok(out) = serde_json::to_string_pretty(&value) {
            let _ = fs::write(&path, out);
        }
    }
}

fn install_with_callback(
    stage: &Path,
    version: &str,
    target: &Path,
    model_ids: &[String],
    create_desktop: bool,
    has_vulkan: bool,
    cancel: &AtomicBool,
    emit: &(dyn Fn(InstallEvent) + Sync),
) {
    if !stage.is_dir() {
        emit(InstallEvent::Error(format!(
            "Не найдена папка компонентов установщика: {}",
            stage.display()
        )));
        return;
    }
    if let (Ok(a), Ok(b)) = (fs::canonicalize(stage), fs::canonicalize(target)) {
        if a == b {
            emit(InstallEvent::Error(
                "Папка установки не должна совпадать с временной папкой установщика.".into(),
            ));
            return;
        }
    }
    if let Err(e) = fs::create_dir_all(target) {
        emit(InstallEvent::Error(format!(
            "Не удалось создать папку установки {}: {e}",
            target.display()
        )));
        return;
    }
    let probe = target.join(format!(".v2t_probe_{}", std::process::id()));
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
        }
        Err(e) => {
            emit(InstallEvent::Error(format!(
                "Нет прав на запись в {}: {e}",
                target.display()
            )));
            return;
        }
    }

    emit(InstallEvent::Stage("Копирование файлов V2T…".into()));
    emit(InstallEvent::Progress(0.05));
    let existing_config = target.join("config.json").is_file();
    let entries = match fs::read_dir(stage) {
        Ok(e) => e,
        Err(e) => {
            emit(InstallEvent::Error(format!(
                "Не удалось прочитать {}: {e}",
                stage.display()
            )));
            return;
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                emit(InstallEvent::Error(e.to_string()));
                return;
            }
        };
        let name = entry.file_name();
        if name == "config.json" && existing_config {
            continue;
        }
        if cancel.load(Ordering::Relaxed) {
            emit(InstallEvent::Cancelled);
            return;
        }
        if let Err(e) = copy_entry(&entry.path(), &target.join(&name)) {
            emit(InstallEvent::Error(e));
            return;
        }
    }
    for exe in ["v2t", "v2t.bin", "bin/ffmpeg", "uninstall.sh"] {
        make_executable(&target.join(exe));
    }
    if !existing_config && !has_vulkan {
        disable_gpu_in_config(target);
    }
    let _ = fs::write(target.join("install.info"), format!("version={version}\n"));

    if create_desktop {
        emit(InstallEvent::Stage("Создание ярлыков…".into()));
        if let Err(e) = create_shortcuts(target) {
            emit(InstallEvent::Log(format!("Предупреждение: {e}")));
        }
    }
    // Все дальнейшие пути (models/logs/output) — относительно папки установки.
    paths::set_base_dir_override(Some(target.to_path_buf()));
    paths::ensure_dirs();

    let mut to_download: Vec<ModelSpec> = Vec::new();
    for id in model_ids {
        let Some(spec) = models::find_model(id) else {
            emit(InstallEvent::Log(format!("Неизвестная модель: {id}")));
            continue;
        };
        if spec.is_available() {
            emit(InstallEvent::Log(format!(
                "Модель {} уже установлена.",
                spec.id
            )));
        } else {
            to_download.push(spec);
        }
    }

    let mut installed = 0usize;
    let count = to_download.len();
    if count > 0 {
        let base_progress = 0.12_f64;
        let span = 0.86_f64;
        for (idx, spec) in to_download.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                emit(InstallEvent::Cancelled);
                return;
            }
            emit(InstallEvent::Stage(format!("Загрузка модели {}…", spec.id)));
            emit(InstallEvent::Log(format!(
                "Скачивание модели {} ({:.2} ГБ)…",
                spec.label,
                spec.size_mb / 1024.0
            )));
            let progress = |done: u64, total: u64| {
                let frac = if total > 0 {
                    (done as f64 / total as f64).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let overall = base_progress + span * ((idx as f64 + frac) / count as f64);
                emit(InstallEvent::Progress(overall as f32));
                emit(InstallEvent::Detail(format!(
                    "{} — {} / {}",
                    spec.id,
                    download::human_size(done),
                    download::human_size(total)
                )));
            };
            match download::download_model(spec, &progress, cancel) {
                Ok(()) => {
                    installed += 1;
                    emit(InstallEvent::Log(format!(
                        "Модель {} установлена.",
                        spec.id
                    )));
                }
                Err(e) => {
                    if cancel.load(Ordering::Relaxed) || e == "Отменено" {
                        emit(InstallEvent::Cancelled);
                    } else {
                        emit(InstallEvent::Error(format!(
                            "Не удалось скачать модель {}: {e}",
                            spec.id
                        )));
                    }
                    return;
                }
            }
        }
    }
    emit(InstallEvent::Progress(1.0));
    emit(InstallEvent::Stage("Готово".into()));
    emit(InstallEvent::Done(InstallOutcome {
        target: target.to_path_buf(),
        models_installed: installed,
    }));
}

// ---------------------------------------------------------------- проверки и утилиты

fn detect_vulkan_icd() -> bool {
    let xdg = std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".local/share"));
    let dirs = [
        PathBuf::from("/usr/share/vulkan/icd.d"),
        PathBuf::from("/etc/vulkan/icd.d"),
        PathBuf::from("/usr/local/share/vulkan/icd.d"),
        xdg.join("vulkan/icd.d"),
    ];
    for d in dirs {
        if let Ok(entries) = fs::read_dir(d) {
            for e in entries.flatten() {
                if e.path().extension().map(|x| x == "json").unwrap_or(false) {
                    return true;
                }
            }
        }
    }
    false
}

fn parse_version(s: &str) -> Vec<u32> {
    s.trim()
        .split(|c: char| !c.is_ascii_digit())
        .filter(|x| !x.is_empty())
        .filter_map(|x| x.parse::<u32>().ok())
        .collect()
}

fn version_ge(a: &str, b: &str) -> bool {
    let (va, vb) = (parse_version(a), parse_version(b));
    let n = va.len().max(vb.len());
    for i in 0..n {
        let x = va.get(i).copied().unwrap_or(0);
        let y = vb.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    true
}

fn current_glibc() -> Option<String> {
    if let Ok(out) = std::process::Command::new("getconf")
        .arg("GNU_LIBC_VERSION")
        .output()
    {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout);
            if let Some(v) = s.split_whitespace().nth(1) {
                return Some(v.to_string());
            }
        }
    }
    if let Ok(out) = std::process::Command::new("ldd").arg("--version").output() {
        let s = String::from_utf8_lossy(&out.stdout);
        if let Some(line) = s.lines().next() {
            if let Some(v) = line.split_whitespace().last() {
                return Some(v.to_string());
            }
        }
    }
    None
}

fn expand_path(input: &str) -> PathBuf {
    let home = home_dir();
    let mut p = input.trim().to_string();
    if p.is_empty() {
        return home.join(".local/opt/V2T");
    }
    if p == "~" {
        p = home.to_string_lossy().to_string();
    } else if let Some(rest) = p.strip_prefix("~/") {
        p = format!("{}/{}", home.display(), rest);
    }
    let path = PathBuf::from(&p);
    if path.is_absolute() {
        path
    } else {
        std::env::current_dir()
            .unwrap_or_default()
            .join(path)
    }
}

fn existing_ancestor(path: &Path) -> PathBuf {
    let mut p = path.to_path_buf();
    while !p.is_dir() {
        match p.parent() {
            Some(parent) if parent != p => p = parent.to_path_buf(),
            _ => break,
        }
    }
    p
}

fn free_space_kb(path: &Path) -> Option<u64> {
    let anc = existing_ancestor(path);
    let out = std::process::Command::new("df")
        .arg("-Pk")
        .arg(&anc)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().nth(1)?;
    line.split_whitespace().nth(3)?.parse::<u64>().ok()
}

fn dir_writable(path: &Path) -> bool {
    let anc = existing_ancestor(path);
    let probe = anc.join(format!(".v2t_probe_{}", std::process::id()));
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn dir_size_bytes(path: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if let Ok(meta) = fs::symlink_metadata(&p) {
                if meta.is_dir() {
                    total += dir_size_bytes(&p);
                } else if meta.is_file() {
                    total += meta.len();
                }
            }
        }
    }
    total
}

fn model_installed_in(target: &Path, spec: &ModelSpec) -> bool {
    spec.files.iter().all(|f| {
        let p = target.join("models").join(&f.local);
        p.is_file() && p.metadata().map(|m| m.len() > 0).unwrap_or(false)
    })
}

#[derive(Clone, Copy, PartialEq)]
enum CheckLevel {
    Ok,
    Warn,
    Error,
}

struct CheckItem {
    title: String,
    detail: String,
    level: CheckLevel,
}

fn build_checks(
    target: &Path,
    stage_bytes: u64,
    selected: &[ModelSpec],
    glibc_req: &str,
    has_vulkan: bool,
) -> Vec<CheckItem> {
    let mut items = Vec::new();
    items.push(CheckItem {
        title: "ОС и архитектура".into(),
        detail: "Linux x86_64".into(),
        level: CheckLevel::Ok,
    });
    match current_glibc() {
        Some(ver) => {
            if version_ge(&ver, glibc_req) {
                items.push(CheckItem {
                    title: "glibc".into(),
                    detail: format!("{ver} (требуется >= {glibc_req})"),
                    level: CheckLevel::Ok,
                });
            } else {
                items.push(CheckItem {
                    title: "glibc".into(),
                    detail: format!("{ver} — требуется >= {glibc_req}"),
                    level: CheckLevel::Error,
                });
            }
        }
        None => items.push(CheckItem {
            title: "glibc".into(),
            detail: format!("не удалось определить (требуется >= {glibc_req})"),
            level: CheckLevel::Error,
        }),
    }
    let writable = dir_writable(target);
    items.push(CheckItem {
        title: "Права на запись".into(),
        detail: if writable {
            format!("{}", existing_ancestor(target).display())
        } else {
            format!("нет прав на запись в {}", existing_ancestor(target).display())
        },
        level: if writable {
            CheckLevel::Ok
        } else {
            CheckLevel::Error
        },
    });
    let extra: u64 = selected
        .iter()
        .filter(|s| !model_installed_in(target, s))
        .map(|s| (s.size_mb * 1024.0 * 1024.0) as u64)
        .sum();
    let need_kb = (stage_bytes + extra) / 1024 + 65536;
    match free_space_kb(target) {
        Some(free_kb) if free_kb >= need_kb => items.push(CheckItem {
            title: "Свободное место".into(),
            detail: format!(
                "свободно {} МБ (нужно ~{} МБ)",
                free_kb / 1024,
                need_kb / 1024
            ),
            level: CheckLevel::Ok,
        }),
        Some(free_kb) => items.push(CheckItem {
            title: "Свободное место".into(),
            detail: format!(
                "недостаточно: свободно {} МБ, нужно ~{} МБ",
                free_kb / 1024,
                need_kb / 1024
            ),
            level: CheckLevel::Error,
        }),
        None => items.push(CheckItem {
            title: "Свободное место".into(),
            detail: "не удалось определить (df)".into(),
            level: CheckLevel::Warn,
        }),
    }
    items.push(CheckItem {
        title: "Графическое окружение".into(),
        detail: "Wayland/X11".into(),
        level: CheckLevel::Ok,
    });
    if has_vulkan {
        items.push(CheckItem {
            title: "Vulkan-драйвер".into(),
            detail: "найден — Whisper будет работать на GPU (Vulkan)".into(),
            level: CheckLevel::Ok,
        });
    } else {
        items.push(CheckItem {
            title: "Vulkan-драйвер".into(),
            detail: "не найден — Whisper будет работать на CPU (use_gpu=false); GigaAM всегда CPU".into(),
            level: CheckLevel::Warn,
        });
    }
    items
}

// ---------------------------------------------------------------- GUI

fn bold_family() -> FontFamily {
    FontFamily::Name("bold".into())
}

fn bold_font(size: f32) -> FontId {
    FontId::new(size, bold_family())
}

fn bold(text: &str, size: f32, color: Color32) -> RichText {
    RichText::new(text).font(bold_font(size)).color(color)
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let first_font = |cands: &[&str]| -> Option<Vec<u8>> {
        cands.iter().find_map(|p| fs::read(p).ok())
    };
    let regular = first_font(&[
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    ]);
    let bold_bytes = first_font(&[
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
    ]);
    let mono = first_font(&[
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        "/usr/share/fonts/dejavu-sans-mono-fonts/DejaVuSansMono.ttf",
    ]);
    let mut add = |name: &str, bytes: Vec<u8>, family: Option<FontFamily>| {
        fonts
            .font_data
            .insert(name.to_string(), Arc::new(egui::FontData::from_owned(bytes)));
        if let Some(family) = family {
            fonts
                .families
                .entry(family)
                .or_default()
                .insert(0, name.to_string());
        }
    };
    if let Some(b) = regular {
        add("regular", b, Some(FontFamily::Proportional));
    }
    if let Some(b) = mono {
        add("mono", b, Some(FontFamily::Monospace));
    }
    if let Some(b) = bold_bytes {
        add("bold_face", b, None);
        let mut chain = vec!["bold_face".to_string()];
        if fonts.font_data.contains_key("regular") {
            chain.push("regular".to_string());
        }
        fonts.families.insert(bold_family(), chain);
    } else {
        let base = fonts
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        fonts.families.insert(bold_family(), base);
    }
    ctx.set_fonts(fonts);
}

fn setup_style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(FG);
    visuals.panel_fill = BG;
    visuals.window_fill = BG;
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.noninteractive.bg_fill = CARD;
    visuals.widgets.inactive.bg_fill = PANEL2;
    visuals.widgets.inactive.weak_bg_fill = PANEL2;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, FG);
    visuals.widgets.hovered.bg_fill = CARD_HOVER;
    visuals.widgets.hovered.weak_bg_fill = CARD_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.active.bg_fill = ACCENT;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, ACCENT_FG);
    visuals.extreme_bg_color = INPUT_BG;
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(34, 197, 94, 70);
    ctx.set_visuals(visuals);
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(12.0, 7.0);
    ctx.set_style(style);
}

fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(12))
}

struct InstallerApp {
    stage: PathBuf,
    version: String,
    glibc_req: String,
    target_text: String,
    selected_models: HashSet<String>,
    create_shortcuts: bool,
    stage_bytes: u64,
    has_vulkan: bool,

    checks: Vec<CheckItem>,
    checks_key: String,

    busy: bool,
    cancel: Arc<AtomicBool>,
    rx: Option<mpsc::Receiver<InstallEvent>>,
    stage_text: String,
    detail: String,
    progress: f32,
    logs: String,
    finished: Option<(PathBuf, usize)>,
    error: Option<String>,
    cancelled: bool,
    launched: bool,

    icon_tex: egui::TextureHandle,
}

impl InstallerApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        stage: PathBuf,
        version: String,
        glibc_req: String,
        target_text: String,
    ) -> Self {
        setup_fonts(&cc.egui_ctx);
        setup_style(&cc.egui_ctx);
        let icon_tex = cc.egui_ctx.load_texture(
            "installer_icon",
            egui::ColorImage::from_rgba_unmultiplied([128, 128], ICON_RGBA),
            egui::TextureOptions::LINEAR,
        );
        let stage_bytes = dir_size_bytes(&stage);
        let has_vulkan = detect_vulkan_icd();
        Self {
            stage,
            version,
            glibc_req,
            target_text,
            selected_models: HashSet::new(),
            create_shortcuts: true,
            stage_bytes,
            has_vulkan,
            checks: Vec::new(),
            checks_key: String::new(),
            busy: false,
            cancel: Arc::new(AtomicBool::new(false)),
            rx: None,
            stage_text: "Готов к установке".into(),
            detail: String::new(),
            progress: 0.0,
            logs: String::new(),
            finished: None,
            error: None,
            cancelled: false,
            launched: false,
            icon_tex,
        }
    }

    fn target_path(&self) -> PathBuf {
        expand_path(&self.target_text)
    }

    fn selected_specs(&self) -> Vec<ModelSpec> {
        models::models()
            .into_iter()
            .filter(|m| m.id != "gigaam-v4" && self.selected_models.contains(&m.id))
            .collect()
    }

    fn refresh_checks(&mut self, ctx: &egui::Context) {
        let target = self.target_path();
        let selected = self.selected_specs();
        let mut key = target.to_string_lossy().to_string();
        for s in &selected {
            key.push('|');
            key.push_str(&s.id);
        }
        key.push_str(if self.has_vulkan { "|v" } else { "|c" });
        if key != self.checks_key {
            self.checks = build_checks(
                &target,
                self.stage_bytes,
                &selected,
                &self.glibc_req,
                self.has_vulkan,
            );
            self.checks_key = key;
            ctx.request_repaint();
        }
    }

    fn has_blocking_errors(&self) -> bool {
        self.checks
            .iter()
            .any(|c| c.level == CheckLevel::Error)
    }

    fn start_install(&mut self, ctx: &egui::Context) {
        if self.busy {
            return;
        }
        let target = self.target_path();
        if target.as_os_str().is_empty() {
            self.error = Some("Укажите путь установки.".into());
            return;
        }
        if let Err(e) = fs::create_dir_all(&target) {
            self.error = Some(format!(
                "Не удалось создать папку установки {}: {e}",
                target.display()
            ));
            return;
        }
        let probe = target.join(format!(".v2t_probe_{}", std::process::id()));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&probe)
        {
            Ok(_) => {
                let _ = fs::remove_file(&probe);
            }
            Err(e) => {
                self.error = Some(format!(
                    "Нет прав на запись в {}: {e}",
                    target.display()
                ));
                return;
            }
        }

        self.busy = true;
        self.error = None;
        self.cancelled = false;
        self.finished = None;
        self.launched = false;
        self.progress = 0.0;
        self.stage_text = "Подготовка…".into();
        self.detail.clear();
        self.logs.clear();
        self.cancel = Arc::new(AtomicBool::new(false));
        let cancel = self.cancel.clone();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);

        let stage = self.stage.clone();
        let version = self.version.clone();
        let models = self.selected_specs();
        let model_ids: Vec<String> = models.iter().map(|s| s.id.clone()).collect();
        let desktop = self.create_shortcuts;
        let has_vulkan = self.has_vulkan;
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let emit = |ev: InstallEvent| {
                let _ = tx.send(ev);
                ctx2.request_repaint();
            };
            install_with_callback(
                &stage,
                &version,
                &target,
                &model_ids,
                desktop,
                has_vulkan,
                &cancel,
                &emit,
            );
        });
    }

    fn poll_events(&mut self) {
        let mut events = Vec::new();
        if let Some(rx) = &self.rx {
            while let Ok(ev) = rx.try_recv() {
                events.push(ev);
            }
        }
        for ev in events {
            match ev {
                InstallEvent::Stage(s) => self.stage_text = s,
                InstallEvent::Detail(s) => self.detail = s,
                InstallEvent::Log(s) => {
                    self.logs.push_str(&s);
                    self.logs.push('\n');
                }
                InstallEvent::Progress(p) => self.progress = p.clamp(0.0, 1.0),
                InstallEvent::Done(outcome) => {
                    self.busy = false;
                    self.stage_text = "Готово".into();
                    self.progress = 1.0;
                    self.finished = Some((outcome.target, outcome.models_installed));
                    self.rx = None;
                }
                InstallEvent::Error(e) => {
                    self.busy = false;
                    self.error = Some(e);
                    self.stage_text = "Ошибка".into();
                    self.rx = None;
                }
                InstallEvent::Cancelled => {
                    self.busy = false;
                    self.cancelled = true;
                    self.stage_text = "Отменено".into();
                    self.rx = None;
                }
            }
        }
    }

    fn launch_app(&mut self) {
        if let Some((target, _)) = &self.finished {
            let wrapper = target.join("v2t");
            if let Err(e) = std::process::Command::new(&wrapper)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
            {
                self.error = Some(format!("Не удалось запустить {}: {e}", wrapper.display()));
            } else {
                self.launched = true;
            }
        }
    }

}

fn ui_card(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(bold(title, 11.5, MUTED));
        ui.add_space(4.0);
        add(ui);
    });
}

impl eframe::App for InstallerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_events();
        if self.busy {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        self.refresh_checks(ctx);

        egui::TopBottomPanel::top("top")
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(Margin::symmetric(16, 10)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::Image::new((self.icon_tex.id(), egui::vec2(40.0, 40.0))));
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.label(bold("Установка V2T", 20.0, FG));
                        ui.label(
                            RichText::new(format!(
                                "Версия {} · офлайн-расшифровка видео и аудио в текст",
                                self.version
                            ))
                            .size(11.5)
                            .color(MUTED),
                        );
                    });
                });
            });

        egui::TopBottomPanel::bottom("bottom")
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(Margin::symmetric(16, 10)),
            )
            .show(ctx, |ui| {
                if self.busy {
                    ui.horizontal(|ui| {
                        ui.label(bold(&self.stage_text, 13.0, FG));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let pct = (self.progress * 100.0).round() as i32;
                            ui.label(bold(&format!("{pct}%"), 15.0, ACCENT));
                        });
                    });
                    ui.add_space(4.0);
                    let (rect, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 10.0),
                        egui::Sense::hover(),
                    );
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(5), INPUT_BG);
                    if self.progress > 0.0 {
                        let w = (rect.width() * self.progress).clamp(4.0, rect.width());
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(rect.min, egui::vec2(w, rect.height())),
                            CornerRadius::same(5),
                            ACCENT,
                        );
                    }
                    if !self.detail.is_empty() {
                        ui.add_space(2.0);
                        ui.label(RichText::new(&self.detail).size(11.5).color(MUTED));
                    }
                    ui.add_space(6.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(bold("Отменить", 13.0, FG))
                                    .fill(PANEL2)
                                    .stroke(Stroke::new(1.0_f32, BORDER))
                                    .corner_radius(CornerRadius::same(8))
                                    .min_size(egui::vec2(120.0, 34.0)),
                            )
                            .clicked()
                        {
                            self.cancel.store(true, Ordering::Relaxed);
                            self.stage_text = "Отмена…".into();
                        }
                    });
                } else if let Some((target, models_count)) = self.finished.clone() {
                    ui.label(bold("V2T установлен", 15.0, ACCENT));
                    ui.label(
                        RichText::new(format!("Папка установки: {}", target.display()))
                            .size(12.0)
                            .color(FG),
                    );
                    ui.label(
                        RichText::new(if models_count > 0 {
                            format!("Дополнительно скачано моделей: {models_count}")
                        } else {
                            "Модель GigaAM-v4 установлена. Другие модели можно скачать из интерфейса."
                                .to_string()
                        })
                        .size(11.5)
                        .color(MUTED),
                    );
                    if self.launched {
                        ui.label(RichText::new("V2T запущен.").size(11.5).color(ACCENT));
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new(bold("Запустить V2T", 13.0, ACCENT_FG))
                                    .fill(ACCENT)
                                    .stroke(Stroke::new(1.0_f32, ACCENT))
                                    .corner_radius(CornerRadius::same(8))
                                    .min_size(egui::vec2(160.0, 36.0)),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            self.launch_app();
                        }
                        if ui
                            .add(
                                egui::Button::new(bold("Закрыть", 13.0, FG))
                                    .fill(PANEL2)
                                    .stroke(Stroke::new(1.0_f32, BORDER))
                                    .corner_radius(CornerRadius::same(8))
                                    .min_size(egui::vec2(110.0, 36.0)),
                            )
                            .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                    if let Some(e) = &self.error {
                        ui.add_space(2.0);
                        ui.label(RichText::new(e).size(11.5).color(ERR));
                    }
                } else {
                    if let Some(e) = &self.error {
                        ui.label(RichText::new(format!("Ошибка: {e}")).size(12.0).color(ERR));
                    } else if self.cancelled {
                        ui.label(
                            RichText::new("Установка отменена. Можно повторить.")
                                .size(12.0)
                                .color(WARN),
                        );
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let can_install = !self.has_blocking_errors();
                        let install_label = if self.error.is_some() || self.cancelled {
                            "Повторить"
                        } else {
                            "Установить"
                        };
                        if ui
                            .add_enabled(
                                can_install,
                                egui::Button::new(bold(install_label, 14.0, ACCENT_FG))
                                    .fill(if can_install { ACCENT } else { PANEL2 })
                                    .stroke(Stroke::new(
                                        1.0_f32,
                                        if can_install { ACCENT } else { BORDER },
                                    ))
                                    .corner_radius(CornerRadius::same(8))
                                    .min_size(egui::vec2(180.0, 38.0)),
                            )
                            .clicked()
                        {
                            self.start_install(ctx);
                        }
                        if ui
                            .add(
                                egui::Button::new(bold("Закрыть", 13.0, FG))
                                    .fill(PANEL2)
                                    .stroke(Stroke::new(1.0_f32, BORDER))
                                    .corner_radius(CornerRadius::same(8))
                                    .min_size(egui::vec2(110.0, 38.0)),
                            )
                            .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        if !can_install {
                            ui.label(
                                RichText::new("Устраните ошибки в проверке требований")
                                    .size(11.5)
                                    .color(ERR),
                            );
                        }
                    });
                }
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(Margin::symmetric(16, 8)))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("installer_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui_card(ui, "ПУТЬ УСТАНОВКИ", |ui| {
                            ui.horizontal(|ui| {
                                let entry_w = (ui.available_width() - 104.0).max(120.0);
                                ui.add_enabled(
                                    !self.busy,
                                    egui::TextEdit::singleline(&mut self.target_text)
                                        .hint_text("Путь для установки")
                                        .desired_width(entry_w),
                                );
                                if ui
                                    .add_enabled(
                                        !self.busy,
                                        egui::Button::new(bold("Обзор…", 12.5, if self.busy { MUTED } else { FG }))
                                            .fill(PANEL2)
                                            .stroke(Stroke::new(1.0_f32, BORDER))
                                            .corner_radius(CornerRadius::same(8))
                                            .min_size(egui::vec2(84.0, 30.0)),
                                    )
                                    .clicked()
                                {
                                    let mut dlg = rfd::FileDialog::new()
                                        .set_title("Выберите папку установки");
                                    let cur = self.target_path();
                                    if let Some(parent) = existing_ancestor(&cur).parent() {
                                        if parent.is_dir() {
                                            dlg = dlg.set_directory(parent);
                                        }
                                    }
                                    if let Some(dir) = dlg.pick_folder() {
                                        self.target_text = dir.to_string_lossy().to_string();
                                    }
                                }
                            });
                            ui.label(
                                RichText::new(format!(
                                    "По умолчанию: {}/.local/opt/V2T · установка без прав root",
                                    home_dir().display()
                                ))
                                .size(11.0)
                                .color(MUTED),
                            );
                        });
                        ui.add_space(6.0);

                        ui_card(ui, "ПРОВЕРКА ТРЕБОВАНИЙ", |ui| {
                            for item in &self.checks {
                                let (mark, color) = match item.level {
                                    CheckLevel::Ok => ("[OK]", ACCENT),
                                    CheckLevel::Warn => ("[!]", WARN),
                                    CheckLevel::Error => ("[X]", ERR),
                                };
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(bold(mark, 11.5, color));
                                    ui.label(bold(&item.title, 12.0, FG));
                                    ui.label(RichText::new(&item.detail).size(11.5).color(MUTED));
                                });
                            }
                        });
                        ui.add_space(6.0);

                        ui_card(ui, "МОДЕЛИ", |ui| {
                            let target = self.target_path();
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(
                                        "GigaAM-v4 CTC (RU/EN) — 0,23 ГБ и VAD Silero · в комплекте",
                                    )
                                    .size(12.5)
                                    .color(FG),
                                );
                                ui.label(
                                    RichText::new("· включена в установщик")
                                        .size(11.0)
                                        .color(ACCENT),
                                );
                            });
                            ui.label(
                                RichText::new(
                                    "Отметьте дополнительные модели — они будут скачаны с HuggingFace при установке:",
                                )
                                .size(11.0)
                                .color(MUTED),
                            );
                            ui.add_space(2.0);
                            let all = models::models();
                            egui::ScrollArea::vertical()
                                .id_salt("installer_models")
                                .max_height(230.0)
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    for spec in all {
                                        if spec.id == "gigaam-v4" {
                                            continue;
                                        }
                                        let installed = model_installed_in(&target, &spec);
                                        let size_gb = spec.size_mb / 1024.0;
                                        if installed {
                                            ui.horizontal_wrapped(|ui| {
                                                ui.label(
                                                    RichText::new(format!("✓ {}", spec.label))
                                                        .size(12.5)
                                                        .color(MUTED),
                                                );
                                                ui.label(
                                                    RichText::new("уже установлена")
                                                        .size(11.0)
                                                        .color(ACCENT),
                                                );
                                            });
                                        } else {
                                            let mut checked = self.selected_models.contains(&spec.id);
                                            let resp = ui.add_enabled(
                                                !self.busy,
                                                egui::Checkbox::new(
                                                    &mut checked,
                                                    RichText::new(format!(
                                                        "{} — {:.2} ГБ",
                                                        spec.label, size_gb
                                                    ))
                                                    .size(12.5)
                                                    .color(FG),
                                                ),
                                            );
                                            if resp.changed() {
                                                if checked {
                                                    self.selected_models.insert(spec.id.clone());
                                                } else {
                                                    self.selected_models.remove(&spec.id);
                                                }
                                            }
                                            ui.label(
                                                RichText::new(spec.description)
                                                    .size(10.5)
                                                    .color(MUTED),
                                            );
                                        }
                                    }
                                });
                        });
                        ui.add_space(6.0);

                        ui_card(ui, "ДОПОЛНИТЕЛЬНО", |ui| {
                            ui.add_enabled(
                                !self.busy,
                                egui::Checkbox::new(
                                    &mut self.create_shortcuts,
                                    RichText::new("Создать ярлык в меню приложений и команду v2t")
                                        .size(12.5)
                                        .color(FG),
                                ),
                            );
                            if !self.logs.trim().is_empty() {
                                ui.add_space(4.0);
                                ui.label(bold("ЖУРНАЛ", 11.0, MUTED));
                                egui::Frame::new()
                                    .fill(INPUT_BG)
                                    .stroke(Stroke::new(1.0_f32, BORDER))
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(Margin::same(8))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        egui::ScrollArea::vertical()
                                            .id_salt("installer_log")
                                            .max_height(90.0)
                                            .auto_shrink([false, true])
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new(self.logs.trim_end())
                                                        .font(FontId::new(11.0, FontFamily::Monospace))
                                                        .size(11.0)
                                                        .color(Color32::from_rgb(166, 178, 196)),
                                                );
                                            });
                                    });
                            }
                        });
                    });
            });
    }
}

pub fn run_gui(
    stage: PathBuf,
    version: String,
    glibc_req: String,
    prefill_target: Option<String>,
) -> i32 {
    let target_text = prefill_target
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            format!("{}/.local/opt/V2T", home_dir().display())
        });
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("V2T — установка")
            .with_inner_size([780.0, 760.0])
            .with_min_inner_size([680.0, 620.0]),
        centered: true,
        ..Default::default()
    };
    let result = eframe::run_native(
        "V2T — установка",
        options,
        Box::new(move |cc| {
            Ok(Box::new(InstallerApp::new(
                cc,
                stage,
                version,
                glibc_req,
                target_text,
            )) as Box<dyn eframe::App>)
        }),
    );
    match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("Ошибка запуска графического установщика: {e}");
            1
        }
    }
}

/// Неинтерактивный режим установки (используется для автотестов/диагностики).
pub fn run_cli(
    stage: &Path,
    version: &str,
    target: &Path,
    model_ids: &[String],
) -> i32 {
    let cancel = AtomicBool::new(false);
    let failed = AtomicBool::new(false);
    let emit = |ev: InstallEvent| match ev {
        InstallEvent::Stage(s) => println!("==> {s}"),
        InstallEvent::Log(s) => println!("{s}"),
        InstallEvent::Detail(_) | InstallEvent::Progress(_) => {}
        InstallEvent::Done(o) => {
            println!("Готово: {}", o.target.display());
            println!(
                "Дополнительно скачано моделей: {}",
                o.models_installed
            );
        }
        InstallEvent::Error(e) => {
            eprintln!("ОШИБКА: {e}");
            failed.store(true, Ordering::Relaxed);
        }
        InstallEvent::Cancelled => {
            eprintln!("Отменено.");
            failed.store(true, Ordering::Relaxed);
        }
    };
    install_with_callback(
        stage,
        version,
        target,
        model_ids,
        true,
        detect_vulkan_icd(),
        &cancel,
        &emit,
    );
    if failed.load(Ordering::Relaxed) {
        1
    } else {
        0
    }
}
