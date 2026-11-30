//! Colour themes, fonts and the egui style.
//!
//! Colours are read through token functions (`theme::text()`, …) from the
//! active [`Palette`], so Settings › Appearance › Theme switches them at
//! runtime. Built-in palettes live here; user themes are TOML files read by
//! the services layer ([`daedalus_core::themes`]) and applied on top of a
//! built-in base.

use std::sync::{Arc, RwLock};

use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
    Visuals, epaint::Shadow,
};

const fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

const fn hexa(rgb: u32, a: u8) -> Color32 {
    // Premultiplied, like `from_rgba_premultiplied`, for subtle overlays.
    let f = a as u32;
    Color32::from_rgba_premultiplied(
        (((rgb >> 16) & 0xFF) * f / 255) as u8,
        (((rgb >> 8) & 0xFF) * f / 255) as u8,
        ((rgb & 0xFF) * f / 255) as u8,
        a,
    )
}

/// The edition's accent (bronze in the all-languages build); tints the
/// stroke icons, focus rings and highlights. The same in every theme.
pub const ACCENT: Color32 = hex(daedalus_core::edition::ACCENT_RGB);

/// The accent at `alpha` (0–255) for tinted fills: chips, selected strip
/// buttons, focus glows.
pub fn accent_tint(alpha: u8) -> Color32 {
    let a = accent();
    Color32::from_rgba_unmultiplied(a.r(), a.g(), a.b(), alpha)
}

/// WCAG relative luminance (0 = black, 1 = white).
fn luminance(c: Color32) -> f32 {
    let ch = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
}

/// WCAG contrast ratio between two colours (1–21).
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// The accent as drawn in the active theme: the edition colour, darkened in
/// light themes until it holds 3:1 against the editor background, so pale
/// accents (C/C++ slate, Python yellow) stay visible on white.
pub fn accent() -> Color32 {
    let bg = bg_editor();
    let mut c = ACCENT;
    for _ in 0..24 {
        if contrast(c, bg) >= 3.0 {
            break;
        }
        let k = if luminance(bg) > 0.5 { 0.9 } else { 1.1 };
        let f = |v: u8| ((v as f32 * k).round().clamp(0.0, 255.0)) as u8;
        c = Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()));
    }
    c
}

/// Text and marks drawn on an accent fill: near-black or white, whichever
/// reads better on [`accent()`].
pub fn on_accent() -> Color32 {
    let a = accent();
    let ink = Color32::from_rgb(0x14, 0x16, 0x1A);
    if contrast(ink, a) >= contrast(Color32::WHITE, a) {
        ink
    } else {
        Color32::WHITE
    }
}

