//! Графический интерфейс V2T (egui / eframe) — тёмная, светлая и системная темы.
use std::cell::Cell;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Instant;

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Layout, Margin,
    Rect, RichText, Sense, Stroke, TextStyle,
};

use crate::audio::{self, FileInfo};
use crate::config::Config;
use crate::engine::WhisperEngine;
use crate::gpu::GpuInfo;
use crate::models::{self, EngineKind, ModelSpec};
use crate::worker::{self, DonePayload, Event};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    Dark,
    Light,
    System,
}

impl ThemeMode {
    pub fn from_config(value: &str) -> Self {
        match value {
            "dark" => Self::Dark,
            "light" => Self::Light,
            _ => Self::System,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::System => "system",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Dark => "Тёмная",
            Self::Light => "Светлая",
            Self::System => "Системная",
        }
    }

    fn preference(self) -> egui::ThemePreference {
        match self {
            Self::Dark => egui::ThemePreference::Dark,
            Self::Light => egui::ThemePreference::Light,
            Self::System => egui::ThemePreference::System,
        }
    }

    fn viewport_theme(self) -> egui::viewport::SystemTheme {
        match self {
            Self::Dark => egui::viewport::SystemTheme::Dark,
            Self::Light => egui::viewport::SystemTheme::Light,
            Self::System => egui::viewport::SystemTheme::SystemDefault,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Palette {
    bg: Color32,
    panel: Color32,
    card: Color32,
    card_hover: Color32,
    input_bg: Color32,
    panel2: Color32,
    fg: Color32,
    muted: Color32,
    accent: Color32,
    accent_hover: Color32,
    accent_dark: Color32,
    accent_fg: Color32,
    err: Color32,
    warn: Color32,
    border: Color32,
    accent_soft: Color32,
    accent_soft_strong: Color32,
    accent_disabled_bg: Color32,
    accent_pressed: Color32,
    disabled_fg: Color32,
    soft_pressed: Color32,
    warn_soft: Color32,
    info: Color32,
    info_soft: Color32,
    placeholder: Color32,
    log_text: Color32,
    track_bg: Color32,
    selection_stroke: Color32,
}

impl Palette {
    fn dark() -> Self {
        Self {
            bg: Color32::from_rgb(13, 17, 23),
            panel: Color32::from_rgb(18, 23, 31),
            card: Color32::from_rgb(23, 29, 39),
            card_hover: Color32::from_rgb(31, 39, 52),
            input_bg: Color32::from_rgb(14, 19, 26),
            panel2: Color32::from_rgb(33, 41, 54),
            fg: Color32::from_rgb(232, 236, 243),
            muted: Color32::from_rgb(142, 153, 171),
            accent: Color32::from_rgb(34, 197, 94),
            accent_hover: Color32::from_rgb(52, 211, 110),
            accent_dark: Color32::from_rgb(22, 163, 74),
            accent_fg: Color32::from_rgb(5, 22, 12),
            err: Color32::from_rgb(248, 113, 113),
            warn: Color32::from_rgb(251, 191, 36),
            border: Color32::from_rgb(43, 53, 69),
            accent_soft: Color32::from_rgba_unmultiplied(34, 197, 94, 26),
            accent_soft_strong: Color32::from_rgba_unmultiplied(34, 197, 94, 34),
            accent_disabled_bg: Color32::from_rgb(31, 43, 36),
            accent_pressed: Color32::from_rgb(21, 146, 68),
            disabled_fg: Color32::from_rgb(104, 122, 110),
            soft_pressed: Color32::from_rgb(24, 32, 43),
            warn_soft: Color32::from_rgba_unmultiplied(251, 191, 36, 22),
            info: Color32::from_rgb(125, 211, 252),
            info_soft: Color32::from_rgba_unmultiplied(56, 189, 248, 26),
            placeholder: Color32::from_rgb(106, 117, 136),
            log_text: Color32::from_rgb(166, 178, 196),
            track_bg: Color32::from_rgb(14, 19, 26),
            selection_stroke: Color32::WHITE,
        }
    }

    fn light() -> Self {
        Self {
            bg: Color32::from_rgb(243, 245, 249),
            panel: Color32::from_rgb(255, 255, 255),
            card: Color32::from_rgb(255, 255, 255),
            card_hover: Color32::from_rgb(238, 242, 247),
            input_bg: Color32::from_rgb(255, 255, 255),
            panel2: Color32::from_rgb(233, 238, 244),
            fg: Color32::from_rgb(24, 35, 48),
            muted: Color32::from_rgb(88, 103, 120),
            accent: Color32::from_rgb(21, 128, 61),
            accent_hover: Color32::from_rgb(22, 163, 74),
            accent_dark: Color32::from_rgb(22, 101, 52),
            accent_fg: Color32::WHITE,
            err: Color32::from_rgb(185, 28, 28),
            warn: Color32::from_rgb(146, 64, 14),
            border: Color32::from_rgb(203, 213, 225),
            accent_soft: Color32::from_rgba_unmultiplied(21, 128, 61, 22),
            accent_soft_strong: Color32::from_rgba_unmultiplied(21, 128, 61, 34),
            accent_disabled_bg: Color32::from_rgb(226, 232, 240),
            accent_pressed: Color32::from_rgb(20, 83, 45),
            disabled_fg: Color32::from_rgb(148, 163, 184),
            soft_pressed: Color32::from_rgb(219, 229, 240),
            warn_soft: Color32::from_rgba_unmultiplied(217, 119, 6, 24),
            info: Color32::from_rgb(3, 105, 161),
            info_soft: Color32::from_rgba_unmultiplied(2, 132, 199, 24),
            placeholder: Color32::from_rgb(100, 116, 139),
            log_text: Color32::from_rgb(51, 65, 85),
            track_bg: Color32::from_rgb(226, 232, 240),
            selection_stroke: Color32::WHITE,
        }
    }
}

thread_local! {
    static ACTIVE_PALETTE: Cell<Palette> = Cell::new(Palette::dark());
}

fn pal() -> Palette {
    ACTIVE_PALETTE.with(|cell| cell.get())
}

fn set_active_palette(palette: Palette) {
    ACTIVE_PALETTE.with(|cell| cell.set(palette));
}

fn palette_for(theme: egui::Theme) -> Palette {
    match theme {
        egui::Theme::Dark => Palette::dark(),
        egui::Theme::Light => Palette::light(),
    }
}

fn resolved_theme(ctx: &egui::Context, mode: ThemeMode) -> egui::Theme {
    match mode {
        ThemeMode::Dark => egui::Theme::Dark,
        ThemeMode::Light => egui::Theme::Light,
        ThemeMode::System => ctx.system_theme().unwrap_or(egui::Theme::Dark),
    }
}

fn apply_theme(ctx: &egui::Context, mode: ThemeMode) -> egui::Theme {
    ctx.set_theme(mode.preference());
    let resolved = resolved_theme(ctx, mode);
    set_active_palette(palette_for(resolved));
    ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(mode.viewport_theme()));
    resolved
}

const ICON_RGBA: &[u8] = include_bytes!("../assets/icon_128.rgba");

const LANGUAGES: &[(&str, &str)] = &[
    ("auto", "Автоопределение"),
    ("ru", "Русский"),
    ("en", "English"),
    ("uk", "Українська"),
    ("de", "Deutsch"),
    ("fr", "Français"),
    ("es", "Español"),
    ("it", "Italiano"),
    ("pt", "Português"),
    ("pl", "Polski"),
    ("tr", "Türkçe"),
    ("zh", "中文"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("ar", "العربية"),
    ("hi", "हिन्दी"),
    ("kk", "Қазақша"),
    ("ky", "Кыргызча"),
    ("uz", "Oʻzbekcha"),
    ("be", "Беларуская"),
    ("ba", "Башҡортса"),
    ("ka", "ქართული"),
    ("hy", "Հայերեն"),
    ("ro", "Română"),
    ("tk", "Türkmençe"),
    ("az", "Azərbaycanca"),
    ("tg", "Тоҷикӣ"),
    ("nl", "Nederlands"),
    ("tt", "Татарча"),
];

fn lang_label(code: &str) -> &'static str {
    LANGUAGES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or("Автоопределение")
}

fn bold_family() -> FontFamily {
    FontFamily::Name("bold".into())
}

fn bold_font(size: f32) -> FontId {
    FontId::new(size, bold_family())
}

fn bold(text: &str, size: f32, color: Color32) -> RichText {
    RichText::new(text).font(bold_font(size)).color(color)
}

type FontSet = (Option<Vec<u8>>, Option<Vec<u8>>, Option<Vec<u8>>);

fn first_font(candidates: &[&str]) -> Option<Vec<u8>> {
    candidates
        .iter()
        .find_map(|path| std::fs::read(path).ok())
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    #[cfg(target_os = "windows")]
    let (regular, bold, mono): FontSet = (
        std::fs::read(r"C:\Windows\Fonts\segoeui.ttf").ok(),
        std::fs::read(r"C:\Windows\Fonts\segoeuib.ttf").ok(),
        std::fs::read(r"C:\Windows\Fonts\consola.ttf").ok(),
    );

    #[cfg(not(target_os = "windows"))]
    let (regular, bold, mono): FontSet = (
        first_font(&[
            // Fedora / RHEL
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
            "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/noto/NotoSans-Regular.ttf",
            // Debian / Ubuntu
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            // Arch
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            // macOS
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "/System/Library/Fonts/Helvetica.ttc",
        ]),
        first_font(&[
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/google-noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
            "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
            "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
        ]),
        first_font(&[
            "/usr/share/fonts/dejavu-sans-mono-fonts/DejaVuSansMono.ttf",
            "/usr/share/fonts/google-noto/NotoSansMono-Regular.ttf",
            "/usr/share/fonts/noto/NotoSansMono-Regular.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
            "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
            "/System/Library/Fonts/Supplemental/Courier New.ttf",
        ]),
    );

    let mut add_font = |name: &str, bytes: Vec<u8>, family: Option<egui::FontFamily>| {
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

    if let Some(bytes) = regular {
        add_font("regular", bytes, Some(FontFamily::Proportional));
    }
    if let Some(bytes) = mono {
        add_font("mono", bytes, Some(FontFamily::Monospace));
    }
    if let Some(bytes) = bold {
        add_font("bold_face", bytes, None);
        let regular_name = if fonts.font_data.contains_key("regular") {
            Some("regular".to_string())
        } else {
            None
        };
        let mut chain = vec!["bold_face".to_string()];
        if let Some(r) = regular_name {
            chain.push(r);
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

fn build_visuals(p: &Palette, dark: bool) -> egui::Visuals {
    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.override_text_color = Some(p.fg);
    visuals.panel_fill = p.bg;
    visuals.window_fill = p.card;
    visuals.window_stroke = Stroke::new(1.0_f32, p.border);
    visuals.extreme_bg_color = p.input_bg;
    visuals.faint_bg_color = p.card;
    visuals.code_bg_color = p.input_bg;
    visuals.window_corner_radius = CornerRadius::same(14);
    visuals.menu_corner_radius = CornerRadius::same(10);
    if dark {
        visuals.selection.bg_fill = p.accent_dark;
        visuals.selection.stroke = Stroke::new(1.0_f32, p.selection_stroke);
    } else {
        visuals.selection.bg_fill = p.accent_soft_strong;
        visuals.selection.stroke = Stroke::new(1.0_f32, p.accent);
    }
    visuals.error_fg_color = p.err;
    visuals.warn_fg_color = p.warn;
    visuals.hyperlink_color = p.accent;

    visuals.widgets.inactive.bg_fill = p.panel2;
    visuals.widgets.inactive.weak_bg_fill = p.panel2;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.fg);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);

    visuals.widgets.hovered.bg_fill = p.card_hover;
    visuals.widgets.hovered.weak_bg_fill = p.card_hover;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.fg);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);

    visuals.widgets.active.bg_fill = p.accent;
    visuals.widgets.active.weak_bg_fill = p.accent;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.accent_fg);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.accent_hover);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);

    visuals.widgets.open.bg_fill = p.panel2;
    visuals.widgets.open.weak_bg_fill = p.panel2;
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, p.fg);
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.open.corner_radius = CornerRadius::same(8);

    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.fg);
    visuals
}