macro_rules! palette {
    ($($(#[$doc:meta])* $name:ident),* $(,)?) => {
        /// Every colour a theme sets. Field names are the keys of a user
        /// theme's `[colors]` table.
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct Palette {
            /// Light themes start from egui's light visuals.
            pub dark: bool,
            $($(#[$doc])* pub $name: Color32,)*
            /// Terminal colours: normal 0–7, bright 8–15.
            pub ansi: [Color32; 16],
        }

        impl Palette {
            /// Colour keys a user theme may set (`ansi0` … `ansi15` too).
            pub const KEYS: &'static [&'static str] = &[$(stringify!($name)),*];

            fn slot(&mut self, key: &str) -> Option<&mut Color32> {
                match key {
                    $(stringify!($name) => Some(&mut self.$name),)*
                    _ => {
                        let i: usize = key.strip_prefix("ansi")?.parse().ok()?;
                        self.ansi.get_mut(i)
                    }
                }
            }

            /// `(key, colour)` for every colour, ANSI last (theme export).
            pub fn entries(&self) -> Vec<(String, Color32)> {
                let mut out = vec![$((stringify!($name).to_owned(), self.$name)),*];
                out.extend(self.ansi.iter().enumerate().map(|(i, c)| (format!("ansi{i}"), *c)));
                out
            }
        }

        $(
            $(#[$doc])*
            #[inline]
            pub fn $name() -> Color32 {
                current().$name
            }
        )*
    };
}

palette! {
    /// Editor and panel background.
    bg_editor,
    /// Title bar, tool bars, dialogs.
    bg_bar,
    /// Cards inside dialogs.
    bg_card,
    /// Secondary buttons and pills.
    bg_button,
    success,
    info,
    error,
    warning,
    text,
    text_secondary,
    text_emphasis,
    /// Hairline between regions.
    border,
    /// Text-field border.
    border_input,
    /// Secondary-button border.
    border_button,
    /// Row hover.
    hover,
    /// Selected tree row / nav item.
    selection,
    /// Dim hint text (paths, chevrons).
    text_dim,
    gutter_text,
    icon,
    /// Primary "OK" button in dialogs.
    primary_blue,
    button_hover,
    button_active,
    /// Editor: the caret's line.
    current_line,
    indent_guide,
    bracket_bg,
    bracket_border,
    /// Editor: the line the debugger is paused on.
    paused_line,
    /// Whitespace dots when Editor › Show whitespace is on.
    whitespace,
    diff_deleted,
    diff_added,
    diff_changed,
    diff_current,
    syntax_keyword,
    syntax_string,
    syntax_comment,
    syntax_function,
    syntax_number,
    syntax_annotation,
    syntax_type,
}

/// Syntax colours used by the editor.
pub mod syntax {
    use egui::Color32;

    pub fn keyword() -> Color32 {
        super::syntax_keyword()
    }
    pub fn string() -> Color32 {
        super::syntax_string()
    }
    pub fn comment() -> Color32 {
        super::syntax_comment()
    }
    pub fn function() -> Color32 {
        super::syntax_function()
    }
    pub fn number() -> Color32 {
        super::syntax_number()
    }
    pub fn annotation() -> Color32 {
        super::syntax_annotation()
    }
    pub fn ty() -> Color32 {
        super::syntax_type()
    }
    pub fn plain() -> Color32 {
        super::text()
    }
}

// ---- built-in themes ----------------------------------------------------------

pub const DAEDALUS_DARK: Palette = Palette {
    dark: true,
    bg_editor: hex(0x1E1F22),
    bg_bar: hex(0x2B2D30),
    bg_card: hex(0x232427),
    bg_button: hex(0x393B40),
    success: hex(0x6AAB73),
    info: hex(0x56A8F5),
    error: hex(0xE06C75),
    warning: hex(0xE0A458),
    text: hex(0xBCBEC4),
    text_secondary: hex(0x8C8F94),
    text_emphasis: hex(0xDFE1E5),
    border: hex(0x1B1C1F),
    border_input: hex(0x3E4147),
    border_button: hex(0x4E5157),
    hover: hex(0x2F3033),
    selection: hex(0x2E436E),
    text_dim: hex(0x6F737A),
    gutter_text: hex(0x4B4F57),
    icon: hex(0xAFB1B3),
    primary_blue: hex(0x4A7BD0),
    button_hover: hex(0x43454A),
    button_active: hex(0x4E5157),
    current_line: hex(0x26282E),
    indent_guide: Color32::from_rgba_premultiplied(18, 18, 20, 18),
    bracket_bg: hex(0x2F3A45),
    bracket_border: hex(0x5A6E82),
    paused_line: hex(0x2D435E),
    whitespace: hex(0x3C3F45),
    diff_deleted: hex(0x482A2E),
    diff_added: hex(0x2A3D2E),
    diff_changed: hex(0x2B3548),
    diff_current: Color32::from_rgba_premultiplied(0x56, 0xA8, 0xF5, 0x30),
    syntax_keyword: hex(0xCF8E6D),
    syntax_string: hex(0x6AAB73),
    syntax_comment: hex(0x7A7E85),
    syntax_function: hex(0x56A8F5),
    syntax_number: hex(0x2AACB8),
    syntax_annotation: hex(0xBBB529),
    syntax_type: hex(0xC77DBB),
    ansi: [
        hex(0x3B3E43),
        hex(0xE06C75),
        hex(0x6AAB73),
        hex(0xE0A458),
        hex(0x56A8F5),
        hex(0xC77DBB),
        hex(0x2AACB8),
        hex(0xBCBEC4),
        hex(0x6F737A),
        hex(0xF07F88),
        hex(0x87C78F),
        hex(0xF0C27B),
        hex(0x7FBDF8),
        hex(0xD99BD0),
        hex(0x5CC9D4),
        hex(0xDFE1E5),
    ],
};

pub const DAEDALUS_LIGHT: Palette = Palette {
    dark: false,
    bg_editor: hex(0xFFFFFF),
    bg_bar: hex(0xF7F8FA),
    bg_card: hex(0xF2F3F5),
    bg_button: hex(0xEBECF0),
    success: hex(0x208A3C),
    info: hex(0x2675BF),
    error: hex(0xD1242F),
    warning: hex(0xB35900),
    text: hex(0x2B2F36),
    text_secondary: hex(0x5E636B),
    text_emphasis: hex(0x0A0C10),
    border: hex(0xDFE1E5),
    border_input: hex(0xC9CCD6),
    border_button: hex(0xB4B8C2),
    hover: hex(0xEDEFF2),
    selection: hex(0xD4E2FF),
    text_dim: hex(0x818594),
    gutter_text: hex(0xA0A4AE),
    icon: hex(0x6C707E),
    primary_blue: hex(0x3574F0),
    button_hover: hex(0xDFE1E5),
    button_active: hex(0xCED0D6),
    current_line: hex(0xF5F8FE),
    indent_guide: hexa(0x000000, 18),
    bracket_bg: hex(0xE3ECFA),
    bracket_border: hex(0x93AEDC),
    paused_line: hex(0xDCE7FA),
    whitespace: hex(0xC9CCD6),
    diff_deleted: hex(0xFCE8E8),
    diff_added: hex(0xE6F4E8),
    diff_changed: hex(0xE6EDFA),
    diff_current: hexa(0x2675BF, 0x30),
    syntax_keyword: hex(0x0033B3),
    syntax_string: hex(0x067D17),
    syntax_comment: hex(0x8C8C8C),
    syntax_function: hex(0x00627A),
    syntax_number: hex(0x1750EB),
    syntax_annotation: hex(0x9E880D),
    syntax_type: hex(0x871094),
    ansi: [
        hex(0x24292F),
        hex(0xCF222E),
        hex(0x116329),
        hex(0x7D4E00),
        hex(0x0969DA),
        hex(0x8250DF),
        hex(0x1B7C83),
        hex(0x6E7781),
        hex(0x57606A),
        hex(0xA40E26),
        hex(0x1A7F37),
        hex(0x633C01),
        hex(0x218BFF),
        hex(0xA475F9),
        hex(0x3192AA),
        hex(0x8C959F),
    ],
};

pub const HIGH_CONTRAST: Palette = Palette {
    dark: true,
    bg_editor: hex(0x000000),
    bg_bar: hex(0x0A0A0A),
    bg_card: hex(0x111111),
    bg_button: hex(0x1F1F1F),
    success: hex(0x7CFC8A),
    info: hex(0x6FC3FF),
    error: hex(0xFF6B6B),
    warning: hex(0xFFD75F),
    text: hex(0xFFFFFF),
    text_secondary: hex(0xE0E0E0),
    text_emphasis: hex(0xFFFFFF),
    border: hex(0x6F6F6F),
    border_input: hex(0xA0A0A0),
    border_button: hex(0xC0C0C0),
    hover: hex(0x262626),
    selection: hex(0x1F4FA8),
    text_dim: hex(0xC8C8C8),
    gutter_text: hex(0x9A9A9A),
    icon: hex(0xFFFFFF),
    primary_blue: hex(0x2F6FE0),
    button_hover: hex(0x333333),
    button_active: hex(0x474747),
    current_line: hex(0x161616),
    indent_guide: hexa(0xFFFFFF, 40),
    bracket_bg: hex(0x1F3A5A),
    bracket_border: hex(0xFFD75F),
    paused_line: hex(0x1F3A6A),
    whitespace: hex(0x5A5A5A),
    diff_deleted: hex(0x5A1010),
    diff_added: hex(0x0F4A1A),
    diff_changed: hex(0x15305A),
    diff_current: hexa(0x6FC3FF, 0x50),
    syntax_keyword: hex(0xFFB86C),
    syntax_string: hex(0x7CFC8A),
    syntax_comment: hex(0xBDBDBD),
    syntax_function: hex(0x6FC3FF),
    syntax_number: hex(0x5FFFF0),
    syntax_annotation: hex(0xFFD75F),
    syntax_type: hex(0xFF9CF0),
    ansi: [
        hex(0x000000),
        hex(0xFF6B6B),
        hex(0x7CFC8A),
        hex(0xFFD75F),
        hex(0x6FC3FF),
        hex(0xFF9CF0),
        hex(0x5FFFF0),
        hex(0xFFFFFF),
        hex(0x9A9A9A),
        hex(0xFF8F8F),
        hex(0xA6FFAF),
        hex(0xFFE58F),
        hex(0x9FD8FF),
        hex(0xFFC2F6),
        hex(0x9FFFF7),
        hex(0xFFFFFF),
    ],
};

pub const MIDNIGHT: Palette = Palette {
    dark: true,
    bg_editor: hex(0x0F1424),
    bg_bar: hex(0x161C30),
    bg_card: hex(0x131929),
    bg_button: hex(0x252D47),
    success: hex(0x7FD49B),
    info: hex(0x7AB8FF),
    error: hex(0xFF7A8A),
    warning: hex(0xF2B86C),
    text: hex(0xC5CCE0),
    text_secondary: hex(0x8C96B3),
    text_emphasis: hex(0xE6EAF5),
    border: hex(0x0A0E1A),
    border_input: hex(0x323B5A),
    border_button: hex(0x434D6E),
    hover: hex(0x1E2640),
    selection: hex(0x2A3F75),
    text_dim: hex(0x66708F),
    gutter_text: hex(0x444D6B),
    icon: hex(0xAAB2CC),
    primary_blue: hex(0x4C7BE0),
    button_hover: hex(0x2E3756),
    button_active: hex(0x3A4466),
    current_line: hex(0x151B2E),
    indent_guide: hexa(0x8C96B3, 22),
    bracket_bg: hex(0x23304F),
    bracket_border: hex(0x5E77A8),
    paused_line: hex(0x233A63),
    whitespace: hex(0x2E3756),
    diff_deleted: hex(0x3E1F2A),
    diff_added: hex(0x1E3A2C),
    diff_changed: hex(0x22314F),
    diff_current: hexa(0x7AB8FF, 0x30),
    syntax_keyword: hex(0xBB9AF7),
    syntax_string: hex(0xA9DC8C),
    syntax_comment: hex(0x5F6B8A),
    syntax_function: hex(0x7AB8FF),
    syntax_number: hex(0xF29A72),
    syntax_annotation: hex(0xF2CC6C),
    syntax_type: hex(0x7FDBE6),
    ansi: [
        hex(0x252D47),
        hex(0xFF7A8A),
        hex(0x7FD49B),
        hex(0xF2B86C),
        hex(0x7AB8FF),
        hex(0xBB9AF7),
        hex(0x7FDBE6),
        hex(0xC5CCE0),
        hex(0x66708F),
        hex(0xFF9AA6),
        hex(0x9FE3B4),
        hex(0xF7CD92),
        hex(0x9CCBFF),
        hex(0xCFB6FA),
        hex(0xA3E6EE),
        hex(0xE6EAF5),
    ],
};

pub const PARCHMENT: Palette = Palette {
    dark: false,
    bg_editor: hex(0xFBF6EC),
    bg_bar: hex(0xF2EADB),
    bg_card: hex(0xF6F0E3),
    bg_button: hex(0xE8DEC9),
    success: hex(0x4F7A28),
    info: hex(0x2E6A9E),
    error: hex(0xB3402E),
    warning: hex(0xA6650A),
    text: hex(0x3B3226),
    text_secondary: hex(0x6E6253),
    text_emphasis: hex(0x1F1911),
    border: hex(0xDCCFB6),
    border_input: hex(0xCDBE9F),
    border_button: hex(0xBBA984),
    hover: hex(0xEDE3CF),
    selection: hex(0xE6D3A8),
    text_dim: hex(0x8E806B),
    gutter_text: hex(0xB3A68C),
    icon: hex(0x6E6253),
    primary_blue: hex(0x2E6A9E),
    button_hover: hex(0xDED2B8),
    button_active: hex(0xD2C3A3),
    current_line: hex(0xF5EEDD),
    indent_guide: hexa(0x3B3226, 20),
    bracket_bg: hex(0xEADCBC),
    bracket_border: hex(0xB08A4A),
    paused_line: hex(0xEADBB0),
    whitespace: hex(0xD2C3A3),
    diff_deleted: hex(0xF4DAD2),
    diff_added: hex(0xDDE8C8),
    diff_changed: hex(0xDCE3EC),
    diff_current: hexa(0x2E6A9E, 0x30),
    syntax_keyword: hex(0x9A4D12),
    syntax_string: hex(0x4F7A28),
    syntax_comment: hex(0x9A8D78),
    syntax_function: hex(0x2E6A9E),
    syntax_number: hex(0x8B3FA0),
    syntax_annotation: hex(0x8A6D00),
    syntax_type: hex(0x7A4E9E),
    ansi: [
        hex(0x3B3226),
        hex(0xB3402E),
        hex(0x4F7A28),
        hex(0xA6650A),
        hex(0x2E6A9E),
        hex(0x8B3FA0),
        hex(0x2B7A78),
        hex(0x6E6253),
        hex(0x8E806B),
        hex(0xC9563F),
        hex(0x66913A),
        hex(0xC27A12),
        hex(0x3F82B8),
        hex(0xA155B5),
        hex(0x3A9490),
        hex(0x1F1911),
    ],
};

/// Built-in themes, in picker order. The first is the default.
pub const BUILT_IN: [(&str, Palette); 5] = [
    ("Daedalus Dark", DAEDALUS_DARK),
    ("Daedalus Light", DAEDALUS_LIGHT),
    ("High Contrast", HIGH_CONTRAST),
    ("Midnight", MIDNIGHT),
    ("Parchment", PARCHMENT),
];

static PALETTE: RwLock<Palette> = RwLock::new(DAEDALUS_DARK);

/// The active palette.
pub fn current() -> Palette {
    *PALETTE.read().unwrap_or_else(|e| e.into_inner())
}

/// `#RRGGBB` or `#RRGGBBAA` (the `#` is optional).
pub fn parse_hex(s: &str) -> Option<Color32> {
    let s = s.trim().trim_start_matches('#');
    if !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(s, 16).ok()?;
    match s.len() {
        6 => Some(hex(n)),
        8 => Some(Color32::from_rgba_unmultiplied(
            (n >> 24) as u8,
            (n >> 16) as u8,
            (n >> 8) as u8,
            n as u8,
        )),
        _ => None,
    }
}

/// `#RRGGBB` (or `#RRGGBBAA` when not opaque).
pub fn to_hex(c: Color32) -> String {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    if a == 255 {
        format!("#{r:02X}{g:02X}{b:02X}")
    } else {
        format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
    }
}

/// The palette named `name`: a built-in, or a user theme on top of its
/// base. Unknown names fall back to Daedalus Dark. Returns the palette and
/// the keys of a user theme that were not understood.
pub fn resolve(name: &str, user: &[daedalus_core::themes::ThemeFile]) -> (Palette, Vec<String>) {
    let built_in = |n: &str| BUILT_IN.iter().find(|(b, _)| *b == n).map(|(_, p)| *p);
    if let Some(p) = built_in(name) {
        return (p, Vec::new());
    }
    let Some(t) = user.iter().find(|t| t.name == name) else {
        return (DAEDALUS_DARK, Vec::new());
    };
    let mut p = built_in(&t.base).unwrap_or(DAEDALUS_DARK);
    let mut bad = Vec::new();
    for (key, value) in &t.colors {
        match (p.slot(key), parse_hex(value)) {
            (Some(slot), Some(c)) => *slot = c,
            _ => bad.push(key.clone()),
        }
    }
    (p, bad)
}

/// Make `p` the active palette and restyle `ctx`.
pub fn set_palette(ctx: &egui::Context, p: Palette) {
    *PALETTE.write().unwrap_or_else(|e| e.into_inner()) = p;
    ctx.set_theme(if p.dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    });
    ctx.all_styles_mut(|style| style.visuals = visuals(&p));
}

// ---- fonts -------------------------------------------------------------------

/// Font family for Inter SemiBold (headings, emphasised labels).
pub fn semibold_family() -> FontFamily {
    FontFamily::Name("Inter SemiBold".into())
}

pub fn ui_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, semibold_family())
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// Editor metrics from the artboard: JetBrains Mono 13 px on a 20 px line.
pub const EDITOR_FONT_SIZE: f32 = 13.0;
pub const EDITOR_LINE_HEIGHT: f32 = 20.0;

static EDITOR_FONT_PX: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(EDITOR_FONT_SIZE.to_bits());
/// Line spacing in percent of the font size.
static EDITOR_SPACING: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(150);

/// Settings › Editor › Font size and Line spacing (set once per frame by
/// the editor view).
pub fn set_editor_metrics(px: u32, spacing_percent: u32) {
    let px = (px as f32).clamp(9.0, 32.0);
    EDITOR_FONT_PX.store(px.to_bits(), std::sync::atomic::Ordering::Relaxed);
    EDITOR_SPACING.store(
        spacing_percent.clamp(100, 250),
        std::sync::atomic::Ordering::Relaxed,
    );
}

/// Current editor text size in px.
pub fn editor_font_size() -> f32 {
    f32::from_bits(EDITOR_FONT_PX.load(std::sync::atomic::Ordering::Relaxed))
}

/// Line height for [`editor_font_size`] and the line-spacing setting
/// (150 % gives the artboard's 13 px / 20 px).
pub fn editor_line_height() -> f32 {
    let pct = EDITOR_SPACING.load(std::sync::atomic::Ordering::Relaxed) as f32;
    (editor_font_size() * pct / 100.0)
        .round()
        .max(editor_font_size().ceil())
}
/// Console metrics: 12.5 px on a 19 px line.
pub const CONSOLE_FONT_SIZE: f32 = 12.5;
pub const CONSOLE_LINE_HEIGHT: f32 = 19.0;

/// Font files the user picked (Settings › Appearance › Fonts), already read
/// by the app. `None` keeps the bundled Inter / JetBrains Mono.
#[derive(Clone, Debug, Default)]
pub struct UserFonts {
    pub ui: Option<Vec<u8>>,
    pub editor: Option<Vec<u8>>,
}

fn fonts(user: UserFonts) -> FontDefinitions {
    let mut defs = FontDefinitions::default();
    let mut add = |name: &str, data: FontData| {
        defs.font_data.insert(name.to_owned(), Arc::new(data));
    };
    add(
        "Inter",
        FontData::from_static(include_bytes!("../assets/fonts/Inter-Regular.ttf")),
    );
    add(
        "Inter SemiBold",
        FontData::from_static(include_bytes!("../assets/fonts/Inter-SemiBold.ttf")),
    );
    add(
        "JetBrains Mono",
        FontData::from_static(include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf")),
    );
    let has_ui = user.ui.is_some();
    let has_editor = user.editor.is_some();
    if let Some(b) = user.ui {
        add("User UI", FontData::from_owned(b));
    }
    if let Some(b) = user.editor {
        add("User Editor", FontData::from_owned(b));
    }
    // Keep egui's bundled fonts as fallbacks (symbols, emoji). A user font
    // goes first and the bundled one stays behind it, so a font without a
    // glyph (or one that fails to load) still draws.
    let fallbacks = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let with = |first: &[&str]| {
        first
            .iter()
            .map(|s| (*s).to_owned())
            .chain(fallbacks.iter().cloned())
            .collect::<Vec<_>>()
    };
    let ui: &[&str] = if has_ui {
        &["User UI", "Inter"]
    } else {
        &["Inter"]
    };
    let editor: &[&str] = if has_editor {
        &["User Editor", "JetBrains Mono"]
    } else {
        &["JetBrains Mono"]
    };
    defs.families.insert(FontFamily::Proportional, with(ui));
    defs.families.insert(FontFamily::Monospace, with(editor));
    defs.families
        .insert(semibold_family(), with(&["Inter SemiBold"]));
    defs
}

/// Install `user` fonts (or the bundled ones) on `ctx`.
pub fn install_fonts(ctx: &egui::Context, user: UserFonts) {
    ctx.set_fonts(fonts(user));
}

// ---- egui style --------------------------------------------------------------

/// Install the bundled fonts and the default theme on `ctx`.
pub fn install(ctx: &egui::Context) {
    install_fonts(ctx, UserFonts::default());
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, ui_font(12.0)),
            (TextStyle::Body, ui_font(13.0)),
            (TextStyle::Button, ui_font(13.0)),
            (TextStyle::Heading, semibold(18.0)),
            (TextStyle::Monospace, mono(13.0)),
        ]
        .into();
        let sp = &mut style.spacing;
        sp.item_spacing = egui::vec2(8.0, 6.0);
        sp.button_padding = egui::vec2(10.0, 5.0);
        sp.interact_size.y = 26.0;
        sp.menu_margin = egui::Margin::same(6);
        sp.window_margin = egui::Margin::same(0);
        sp.indent = 16.0;
        // Thin overlay scrollbars that fade in on hover, as in JetBrains IDEs.
        let sc = &mut sp.scroll;
        sc.floating = true;
        sc.bar_width = 8.0;
        sc.floating_width = 4.0;
        sc.floating_allocated_width = 0.0;
        sc.handle_min_length = 24.0;
        sc.bar_inner_margin = 2.0;
        sc.bar_outer_margin = 2.0;
        sc.foreground_color = false;
        sc.dormant_background_opacity = 0.0;
        sc.active_background_opacity = 0.0;
        sc.interact_background_opacity = 0.25;
        sc.dormant_handle_opacity = 0.35;
        sc.active_handle_opacity = 0.7;
        sc.interact_handle_opacity = 1.0;
    });
    set_palette(ctx, current());
}

fn visuals(p: &Palette) -> Visuals {
    let mut v = if p.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let r4 = CornerRadius::same(6);
    let (shadow, popup_shadow) = if p.dark { (110, 90) } else { (40, 32) };
    v.override_text_color = None;
    v.panel_fill = p.bg_editor;
    v.window_fill = p.bg_bar;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.window_corner_radius = CornerRadius::same(10);
    v.window_shadow = Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(shadow),
    };
    v.popup_shadow = Shadow {
        offset: [0, 4],
        blur: 12,
        spread: 0,
        color: Color32::from_black_alpha(popup_shadow),
    };
    v.menu_corner_radius = CornerRadius::same(8);
    v.extreme_bg_color = p.bg_editor;
    v.text_edit_bg_color = Some(p.bg_editor);
    v.faint_bg_color = p.bg_card;
    v.code_bg_color = p.bg_button;
    v.hyperlink_color = p.info;
    v.warn_fg_color = p.warning;
    v.error_fg_color = p.error;
    v.selection.bg_fill = p.selection;
    v.selection.stroke = Stroke::new(1.0, p.text_emphasis);
    v.text_cursor.stroke = Stroke::new(2.0, p.text_emphasis);

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.bg_bar;
    w.noninteractive.weak_bg_fill = p.bg_bar;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    w.noninteractive.corner_radius = r4;

    w.inactive.bg_fill = p.bg_button;
    w.inactive.weak_bg_fill = p.bg_button;
    w.inactive.bg_stroke = Stroke::new(1.0, p.border_button);
    w.inactive.fg_stroke = Stroke::new(1.0, p.text_emphasis);
    w.inactive.corner_radius = r4;

    w.hovered.bg_fill = p.button_hover;
    w.hovered.weak_bg_fill = p.button_hover;
    w.hovered.bg_stroke = Stroke::new(1.0, p.border_button);
    w.hovered.fg_stroke = Stroke::new(1.0, p.text_emphasis);
    w.hovered.corner_radius = r4;
    w.hovered.expansion = 0.0;

    w.active.bg_fill = p.button_active;
    w.active.weak_bg_fill = p.button_active;
    w.active.bg_stroke = Stroke::new(1.0, accent());
    w.active.fg_stroke = Stroke::new(1.0, p.text_emphasis);
    w.active.corner_radius = r4;
    w.active.expansion = 0.0;

    w.open.bg_fill = p.bg_button;
    w.open.weak_bg_fill = p.bg_button;
    w.open.bg_stroke = Stroke::new(1.0, p.border_button);
    w.open.fg_stroke = Stroke::new(1.0, p.text_emphasis);
    w.open.corner_radius = r4;
    v
}