fn setup_style(ctx: &egui::Context) {
    ctx.set_visuals_of(egui::Theme::Dark, build_visuals(&Palette::dark(), true));
    ctx.set_visuals_of(egui::Theme::Light, build_visuals(&Palette::light(), false));

    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(10.0, 6.0);
        style.spacing.button_padding = egui::vec2(12.0, 7.0);
        style.spacing.interact_size = egui::vec2(40.0, 32.0);
        style.spacing.scroll = egui::style::ScrollStyle::solid();
        style.text_styles.insert(TextStyle::Heading, FontId::new(22.0, bold_family()));
        style.text_styles.insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
        style.text_styles.insert(TextStyle::Button, FontId::new(13.5, FontFamily::Proportional));
        style.text_styles.insert(TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace));
        style.text_styles.insert(TextStyle::Small, FontId::new(11.5, FontFamily::Proportional));
    });
}

fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(pal().card)
        .stroke(Stroke::new(1.0_f32, pal().border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(12))
}

fn section_title(ui: &mut egui::Ui, title: &str) {
    ui.label(bold(title, 11.5, pal().muted));
}

fn pill(ui: &mut egui::Ui, text: &str, color: Color32, bg: Color32) {
    egui::Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(9, 4))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.5).font(bold_font(11.5)).color(color));
        });
}

fn accent_button(
    ui: &mut egui::Ui,
    text: &str,
    enabled: bool,
    width: Option<f32>,
    height: f32,
) -> egui::Response {
    let fg = if enabled { pal().accent_fg } else { pal().disabled_fg };
    let font = bold_font(if height >= 40.0 { 15.0 } else { 12.5 });
    let galley = ui.painter().layout_no_wrap(text.to_string(), font.clone(), fg);
    let natural = galley.size().x + 30.0;
    let w = width.unwrap_or(natural).max(48.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(w, height), sense);
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let fill = if !enabled {
        pal().accent_disabled_bg
    } else if pressed {
        pal().accent_pressed
    } else if hovered {
        pal().accent_hover
    } else {
        pal().accent
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(10), fill);
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, text, font, fg);
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

fn soft_button(
    ui: &mut egui::Ui,
    text: &str,
    enabled: bool,
    width: Option<f32>,
    height: f32,
) -> egui::Response {
    let fg = if enabled { pal().fg } else { pal().muted };
    let font = bold_font(12.5);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font.clone(), fg);
    let natural = galley.size().x + 28.0;
    let w = width.unwrap_or(natural).max(44.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(w, height), sense);
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let fill = if !enabled {
        pal().input_bg
    } else if pressed {
        pal().soft_pressed
    } else if hovered {
        pal().card_hover
    } else {
        pal().panel2
    };
    let stroke_color = if hovered && enabled { pal().accent } else { pal().border };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(9), fill);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(1.0_f32, stroke_color),
        egui::StrokeKind::Inside,
    );
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, text, font, fg);
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

fn chip_button(ui: &mut egui::Ui, text: &str, active: bool, enabled: bool) -> egui::Response {
    let fg = if !enabled {
        pal().muted
    } else if active {
        pal().accent
    } else {
        pal().fg
    };
    let fill = if active {
        pal().accent_soft_strong
    } else {
        pal().input_bg
    };
    let stroke = Stroke::new(
        1.0_f32,
        if active && enabled { pal().accent } else { pal().border },
    );
    let resp = ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(text).size(12.5).font(bold_font(12.5)).color(fg))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(8))
            .min_size(egui::vec2(58.0, 28.0)),
    );
    resp
}

fn checkbox(ui: &mut egui::Ui, checked: &mut bool, text: &str, enabled: bool) -> egui::Response {
    ui.add_enabled(enabled, egui::Checkbox::new(checked, text))
}

fn modal_frame(accent_border: bool) -> egui::Frame {
    let p = pal();
    egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(
            1.0_f32,
            if accent_border { p.accent } else { p.border },
        ))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(16))
}

fn progress_bar(ui: &mut egui::Ui, frac: f32, height: f32, color: Color32) {
    let p = pal();
    let frac = if frac.is_finite() {
        frac.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        Sense::hover(),
    );
    ui.painter()
        .rect_filled(rect, CornerRadius::same((height / 2.0) as u8), p.track_bg);
    if frac > 0.0 {
        let mut fill_w = rect.width() * frac;
        if fill_w < height {
            fill_w = height.min(rect.width());
        }
        let fill_rect = Rect::from_min_size(rect.min, egui::vec2(fill_w, rect.height()));
        ui.painter()
            .rect_filled(fill_rect, CornerRadius::same((height / 2.0) as u8), color);
    }
}

fn format_eta(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "…".into();
    }
    if seconds < 60.0 {
        format!("{:.0} с", seconds.ceil())
    } else if seconds < 3600.0 {
        format!("{:.0}:{:02}", (seconds / 60.0).floor(), (seconds % 60.0).floor())
    } else {
        format!("{:.0} ч", seconds / 3600.0)
    }
}

fn strip_md_inline(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::new();
    let mut i = 0usize;
    while i < chars.len() {
        match chars[i] {
            '!' if i + 1 < chars.len() && chars[i + 1] == '[' => {
                i += 2;
            }
            '[' => {
                if let Some(rel_close) = chars[i + 1..].iter().position(|&c| c == ']') {
                    let close = i + 1 + rel_close;
                    if close + 1 < chars.len() && chars[close + 1] == '(' {
                        if let Some(rel_paren) = chars[close + 2..].iter().position(|&c| c == ')') {
                            let end = close + 2 + rel_paren;
                            for &c in &chars[i + 1..close] {
                                out.push(c);
                            }
                            i = end + 1;
                            continue;
                        }
                    }
                }
                i += 1;
            }
            '`' | '*' | '_' | '#' | '>' => {
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn release_summary(notes: &str, max_items: usize, max_chars: usize) -> Vec<String> {
    let mut bullets: Vec<String> = Vec::new();
    let mut prose: Vec<String> = Vec::new();
    let mut in_code = false;
    for raw in notes.lines() {
        let line = raw.trim();
        if line.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code
            || line.is_empty()
            || line.starts_with('#')
            || line.starts_with("![")
            || line.starts_with("---")
            || line.starts_with("===")
            || line.starts_with("|")
            || line.starts_with('<')
        {
            continue;
        }
        let bullet = if let Some(rest) = line.strip_prefix("- ") {
            Some(rest)
        } else if let Some(rest) = line.strip_prefix("* ") {
            Some(rest)
        } else if let Some(rest) = line.strip_prefix("• ") {
            Some(rest)
        } else {
            None
        };
        if let Some(rest) = bullet {
            let clean = strip_md_inline(rest);
            if clean.chars().count() >= 8 && !bullets.contains(&clean) {
                bullets.push(clean);
            }
        } else {
            let clean = strip_md_inline(line);
            if clean.chars().count() >= 24 && !prose.contains(&clean) {
                prose.push(clean);
            }
        }
    }
    let source = if bullets.is_empty() { prose } else { bullets };
    let mut out = Vec::new();
    let mut total = 0usize;
    for raw in source {
        let mut item: String = raw.chars().take(150).collect();
        if raw.chars().count() > 150 {
            item.push('…');
        }
        let len = item.chars().count();
        if !out.is_empty() && total + len > max_chars {
            break;
        }
        total += len;
        out.push(item);
        if out.len() >= max_items {
            break;
        }
    }
    out
}

pub struct V2tApp {
    cfg: Config,
    models: Vec<ModelSpec>,
    selected_model: String,
    selected_language: String,
    selected_task: String,
    fmt_txt: bool,
    fmt_srt: bool,
    fmt_vtt: bool,
    fmt_json: bool,
    vad: bool,
    vad_threshold: f32,
    beam_size: i32,
    condition_prev: bool,
    initial_prompt: String,
    use_gpu: bool,
    flash_attn: bool,
    threads: i32,
    gigaam_chunk_sec: i32,
    output_mode: String,
    output_dir: String,
    open_folder_after: bool,

    file_path: String,
    file_info: Option<FileInfo>,
    probe_path: String,

    engine: Arc<Mutex<WhisperEngine>>,
    tx: mpsc::Sender<Event>,
    rx: mpsc::Receiver<Event>,
    busy: bool,
    cancel: Arc<AtomicBool>,
    progress: Option<f32>,
    stage: String,
    detail: String,
    logs: String,
    preview: String,
    last_outputs: Vec<String>,
    tab: usize,
    gpu: Option<GpuInfo>,
    gpu_done: bool,
    dialog: Option<(String, String)>,
    confirm_delete: Option<String>,
    icon_tex: egui::TextureHandle,
    theme_mode: ThemeMode,
    resolved_theme: egui::Theme,

    update_checking: bool,
    update_offer: Option<crate::update::UpdateInfo>,
    update_banner: Option<crate::update::UpdateInfo>,
    updating: bool,
    update_target_version: String,
    update_progress: f32,
    update_stage: String,
    update_detail: String,
    update_done_bytes: Option<u64>,
    update_total_bytes: Option<u64>,
    update_download_started: Option<Instant>,
    update_cancel: Arc<AtomicBool>,
    close_after_update: bool,
}

impl V2tApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_fonts(&cc.egui_ctx);
        setup_style(&cc.egui_ctx);

        let cfg = Config::load();
        let theme_mode = ThemeMode::from_config(&cfg.theme);
        let resolved_theme = apply_theme(&cc.egui_ctx, theme_mode);
        let models = models::models();
        let selected_model = if models.iter().any(|m| m.id == cfg.model) {
            cfg.model.clone()
        } else {
            models.first().map(|m| m.id.clone()).unwrap_or_else(|| "gigaam-v4".into())
        };
        let icon_tex = cc.egui_ctx.load_texture(
            "v2t_icon",
            egui::ColorImage::from_rgba_unmultiplied([128, 128], ICON_RGBA),
            egui::TextureOptions::LINEAR,
        );

        let (tx, rx) = mpsc::channel();
        let engine = Arc::new(Mutex::new(WhisperEngine::new()));
        let mut app = Self {
            cfg: cfg.clone(),
            models,
            selected_model,
            selected_language: cfg.language.clone(),
            selected_task: cfg.task.clone(),
            fmt_txt: cfg.formats.iter().any(|f| f == "txt"),
            fmt_srt: cfg.formats.iter().any(|f| f == "srt"),
            fmt_vtt: cfg.formats.iter().any(|f| f == "vtt"),
            fmt_json: cfg.formats.iter().any(|f| f == "json"),
            vad: cfg.vad,
            vad_threshold: cfg.vad_threshold,
            beam_size: cfg.beam_size,
            condition_prev: cfg.condition_on_previous_text,
            initial_prompt: cfg.initial_prompt.clone(),
            use_gpu: cfg.use_gpu,
            flash_attn: cfg.flash_attn,
            threads: cfg.threads,
            gigaam_chunk_sec: cfg.gigaam_chunk_sec,
            output_mode: cfg.output_mode.clone(),
            output_dir: cfg.output_dir.clone(),
            open_folder_after: cfg.open_folder_after,
            file_path: String::new(),
            file_info: None,
            probe_path: String::new(),
            engine,
            tx: tx.clone(),
            rx,
            busy: false,
            cancel: Arc::new(AtomicBool::new(false)),
            progress: Some(0.0),
            stage: "Готов к работе".into(),
            detail: String::new(),
            logs: String::new(),
            preview: String::new(),
            last_outputs: Vec::new(),
            tab: 0,
            gpu: None,
            gpu_done: false,
            dialog: None,
            confirm_delete: None,
            icon_tex,
            theme_mode,
            resolved_theme,
            update_checking: false,
            update_offer: None,
            update_banner: None,
            updating: false,
            update_target_version: String::new(),
            update_progress: 0.0,
            update_stage: String::new(),
            update_detail: String::new(),
            update_done_bytes: None,
            update_total_bytes: None,
            update_download_started: None,
            update_cancel: Arc::new(AtomicBool::new(false)),
            close_after_update: false,
        };
        app.append_log("Добро пожаловать в V2T! Выберите файл и нажмите «Транскрибировать».");
        app.append_log(&format!(
            "Модель: {}. Модели скачиваются автоматически при первом запуске.",
            app.selected_model
        ));
        if audio::ffmpeg_available() {
            app.append_log(&format!("ffmpeg: {}", audio::ffmpeg_path().display()));
        } else if cfg!(windows) {
            app.append_log("ВНИМАНИЕ: ffmpeg не найден (bin\\ffmpeg.exe).");
        } else {
            app.append_log(
                "ВНИМАНИЕ: ffmpeg не найден (установите в PATH или положите в bin/ffmpeg).",
            );
        }
        if !cfg.last_input_dir.is_empty() && !Path::new(&cfg.last_input_dir).is_dir() {
            app.cfg.last_input_dir.clear();
        }
        let ctx = cc.egui_ctx.clone();
        worker::spawn_gpu_detect(tx.clone(), ctx.clone());
        worker::spawn_update_check(tx, ctx, false);
        app
    }

    fn set_theme_mode(&mut self, ctx: &egui::Context, mode: ThemeMode) {
        if self.theme_mode == mode {
            return;
        }
        self.theme_mode = mode;
        self.cfg.theme = mode.as_str().to_string();
        self.resolved_theme = apply_theme(ctx, mode);
        self.cfg.save();
        self.append_log(&format!("Тема оформления: {}.", mode.label()));
        ctx.request_repaint();
    }

    fn append_log(&mut self, msg: &str) {
        let clean = msg.trim_end();
        if clean.is_empty() {
            return;
        }
        self.logs.push_str(clean);
        self.logs.push('\n');
        crate::log_line(clean);
    }

    fn selected_spec(&self) -> ModelSpec {
        models::find_model(&self.selected_model).unwrap_or_else(|| self.models[0].clone())
    }

    fn apply_ui_to_cfg(&mut self) {
        self.cfg.model = self.selected_model.clone();
        self.cfg.language = self.selected_language.clone();
        self.cfg.task = if self.selected_task == "translate" {
            "translate".into()
        } else {
            "transcribe".into()
        };
        let mut formats = Vec::new();
        if self.fmt_txt {
            formats.push("txt".into());
        }
        if self.fmt_srt {
            formats.push("srt".into());
        }
        if self.fmt_vtt {
            formats.push("vtt".into());
        }
        if self.fmt_json {
            formats.push("json".into());
        }
        self.cfg.formats = formats;
        self.cfg.output_mode = self.output_mode.clone();
        self.cfg.output_dir = self.output_dir.trim().to_string();
        self.cfg.vad = self.vad;
        self.cfg.vad_threshold = self.vad_threshold.clamp(0.05, 0.95);
        self.cfg.beam_size = self.beam_size.clamp(1, 10);
        self.cfg.condition_on_previous_text = self.condition_prev;
        self.cfg.initial_prompt = self.initial_prompt.clone();
        self.cfg.use_gpu = self.use_gpu;
        self.cfg.flash_attn = self.flash_attn;
        self.cfg.threads = self.threads.clamp(0, 64);
        self.cfg.gigaam_chunk_sec = self.gigaam_chunk_sec.clamp(5, 29);
        self.cfg.open_folder_after = self.open_folder_after;
    }

    fn set_dialog(&mut self, title: &str, text: String) {
        self.dialog = Some((title.to_string(), text));
    }

    fn choose_file(&mut self, ctx: &egui::Context) {
        if self.busy {
            return;
        }
        let mut dlg = rfd::FileDialog::new()
            .set_title("Выберите видео или аудио")
            .add_filter(
                "Видео и аудио",
                &[
                    "mp4", "mkv", "mov", "avi", "webm", "m4v", "ts", "mpg", "mpeg", "wmv",
                    "flv", "mp3", "wav", "m4a", "aac", "flac", "ogg", "opus", "wma",
                ],
            )
            .add_filter("Все файлы", &["*"]);
        let dir = self.cfg.last_input_dir.clone();
        if !dir.is_empty() && Path::new(&dir).is_dir() {
            dlg = dlg.set_directory(&dir);
        }
        if let Some(path) = dlg.pick_file() {
            let s = path.to_string_lossy().to_string();
            self.set_file(ctx, s);
        }
    }

    fn set_file(&mut self, ctx: &egui::Context, path: String) {
        let path = path.trim().trim_matches('"').to_string();
        if path.is_empty() {
            return;
        }
        let p = Path::new(&path);
        let abs = if p.is_absolute() {
            p.to_path_buf()
        } else {
            std::env::current_dir().unwrap_or_default().join(p)
        };
        let abs_str = abs.to_string_lossy().to_string();
        self.file_path = abs_str.clone();
        if let Some(parent) = abs.parent() {
            self.cfg.last_input_dir = parent.to_string_lossy().to_string();
        }
        self.file_info = None;
        self.probe_path = abs_str.clone();
        self.detail.clear();
        worker::spawn_probe(self.tx.clone(), ctx.clone(), abs_str);
    }

    fn choose_output_dir(&mut self) {
        let mut dlg = rfd::FileDialog::new().set_title("Папка для результатов");
        let cur = self.output_dir.clone();
        if !cur.is_empty() && Path::new(&cur).is_dir() {
            dlg = dlg.set_directory(&cur);
        }
        if let Some(dir) = dlg.pick_folder() {
            self.output_dir = dir.to_string_lossy().to_string();
            self.output_mode = "folder".into();
        }
    }

    fn start_work(&mut self, ctx: &egui::Context) {
        if self.busy || self.updating {
            return;
        }
        let src = self.file_path.trim().trim_matches('"').to_string();
        if src.is_empty() || !Path::new(&src).is_file() {
            self.set_dialog("Файл не выбран", "Выберите видео или аудиофайл.".into());
            return;
        }
        self.apply_ui_to_cfg();
        if self.cfg.formats.is_empty() {
            self.set_dialog("Форматы", "Выберите хотя бы один формат результата.".into());
            return;
        }
        if self.cfg.output_mode == "folder" && self.cfg.output_dir.is_empty() {
            self.set_dialog("Папка", "Выберите папку для результатов.".into());
            return;
        }
        if !audio::ffmpeg_available() {
            let text = if cfg!(windows) {
                "Не найден bin\\ffmpeg.exe. Запустите bootstrap.ps1 или start.bat, чтобы скачать ffmpeg."
            } else {
                "ffmpeg не найден. Установите ffmpeg в PATH или положите исполняемый файл в bin/ffmpeg."
            };
            self.set_dialog("ffmpeg не найден", text.into());
            return;
        }
        self.cfg.save();

        let spec = self.selected_spec();
        let formats = self.cfg.formats.clone();
        let cfg = self.cfg.clone();
        let engine = self.engine.clone();
        self.cancel = Arc::new(AtomicBool::new(false));
        self.busy = true;
        self.progress = Some(0.0);
        self.stage = "Подготовка…".into();
        self.detail.clear();
        self.preview.clear();
        self.last_outputs.clear();
        self.tab = 0;
        self.append_log(&format!(
            "=== Старт: {}",
            Path::new(&src)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| src.clone())
        ));
        worker::spawn_transcribe(
            self.tx.clone(),
            ctx.clone(),
            engine,
            spec,
            cfg,
            src,
            formats,
            self.cancel.clone(),
        );
    }

    fn start_model_download(&mut self, ctx: &egui::Context) {
        if self.busy || self.updating {
            return;
        }
        let spec = self.selected_spec();
        if spec.is_available() {
            return;
        }
        self.cancel = Arc::new(AtomicBool::new(false));
        self.busy = true;
        self.progress = Some(0.0);
        self.stage = format!("Скачивание модели {}…", spec.id);
        self.detail.clear();
        self.append_log(&format!(
            "Скачивание модели {} (~{:.2} ГБ)…",
            spec.id,
            spec.size_mb / 1024.0
        ));
        worker::spawn_download_model(self.tx.clone(), ctx.clone(), spec, self.cancel.clone());
    }

    fn delete_model(&mut self, id: &str) {
        if let Some(spec) = models::find_model(id) {
            for f in &spec.files {
                if f.local.ends_with(models::VAD_FILE) {
                    continue;
                }
                let p = spec.local_path(f);
                let _ = std::fs::remove_file(&p);
                let part = std::path::PathBuf::from(format!("{}.part", p.display()));
                let _ = std::fs::remove_file(part);
                let mut dir = p.parent().map(|x| x.to_path_buf());
                let models_root = models::models_root();
                while let Some(d) = dir {
                    if d == models_root || !d.starts_with(&models_root) {
                        break;
                    }
                    if std::fs::read_dir(&d).map(|mut it| it.next().is_none()).unwrap_or(false) {
                        if std::fs::remove_dir(&d).is_ok() {
                            dir = d.parent().map(|x| x.to_path_buf());
                        } else {
                            break;
                        }
                    } else {
                        break;
                    }
                }
            }
            self.append_log(&format!("Модель {} удалена с диска.", id));
        }
        self.confirm_delete = None;
    }

    fn cancel_work(&mut self) {
        if self.busy {
            self.cancel.store(true, Ordering::Relaxed);
            self.stage = "Отмена…".into();
        }
    }

    fn check_updates(&mut self, ctx: &egui::Context) {
        if self.update_checking || self.updating || self.busy {
            return;
        }
        self.update_checking = true;
        self.append_log("Проверка обновлений на GitHub…");
        worker::spawn_update_check(self.tx.clone(), ctx.clone(), true);
    }

    fn start_update_install(&mut self, ctx: &egui::Context, info: crate::update::UpdateInfo) {
        if self.busy || self.updating {
            self.set_dialog(
                "Обновление",
                "Дождитесь завершения текущей операции или отмените её, затем повторите обновление.".into(),
            );
            return;
        }
        self.update_offer = None;
        self.update_banner = None;
        self.updating = true;
        self.close_after_update = false;
        self.update_target_version = info.version.clone();
        self.update_progress = 0.0;
        self.update_stage = "Скачивание обновления…".into();
        self.update_detail.clear();
        self.update_done_bytes = None;
        self.update_total_bytes = None;
        self.update_download_started = Some(Instant::now());
        self.update_cancel = Arc::new(AtomicBool::new(false));
        self.append_log(&format!("Начато обновление до версии V2T {}.", info.version));
        worker::spawn_update_install(
            self.tx.clone(),
            ctx.clone(),
            info,
            crate::paths::base_dir(),
            self.update_cancel.clone(),
        );
    }

    fn open_folder(&self) {
        let target = if !self.last_outputs.is_empty() {
            Path::new(&self.last_outputs[0])
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default()
        } else if !self.file_path.is_empty() && Path::new(&self.file_path).is_file() {
            Path::new(&self.file_path)
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default()
        } else {
            self.cfg.output_dir.clone()
        };
        if !target.is_empty() && Path::new(&target).is_dir() {
            #[cfg(windows)]
            {
                let _ = std::process::Command::new("explorer").arg(&target).spawn();
            }
            #[cfg(target_os = "macos")]
            {
                let _ = std::process::Command::new("open").arg(&target).spawn();
            }
            #[cfg(all(unix, not(target_os = "macos")))]
            {
                let _ = std::process::Command::new("xdg-open").arg(&target).spawn();
            }
        }
    }

    fn poll_events(&mut self) {
        while let Ok(ev) = self.rx.try_recv() {
            self.handle_event(ev);
        }
    }

    fn handle_event(&mut self, ev: Event) {
        match ev {
            Event::Log(msg) => self.append_log(&msg),
            Event::Stage(s) => self.stage = s,
            Event::Detail(s) => self.detail = s,
            Event::Progress(p) => self.progress = p,
            Event::Gpu(info) => {
                self.gpu_done = true;
                match &info {
                    Some(g) => {
                        let vram = g.vram_mb as f64 / 1024.0;
                        self.append_log(&format!(
                            "GPU: {}, драйвер {}, {:.0} ГБ VRAM",
                            g.name, g.driver, vram
                        ));
                    }
                    None => {
                        let backend = crate::engine::gpu_backend();
                        let is_linux = cfg!(all(unix, not(target_os = "macos")));
                        if !backend.is_empty() && is_linux {
                            self.append_log(&format!(
                                "nvidia-smi не найден; Whisper использует GPU через {backend} (CPU можно выбрать в настройках)."
                            ));
                        } else if backend.is_empty() {
                            self.append_log("GPU-бэкенд не собран: Whisper работает на CPU.");
                        } else {
                            self.append_log("nvidia-smi не найден: Whisper будет работать на CPU.");
                        }
                    }
                }
                self.gpu = info;
            }
            Event::FileInfo(path, info) => {
                if path == self.probe_path {
                    self.file_info = Some(info);
                }
            }
            Event::Done(payload) => self.on_done(payload),
            Event::Error(msg) => {
                self.busy = false;
                self.progress = Some(0.0);
                self.stage = "Ошибка".into();
                self.append_log(&format!("ОШИБКА:\n{msg}"));
                let short = msg
                    .trim()
                    .lines()
                    .last()
                    .unwrap_or("Неизвестная ошибка")
                    .to_string();
                let low = msg.to_lowercase();
                let hint = if low.contains("out of memory")
                    || low.contains("cuda")
                    || low.contains("vulkan")
                    || low.contains("gpu")
                {
                    "\n\nСовет: выключите GPU в дополнительных настройках, выберите модель меньше (q5_0 / medium) или закройте другие GPU-приложения."
                } else {
                    ""
                };
                self.set_dialog("Ошибка транскрибации", format!("{short}{hint}"));
            }
            Event::Cancelled => {
                self.busy = false;
                self.progress = Some(0.0);
                self.stage = "Отменено".into();
                self.detail.clear();
                self.append_log("Операция отменена.");
            }
            Event::ModelDone(id) => {
                self.busy = false;
                self.progress = Some(1.0);
                self.stage = "Модель скачана — можно транскрибировать".into();
                self.detail.clear();
                self.append_log(&format!("Модель {id} скачана."));
            }
            Event::ModelError(msg) => {
                self.busy = false;
                self.progress = Some(0.0);
                self.stage = "Не удалось скачать модель".into();
                self.append_log(&format!("Ошибка загрузки модели: {msg}"));
                self.set_dialog(
                    "Ошибка загрузки модели",
                    format!("Не удалось скачать модель.\n\n{msg}\n\nПроверьте интернет/VPN и попробуйте снова."),
                );
            }
            Event::UpdateChecked(outcome, manual) => {
                self.update_checking = false;
                if let Some(info) = outcome.info {
                    self.append_log(&format!(
                        "Доступно обновление V2T {} (установлена {}).",
                        info.version,
                        env!("CARGO_PKG_VERSION")
                    ));
                    if manual {
                        self.update_banner = None;
                        self.update_offer = Some(info);
                    } else {
                        self.update_banner = Some(info);
                    }
                } else if manual {
                    self.update_banner = None;
                    if outcome.newer {
                        self.set_dialog(
                            "Обновление",
                            format!(
                                "Вышла новая версия V2T {}, но в релизе нет установщика для вашей платформы.\n\nСтраница релиза: {}",
                                outcome.latest_version, outcome.release_url
                            ),
                        );
                    } else if crate::update::version_gt(
                        env!("CARGO_PKG_VERSION"),
                        &outcome.latest_version,
                    ) {
                        self.set_dialog(
                            "Обновления",
                            format!(
                                "У вас установлена версия V2T {} — она новее последнего релиза на GitHub ({}).",
                                env!("CARGO_PKG_VERSION"),
                                outcome.latest_version
                            ),
                        );
                    } else {
                        self.set_dialog(
                            "Обновления",
                            format!(
                                "Установлена последняя версия V2T ({}).",
                                env!("CARGO_PKG_VERSION")
                            ),
                        );
                    }
                }
            }
            Event::UpdateCheckFailed(msg, manual) => {
                self.update_checking = false;
                if manual {
                    self.set_dialog(
                        "Ошибка проверки обновлений",
                        format!("Не удалось проверить обновления:\n{msg}"),
                    );
                } else {
                    self.append_log(&format!("Не удалось проверить обновления: {msg}"));
                }
            }
            Event::UpdateProgress {
                stage,
                detail,
                progress,
                done,
                total,
            } => {
                if let Some(s) = stage {
                    if !s.contains("Скачивание") && !s.contains("Отмена") {
                        self.update_done_bytes = None;
                        self.update_total_bytes = None;
                    }
                    self.update_stage = s;
                }
                if let Some(d) = detail {
                    self.update_detail = d;
                }
                if let Some(p) = progress {
                    self.update_progress = p.clamp(0.0, 1.0);
                }
                if let Some(d) = done {
                    self.update_done_bytes = Some(d);
                }
                if let Some(t) = total {
                    self.update_total_bytes = Some(t);
                }
            }
            Event::UpdateDone { message, close } => {
                self.updating = false;
                self.update_progress = 1.0;
                self.update_done_bytes = None;
                self.update_total_bytes = None;
                self.append_log(&message);
                if close {
                    self.close_after_update = true;
                } else {
                    self.set_dialog("Обновление", message);
                }
            }
            Event::UpdateError(msg) => {
                self.updating = false;
                self.update_done_bytes = None;
                self.update_total_bytes = None;
                self.append_log(&format!("Ошибка обновления: {msg}"));
                self.set_dialog("Ошибка обновления", msg);
            }
        }
    }

    fn on_done(&mut self, payload: DonePayload) {
        self.busy = false;
        self.progress = Some(1.0);
        self.stage = "Готово".into();
        let mut detail = audio::format_duration(payload.duration);
        if payload.speed > 0.0 {
            detail.push_str(&format!(" · {:.1}× realtime", payload.speed));
        }
        if let Some(lang) = &payload.language {
            detail.push_str(&format!(" · язык: {lang}"));
        }
        detail.push_str(&format!(" · {}", payload.device));
        self.detail = detail;
        self.last_outputs = payload.outputs;
        let mut preview = String::new();
        if payload.segments.is_empty() {
            preview.push_str("Речь не распознана.");
        } else {
            for seg in &payload.segments {
                preview.push_str(&format!(
                    "[{} → {}]  {}\n\n",
                    audio::format_duration(seg.start),
                    audio::format_duration(seg.end),
                    seg.text
                ));
            }
        }
        self.preview = preview;
        self.tab = 0;
        self.append_log(&format!(
            "Готово за {}, сегментов: {}",
            audio::format_duration(payload.elapsed),
            payload.segments.len()
        ));
        if self.cfg.open_folder_after {
            self.open_folder();
        }
    }

    // ------------------------------------------------------------ верхняя панель

    fn ui_top(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            ui.add(egui::Image::new((
                self.icon_tex.id(),
                egui::vec2(40.0, 40.0),
            )));
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.add_space(2.0);
                ui.label(bold("V2T", 22.0, pal().fg));
                ui.label(
                    RichText::new("Видео и аудио → текст и субтитры · офлайн")
                        .size(11.5)
                        .color(pal().muted),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let backend = crate::engine::gpu_backend();
                let green_bg = pal().accent_soft;
                let is_whisper = self.selected_spec().engine == EngineKind::Whisper;
                let gpu_active = self.use_gpu && !backend.is_empty() && is_whisper;
                let (text, color, bg) = if !self.gpu_done {
                    ("Проверка GPU…".to_string(), pal().muted, pal().panel2)
                } else if !gpu_active {
                    ("CPU-режим".to_string(), pal().muted, pal().panel2)
                } else if let Some(g) = &self.gpu {
                    (
                        format!(
                            "{} · {} · {:.0} ГБ",
                            g.name.replace("NVIDIA ", "").replace("GeForce ", ""),
                            backend,
                            g.vram_mb as f64 / 1024.0
                        ),
                        pal().accent,
                        green_bg,
                    )
                } else if cfg!(target_os = "macos") {
                    (
                        if cfg!(target_arch = "aarch64") {
                            "Apple Silicon · Metal".to_string()
                        } else {
                            "macOS · Metal".to_string()
                        },
                        pal().accent,
                        green_bg,
                    )
                } else {
                    (format!("{} · GPU", backend), pal().accent, green_bg)
                };
                pill(ui, &text, color, bg);
                pill(
                    ui,
                    "офлайн",
                    pal().info,
                    pal().info_soft,
                );
                let can_check = !self.update_checking && !self.updating && !self.busy;
                let check_label = if self.update_checking {
                    "Проверка обновлений…"
                } else {
                    "Проверить обновления"
                };
                if soft_button(ui, check_label, can_check, Some(176.0), 30.0).clicked() {
                    self.check_updates(ctx);
                }
                let mut selected_theme = self.theme_mode;
                let mut theme_changed = false;
                ui.add_enabled_ui(!self.updating, |ui| {
                    egui::ComboBox::from_id_salt("theme_combo")
                        .selected_text(
                            RichText::new(format!("Тема: {}", selected_theme.label()))
                                .size(12.5)
                                .color(pal().fg),
                        )
                        .width(132.0)
                        .show_ui(ui, |ui| {
                            for mode in [ThemeMode::Dark, ThemeMode::Light, ThemeMode::System] {
                                if ui
                                    .selectable_value(
                                        &mut selected_theme,
                                        mode,
                                        mode.label(),
                                    )
                                    .changed()
                                {
                                    theme_changed = true;
                                }
                            }
                        });
                });
                if theme_changed {
                    self.set_theme_mode(ctx, selected_theme);
                }
            });
        });
    }

    fn ui_update_banner(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        info: &crate::update::UpdateInfo,
    ) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("●").size(12.0).color(pal().accent));
            ui.label(bold(
                &format!("Доступно обновление V2T {}", info.version),
                12.5,
                pal().fg,
            ));
            ui.label(
                RichText::new(format!("установлена {}", env!("CARGO_PKG_VERSION")))
                    .size(11.5)
                    .color(pal().muted),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if soft_button(ui, "×", true, Some(28.0), 26.0).clicked() {
                    self.update_banner = None;
                }
                if soft_button(ui, "Подробнее", true, Some(96.0), 26.0).clicked() {
                    self.update_banner = None;
                    self.update_offer = Some(info.clone());
                }
                let can_install = !self.busy && !self.updating && !self.update_checking;
                if accent_button(ui, "Обновить", can_install, Some(92.0), 26.0).clicked() {
                    self.start_update_install(ctx, info.clone());
                }
            });
        });
    }

    // ------------------------------------------------------------ левая колонка

    fn ui_file_card(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                section_title(ui, "ИСХОДНЫЙ ФАЙЛ");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(info) = &self.file_info {
                        let mut parts: Vec<String> = Vec::new();
                        if info.duration > 0.0 {
                            parts.push(audio::format_duration(info.duration));
                        }
                        if info.width > 0 && info.height > 0 {
                            parts.push(format!("{}×{}", info.width, info.height));
                        }
                        if info.has_audio {
                            parts.push("звук есть".into());
                        } else {
                            parts.push("нет звука".into());
                        }
                        let color = if info.has_audio { pal().muted } else { pal().err };
                        ui.label(RichText::new(parts.join(" · ")).size(11.5).color(color));
                    } else if !self.probe_path.is_empty() {
                        ui.label(RichText::new("чтение…").size(11.5).color(pal().muted));
                    }
                });
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let enabled = !self.busy;
                let entry_w = (ui.available_width() - 96.0).max(120.0);
                ui.add_enabled(
                    enabled,
                    egui::TextEdit::singleline(&mut self.file_path)
                        .hint_text("Путь к видео или аудио")
                        .desired_width(entry_w),
                );
                if soft_button(ui, "Обзор…", enabled, Some(78.0), 32.0).clicked() {
                    self.choose_file(ctx);
                }
            });
            ui.add_space(2.0);
            let hovering = !ctx.input(|i| i.raw.hovered_files.is_empty());
            if hovering {
                ui.label(bold("Отпустите файл, чтобы выбрать", 12.0, pal().accent));
            } else {
                ui.label(
                    RichText::new("Можно перетащить файл прямо в окно программы")
                        .size(11.5)
                        .color(pal().muted),
                );
            }
        });
    }

    fn ui_model_card(&mut self, ui: &mut egui::Ui) {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, "МОДЕЛЬ");
            ui.add_space(2.0);
            let models = self.models.clone();
            let current_label = self
                .selected_spec()
                .label
                .clone();
            ui.add_enabled_ui(!self.busy, |ui| {
                egui::ComboBox::from_id_salt("model_combo")
                    .selected_text(RichText::new(current_label).size(13.0).color(pal().fg))
                    .width(ui.available_width())
                    .show_ui(ui, |ui| {
                        for m in &models {
                            ui.selectable_value(
                                &mut self.selected_model,
                                m.id.clone(),
                                RichText::new(m.label.clone()).size(13.0),
                            );
                        }
                    });
            });
            let spec = self.selected_spec();
            ui.add_space(2.0);
            ui.label(
                RichText::new(spec.description)
                    .size(11.5)
                    .color(pal().muted),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if spec.is_available() {
                    pill(
                        ui,
                        "скачана",
                        pal().accent,
                        pal().accent_soft,
                    );
                } else {
                    pill(
                        ui,
                        &format!("не скачана · ~{:.1} ГБ", spec.size_mb / 1024.0),
                        pal().warn,
                        pal().warn_soft,
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if spec.is_available() {
                        if soft_button(ui, "Удалить", !self.busy, Some(86.0), 30.0).clicked() {
                            self.confirm_delete = Some(spec.id.clone());
                        }
                    } else if accent_button(ui, "Скачать", !self.busy, Some(96.0), 30.0).clicked()
                    {
                        let ctx = ui.ctx().clone();
                        self.start_model_download(&ctx);
                    }
                });
            });
        });
    }

    fn ui_settings_card(&mut self, ui: &mut egui::Ui) {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let spec = self.selected_spec();
            let supports_translate = spec.supports_translate;
            let is_whisper = spec.engine == EngineKind::Whisper;
            let is_gigaam = spec.engine == EngineKind::GigaAm;
            let busy = self.busy;

            let backend = crate::engine::gpu_backend();
            let gpu_supported = crate::engine::gpu_supported();
            let gpu_available = gpu_supported && is_whisper && !busy;
            let gpu_selected = self.use_gpu && gpu_supported && is_whisper;
            ui.horizontal(|ui| {
                section_title(ui, "ПАРАМЕТРЫ");
                ui.add_space(6.0);
                let gpu_text = if gpu_supported {
                    format!("GPU ({backend})")
                } else {
                    "GPU (недоступен)".to_string()
                };
                let gpu_hint = if !is_whisper {
                    "GigaAM работает только на CPU"
                } else {
                    "Сборка без GPU-бэкенда (только CPU)"
                };
                let gpu_resp = chip_button(ui, "CPU", !gpu_selected, !busy);
                if gpu_resp.clicked() {
                    self.use_gpu = false;
                }
                let gpu_resp = chip_button(ui, &gpu_text, gpu_selected, gpu_available)
                    .on_disabled_hover_text(gpu_hint);
                if gpu_resp.clicked() {
                    self.use_gpu = true;
                }
            });
            ui.add_space(2.0);
            let langs: Vec<(&str, &str)> = LANGUAGES
                .iter()
                .filter(|(code, _)| spec.languages.contains(code))
                .copied()
                .collect();
            if !langs.iter().any(|(c, _)| *c == self.selected_language) {
                self.selected_language = "auto".into();
            }
            if !supports_translate {
                self.selected_task = "transcribe".into();
            }

            ui.columns(2, |cols| {
                cols[0].label(bold("ЯЗЫК", 11.0, pal().muted));
                cols[0].add_enabled_ui(!busy, |ui| {
                    egui::ComboBox::from_id_salt("lang_combo")
                        .selected_text(RichText::new(lang_label(&self.selected_language)).size(13.0))
                        .width(ui.available_width())
                        .show_ui(ui, |ui| {
                            for (code, label) in &langs {
                                ui.selectable_value(
                                    &mut self.selected_language,
                                    (*code).to_string(),
                                    *label,
                                );
                            }
                        });
                });
                cols[1].label(bold("РЕЖИМ", 11.0, pal().muted));
                cols[1].add_enabled_ui(!busy && supports_translate, |ui| {
                    egui::ComboBox::from_id_salt("task_combo")
                        .selected_text(
                            RichText::new(if self.selected_task == "translate" {
                                "Перевод на английский"
                            } else {
                                "Транскрибация"
                            })
                            .size(13.0),
                        )
                        .width(ui.available_width())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.selected_task,
                                "transcribe".to_string(),
                                "Транскрибация",
                            );
                            ui.selectable_value(
                                &mut self.selected_task,
                                "translate".to_string(),
                                "Перевод на английский",
                            );
                        });
                });
            });

            ui.add_space(2.0);
            ui.label(bold("ФОРМАТЫ", 11.0, pal().muted));
            ui.horizontal_wrapped(|ui| {
                if chip_button(ui, "TXT", self.fmt_txt, !busy).clicked() {
                    self.fmt_txt = !self.fmt_txt;
                }
                if chip_button(ui, "SRT", self.fmt_srt, !busy).clicked() {
                    self.fmt_srt = !self.fmt_srt;
                }
                if chip_button(ui, "VTT", self.fmt_vtt, !busy).clicked() {
                    self.fmt_vtt = !self.fmt_vtt;
                }
                if chip_button(ui, "JSON", self.fmt_json, !busy).clicked() {
                    self.fmt_json = !self.fmt_json;
                }
            });

            ui.add_space(2.0);
            ui.label(bold("СОХРАНЯТЬ", 11.0, pal().muted));
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!busy, |ui| {
                    ui.radio_value(
                        &mut self.output_mode,
                        "beside".to_string(),
                        "Рядом с видео",
                    );
                    ui.radio_value(
                        &mut self.output_mode,
                        "folder".to_string(),
                        "В папку:",
                    );
                });
            });
            let folder_mode = self.output_mode == "folder" && !busy;
            ui.horizontal(|ui| {
                // Ширина поля с учётом рамки TextEdit (8 px), отступа (8 px) и кнопки (44 px).
                let w = (ui.available_width() - 62.0).max(100.0);
                ui.add_enabled(
                    folder_mode,
                    egui::TextEdit::singleline(&mut self.output_dir)
                        .hint_text("Папка для результатов")
                        .desired_width(w),
                );
                if soft_button(ui, "…", folder_mode, Some(44.0), 32.0).clicked() {
                    self.choose_output_dir();
                }
            });

            ui.add_space(4.0);
            ui.separator();
            ui.add_space(2.0);
            egui::CollapsingHeader::new(bold("Дополнительные настройки", 13.0, pal().fg))
                .default_open(false)
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("Базовые")
                            .size(11.0)
                            .color(pal().muted),
                    );
                    checkbox(
                        ui,
                        &mut self.vad,
                        "Фильтр тишины (VAD)",
                        !busy,
                    );
                    ui.add_enabled_ui(self.vad && !busy, |ui| {
                        ui.add(
                            egui::Slider::new(&mut self.vad_threshold, 0.05..=0.95)
                                .text("Порог VAD"),
                        );
                    });
                    ui.add_space(4.0);
                    ui.label(RichText::new("Whisper").size(11.0).color(pal().muted));
                    checkbox(
                        ui,
                        &mut self.flash_attn,
                        "Flash Attention",
                        !busy && is_whisper,
                    );
                    checkbox(
                        ui,
                        &mut self.condition_prev,
                        "Учитывать предыдущий текст",
                        !busy && is_whisper,
                    );
                    ui.add_enabled_ui(!busy && is_whisper, |ui| {
                        ui.label(RichText::new("Начальный промпт").size(12.0));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.initial_prompt)
                                .hint_text("Имена, термины, тематика…")
                                .desired_width(ui.available_width()),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Beam").size(12.0).color(pal().muted));
                        ui.add_enabled_ui(!busy && is_whisper, |ui| {
                            egui::ComboBox::from_id_salt("beam_combo")
                                .selected_text(self.beam_size.to_string())
                                .width(56.0)
                                .show_ui(ui, |ui| {
                                    for v in 1..=10 {
                                        ui.selectable_value(&mut self.beam_size, v, v.to_string());
                                    }
                                });
                        });
                    });
                    if is_gigaam {
                        ui.label(RichText::new("GigaAM").size(11.0).color(pal().muted));
                        ui.add_enabled_ui(!busy, |ui| {
                            ui.add(
                                egui::Slider::new(&mut self.gigaam_chunk_sec, 5..=29)
                                    .text("Фрагмент, с"),
                            );
                        });
                    }
                    ui.add_space(4.0);
                    ui.label(RichText::new("Ресурсы").size(11.0).color(pal().muted));
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Потоки CPU").size(12.0).color(pal().muted));
                        ui.add_enabled_ui(!busy, |ui| {
                            let txt = if self.threads == 0 {
                                "Авто".to_string()
                            } else {
                                self.threads.to_string()
                            };
                            egui::ComboBox::from_id_salt("threads_combo")
                                .selected_text(txt)
                                .width(72.0)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut self.threads, 0, "Авто");
                                    for v in [1, 2, 4, 8, 16] {
                                        ui.selectable_value(&mut self.threads, v, v.to_string());
                                    }
                                });
                        });
                    });
                    ui.add_space(4.0);
                    checkbox(
                        ui,
                        &mut self.open_folder_after,
                        "Открывать папку после готовности",
                        !busy,
                    );
                });
        });
    }

    fn ui_actions(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let w = ui.available_width();
            if accent_button(
                ui,
                "Транскрибировать",
                !self.busy && !self.updating,
                Some(w),
                44.0,
            )
            .clicked()
            {
                self.start_work(ctx);
            }
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                let half = ((w - 8.0) / 2.0).max(80.0);
                if soft_button(ui, "Отмена", self.busy, Some(half), 34.0).clicked() {
                    self.cancel_work();
                }
                let open_enabled = !self.last_outputs.is_empty() && !self.busy;
                if soft_button(ui, "Открыть папку", open_enabled, Some(half), 34.0).clicked() {
                    self.open_folder();
                }
            });
        });
    }

    // ------------------------------------------------------------ правая колонка

    fn ui_status_card(&mut self, ui: &mut egui::Ui) {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let frac = self
                .progress
                .unwrap_or(0.0)
                .clamp(0.0, 1.0);
            let frac = if frac.is_finite() { frac } else { 0.0 };
            let stage_color = match self.stage.as_str() {
                "Готово" => pal().accent,
                "Ошибка" => pal().err,
                "Отменено" => pal().muted,
                _ => pal().fg,
            };
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(bold(&self.stage, 17.0, stage_color));
                    if !self.detail.is_empty() {
                        ui.label(RichText::new(&self.detail).size(12.0).color(pal().muted));
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let pct = (frac * 100.0).round() as i32;
                    ui.label(bold(&format!("{pct}%"), 22.0, pal().accent));
                });
            });
            ui.add_space(10.0);
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), 10.0),
                Sense::hover(),
            );
            ui.painter()
                .rect_filled(rect, CornerRadius::same(5), pal().input_bg);
            if frac > 0.0 {
                let mut fill_w = rect.width() * frac;
                if fill_w < 10.0 {
                    fill_w = 10.0;
                }
                fill_w = fill_w.min(rect.width());
                let fill_rect = Rect::from_min_size(rect.min, egui::vec2(fill_w, rect.height()));
                ui.painter().rect_filled(
                    fill_rect,
                    CornerRadius::same(5),
                    if self.stage == "Ошибка" { pal().err } else { pal().accent },
                );
            }
        });
    }

    fn ui_results(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let tab = self.tab;
        let has_preview = !self.preview.trim().is_empty();
        ui.horizontal(|ui| {
            let tab_fill = |active: bool| {
                if active {
                    pal().accent
                } else {
                    pal().card
                }
            };
            let tab_fg = |active: bool| if active { pal().accent_fg } else { pal().muted };
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("Результат")
                            .font(bold_font(13.0))
                            .color(tab_fg(tab == 0)),
                    )
                    .fill(tab_fill(tab == 0))
                    .stroke(Stroke::new(1.0_f32, if tab == 0 { pal().accent } else { pal().border }))
                    .corner_radius(CornerRadius::same(8))
                    .min_size(egui::vec2(104.0, 32.0)),
                )
                .clicked()
            {
                self.tab = 0;
            }
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("Журнал")
                            .font(bold_font(13.0))
                            .color(tab_fg(tab == 1)),
                    )
                    .fill(tab_fill(tab == 1))
                    .stroke(Stroke::new(1.0_f32, if tab == 1 { pal().accent } else { pal().border }))
                    .corner_radius(CornerRadius::same(8))
                    .min_size(egui::vec2(92.0, 32.0)),
                )
                .clicked()
            {
                self.tab = 1;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if soft_button(ui, "Копировать", has_preview, Some(104.0), 30.0).clicked() {
                    ctx.copy_text(self.preview.clone());
                    self.append_log("Результат скопирован в буфер обмена.");
                }
            });
        });
        ui.add_space(8.0);
        let tab = self.tab;
        let text = if tab == 0 {
            &mut self.preview
        } else {
            &mut self.logs
        };
        egui::Frame::new()
            .fill(pal().input_bg)
            .stroke(Stroke::new(1.0_f32, pal().border))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let h = ui.available_height().max(120.0);
                ui.set_min_height(h);
                egui::ScrollArea::vertical()
                    .id_salt(if tab == 0 { "preview_scroll" } else { "log_scroll" })
                    .stick_to_bottom(tab == 1)
                    .max_height(h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if tab == 0 && text.trim().is_empty() {
                            ui.add_space((h * 0.28).clamp(30.0, 180.0));
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new("Здесь появится расшифровка")
                                        .font(bold_font(16.0))
                                        .color(pal().muted),
                                );
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(
                                        "Выберите видео или аудио слева, проверьте модель и нажмите «Транскрибировать»",
                                    )
                                    .size(12.5)
                                    .color(pal().placeholder),
                                );
                            });
                        } else {
                            let font = if tab == 0 {
                                TextStyle::Body
                            } else {
                                TextStyle::Monospace
                            };
                            let color = if tab == 0 {
                                pal().fg
                            } else {
                                pal().log_text
                            };
                            let width = ui.available_width().max(100.0);
                            ui.add(
                                egui::TextEdit::multiline(text)
                                    .font(font)
                                    .text_color(color)
                                    .desired_width(width)
                                    .desired_rows(18)
                                    .frame(false)
                                    .interactive(false),
                            );
                        }
                    });
            });
    }

    fn ui_footer(&self, ui: &mut egui::Ui) {
        let gpu = crate::engine::gpu_backend();
        let whisper_backend = if gpu.is_empty() {
            "CPU".to_string()
        } else {
            format!("{gpu}·CPU")
        };
        ui.label(
            RichText::new(format!(
                "V2T {} · whisper.cpp {whisper_backend} · GigaAM ONNX Runtime · всё хранится в папке программы",
                env!("CARGO_PKG_VERSION")
            ))
            .size(11.0)
            .color(pal().muted),
        );
    }

    fn show_dialogs(&mut self, ctx: &egui::Context) {
        if let Some(info) = self.update_offer.clone() {
            let can_install = !self.busy && !self.updating && !self.update_checking;
            egui::Window::new("update_offer_window")
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .frame(modal_frame(true))
                .show(ctx, |ui| {
                    ui.set_width(400.0);
                    ui.horizontal(|ui| {
                        ui.label(bold(
                            &format!("Доступно обновление V2T {}", info.version),
                            16.0,
                            pal().accent,
                        ));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if soft_button(ui, "×", true, Some(28.0), 26.0).clicked() {
                                self.update_offer = None;
                            }
                        });
                    });
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(format!(
                            "Установлена версия {}. Новая версия уже опубликована на GitHub Releases.",
                            env!("CARGO_PKG_VERSION")
                        ))
                        .size(12.5)
                        .color(pal().fg),
                    );
                    let summary = release_summary(&info.notes, 3, 300);
                    if !summary.is_empty() {
                        ui.add_space(8.0);
                        egui::Frame::new()
                            .fill(pal().input_bg)
                            .stroke(Stroke::new(1.0_f32, pal().border))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::same(10))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(bold("Что нового", 11.0, pal().muted));
                                ui.add_space(3.0);
                                for line in &summary {
                                    ui.label(
                                        RichText::new(format!("• {line}"))
                                            .size(12.0)
                                            .color(pal().fg),
                                    );
                                }
                            });
                    }
                    ui.add_space(8.0);
                    let size = if info.asset_size > 0 {
                        format!("{:.1} МБ", info.asset_size as f64 / (1024.0 * 1024.0))
                    } else {
                        "размер уточняется".into()
                    };
                    ui.label(
                        RichText::new(format!("Установщик: {} · {}", info.asset_name, size))
                            .size(11.5)
                            .color(pal().muted),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            "Он будет скачан с GitHub, проверен по SHA-256 и установлен. V2T перезапустится; настройки, модели, журнал и результаты сохранятся.",
                        )
                        .size(11.5)
                        .color(pal().muted),
                    );
                    if !can_install && self.busy {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "Дождитесь завершения текущей операции, чтобы установить обновление.",
                            )
                            .size(11.0)
                            .color(pal().warn),
                        );
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if accent_button(
                            ui,
                            &format!("Обновить до {}", info.version),
                            can_install,
                            Some(168.0),
                            36.0,
                        )
                        .clicked()
                        {
                            self.start_update_install(ctx, info.clone());
                        }
                        if soft_button(ui, "Позже", true, Some(80.0), 36.0).clicked() {
                            self.update_offer = None;
                        }
                        if soft_button(ui, "Страница релиза", true, Some(148.0), 36.0).clicked() {
                            crate::update::open_url(&info.release_url);
                        }
                    });
                });
        }
        if self.updating {
            egui::Window::new("update_progress_window")
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .frame(modal_frame(false))
                .show(ctx, |ui| {
                    ui.set_width(360.0);
                    let title = if self.update_target_version.is_empty() {
                        "Обновление V2T".to_string()
                    } else {
                        format!("Обновление V2T {}", self.update_target_version)
                    };
                    ui.horizontal(|ui| {
                        ui.label(bold(&title, 15.0, pal().fg));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{:.0}%", self.update_progress * 100.0))
                                    .font(bold_font(15.0))
                                    .color(pal().accent),
                            );
                        });
                    });
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(&self.update_stage)
                            .size(12.0)
                            .color(pal().muted),
                    );
                    ui.add_space(8.0);
                    progress_bar(ui, self.update_progress, 10.0, pal().accent);
                    ui.add_space(6.0);
                    if let (Some(done), Some(total)) =
                        (self.update_done_bytes, self.update_total_bytes)
                    {
                        let mut detail = format!(
                            "{} / {}",
                            crate::download::human_size(done),
                            crate::download::human_size(total)
                        );
                        if let Some(started) = self.update_download_started {
                            let secs = started.elapsed().as_secs_f64().max(0.1);
                            let speed = done as f64 / secs;
                            if speed > 1.0 {
                                detail.push_str(&format!(
                                    " · {}/с",
                                    crate::download::human_size(speed as u64)
                                ));
                                if total > done {
                                    let eta = (total - done) as f64 / speed;
                                    detail.push_str(&format!(" · осталось ~{}", format_eta(eta)));
                                }
                            }
                        }
                        ui.label(RichText::new(detail).size(11.5).color(pal().muted));
                    } else if !self.update_detail.is_empty() {
                        ui.label(
                            RichText::new(&self.update_detail)
                                .size(11.5)
                                .color(pal().muted),
                        );
                    }
                    ui.add_space(10.0);
                    let can_cancel = self.update_progress < 0.8;
                    if can_cancel {
                        if soft_button(ui, "Отменить загрузку", true, Some(152.0), 34.0).clicked()
                        {
                            self.update_cancel.store(true, Ordering::Relaxed);
                            self.update_stage = "Отмена…".into();
                        }
                    } else {
                        ui.label(
                            RichText::new(
                                "Проверка SHA-256 и установка. Не закрывайте приложение…",
                            )
                            .size(11.5)
                            .color(pal().muted),
                        );
                    }
                });
        }
        if let Some((title, text)) = self.dialog.clone() {
            egui::Window::new("v2t_message_dialog")
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .frame(modal_frame(false))
                .show(ctx, |ui| {
                    ui.set_width(340.0);
                    ui.label(bold(&title, 15.0, pal().fg));
                    ui.add_space(4.0);
                    ui.label(RichText::new(text).size(12.5).color(pal().fg));
                    ui.add_space(10.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), 34.0),
                        Layout::right_to_left(Align::Center),
                        |ui| {
                            if accent_button(ui, "OK", true, Some(88.0), 34.0).clicked() {
                                self.dialog = None;
                            }
                        },
                    );
                });
        }
        if let Some(id) = self.confirm_delete.clone() {
            let label = models::find_model(&id)
                .map(|m| m.label)
                .unwrap_or_else(|| id.clone());
            egui::Window::new("v2t_confirm_delete")
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .frame(modal_frame(false))
                .show(ctx, |ui| {
                    ui.set_width(340.0);
                    ui.label(bold("Удалить модель", 15.0, pal().fg));
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "Удалить файлы модели с диска?\n\n{label}\n\nЕё можно будет скачать снова."
                        ))
                        .size(12.5)
                        .color(pal().fg),
                    );
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if soft_button(ui, "Удалить", true, Some(100.0), 34.0).clicked() {
                            self.delete_model(&id);
                        }
                        if soft_button(ui, "Отмена", true, Some(100.0), 34.0).clicked() {
                            self.confirm_delete = None;
                        }
                    });
                });
        }
    }
}