/// xterm 256-colour index → colour (0–15 from the theme).
pub fn xterm_color(i: u8) -> Color32 {
    match i {
        0..=15 => current().ansi[i as usize],
        16..=231 => {
            const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
            let n = i - 16;
            Color32::from_rgb(
                LEVELS[(n / 36) as usize],
                LEVELS[((n / 6) % 6) as usize],
                LEVELS[(n % 6) as usize],
            )
        }
        232..=255 => {
            let v = 8 + 10 * (i - 232);
            Color32::from_rgb(v, v, v)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips() {
        assert_eq!(parse_hex("#1E1F22"), Some(hex(0x1E1F22)));
        assert_eq!(to_hex(hex(0x1E1F22)), "#1E1F22");
        assert_eq!(parse_hex("zz"), None);
        assert_eq!(parse_hex("#12345"), None);
        assert_eq!(parse_hex("+12345"), None);
    }

    #[test]
    fn user_theme_overrides_its_base() {
        let t = daedalus_core::themes::ThemeFile {
            name: "Mine".into(),
            base: "Daedalus Light".into(),
            colors: [
                ("text".to_owned(), "#112233".to_owned()),
                ("ansi3".to_owned(), "#445566".to_owned()),
                ("nope".to_owned(), "#000000".to_owned()),
            ]
            .into(),
            path: Default::default(),
        };
        let (p, bad) = resolve("Mine", &[t]);
        assert!(!p.dark);
        assert_eq!(p.text, hex(0x112233));
        assert_eq!(p.ansi[3], hex(0x445566));
        assert_eq!(p.bg_editor, DAEDALUS_LIGHT.bg_editor);
        assert_eq!(bad, vec!["nope".to_owned()]);
        assert_eq!(resolve("Unknown", &[]).0, DAEDALUS_DARK);
    }

    #[test]
    fn every_key_is_exported() {
        let e = DAEDALUS_DARK.entries();
        assert_eq!(e.len(), Palette::KEYS.len() + 16);
    }
}