impl eframe::App for V2tApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_events();
        if self.theme_mode == ThemeMode::System {
            let active = resolved_theme(ctx, ThemeMode::System);
            if active != self.resolved_theme {
                self.resolved_theme = active;
                set_active_palette(palette_for(active));
                ctx.request_repaint();
            }
        }
        if self.close_after_update {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        if !self.busy {
            let dropped: Vec<std::path::PathBuf> = ctx.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|f| f.path.clone())
                    .collect()
            });
            if let Some(path) = dropped.into_iter().next() {
                let s = path.to_string_lossy().to_string();
                self.set_file(ctx, s);
            }
        }

        egui::TopBottomPanel::top("top_bar")
            .frame(
                egui::Frame::new()
                    .fill(pal().panel)
                    .stroke(Stroke::new(1.0_f32, pal().border))
                    .inner_margin(Margin::symmetric(16, 8)),
            )
            .show(ctx, |ui| {
                self.ui_top(ui, ctx);
            });

        if let Some(info) = self.update_banner.clone() {
            egui::TopBottomPanel::top("update_banner")
                .frame(
                    egui::Frame::new()
                        .fill(pal().panel)
                        .stroke(Stroke::new(1.0_f32, pal().border))
                        .inner_margin(Margin::symmetric(16, 6)),
                )
                .show(ctx, |ui| {
                    self.ui_update_banner(ui, ctx, &info);
                });
        }

        egui::TopBottomPanel::bottom("footer_bar")
            .frame(
                egui::Frame::new()
                    .fill(pal().bg)
                    .inner_margin(Margin::symmetric(16, 3)),
            )
            .show(ctx, |ui| {
                self.ui_footer(ui);
            });

        egui::SidePanel::left("sidebar")
            .resizable(false)
            .exact_width(410.0)
            .frame(egui::Frame::new().fill(pal().bg).inner_margin(Margin::ZERO))
            .show(ctx, |ui| {
                egui::TopBottomPanel::bottom("side_actions")
                    .frame(
                        egui::Frame::new()
                            .fill(pal().bg)
                            .inner_margin(Margin::symmetric(12, 6)),
                    )
                    .show_inside(ui, |ui| {
                        self.ui_actions(ui, ctx);
                    });
                egui::CentralPanel::default()
                    .frame(
                        egui::Frame::new()
                            .fill(pal().bg)
                            .inner_margin(Margin::symmetric(12, 8)),
                    )
                    .show_inside(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("sidebar_scroll")
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysVisible,
                            )
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                self.ui_file_card(ui, ctx);
                                ui.add_space(6.0);
                                self.ui_model_card(ui);
                                ui.add_space(6.0);
                                self.ui_settings_card(ui);
                                ui.add_space(2.0);
                            });
                    });
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(pal().bg)
                    .inner_margin(Margin::symmetric(12, 8)),
            )
            .show(ctx, |ui| {
                self.ui_status_card(ui);
                ui.add_space(8.0);
                self.ui_results(ui, ctx);
            });

        self.show_dialogs(ctx);
        self.ui_empty_placeholder_unused();
    }
}

impl V2tApp {
    fn ui_empty_placeholder_unused(&mut self) {}
}

// Заглушка, чтобы не тащить лишние импорты при изменениях
#[allow(dead_code)]
fn _keep_color(_c: Color32) {}
