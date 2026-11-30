//! The single dark theme: colour tokens, fonts and egui style.

use std::sync::Arc;

use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
    Visuals, epaint::Shadow,
};

const fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

// ---- tokens from the spec ---------------------------------------------------

/// Editor and panel background.
pub const BG_EDITOR: Color32 = hex(0x1E1F22);
/// Title bar, tool bars, dialogs.
pub const BG_BAR: Color32 = hex(0x2B2D30);
/// Cards inside dialogs.
pub const BG_CARD: Color32 = hex(0x232427);
/// Secondary buttons and pills.
pub const BG_BUTTON: Color32 = hex(0x393B40);

/// The edition's accent (bronze in the all-languages build); tints the
/// stroke icons, focus rings and highlights.
pub const ACCENT: Color32 = hex(daedalus_core::edition::ACCENT_RGB);

/// The accent at `alpha` (0–255) for tinted fills: chips, selected strip
/// buttons, focus glows.
pub fn accent_tint(alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(ACCENT.r(), ACCENT.g(), ACCENT.b(), alpha)
}

pub const SUCCESS: Color32 = hex(0x6AAB73);
pub const INFO: Color32 = hex(0x56A8F5);
pub const ERROR: Color32 = hex(0xE06C75);
pub const WARNING: Color32 = hex(0xE0A458);

pub const TEXT: Color32 = hex(0xBCBEC4);
pub const TEXT_SECONDARY: Color32 = hex(0x8C8F94);
pub const TEXT_EMPHASIS: Color32 = hex(0xDFE1E5);

// ---- supporting tokens read from the artboards ------------------------------

/// Hairline between regions.
pub const BORDER: Color32 = hex(0x1B1C1F);
/// Text-field border.
pub const BORDER_INPUT: Color32 = hex(0x3E4147);
/// Secondary-button border.
pub const BORDER_BUTTON: Color32 = hex(0x4E5157);
/// Row hover.
pub const HOVER: Color32 = hex(0x2F3033);
/// Selected tree row / nav item.
pub const SELECTION: Color32 = hex(0x2E436E);
/// Dim hint text (paths, chevrons).
pub const TEXT_DIM: Color32 = hex(0x6F737A);
pub const GUTTER_TEXT: Color32 = hex(0x4B4F57);
pub const ICON: Color32 = hex(0xAFB1B3);
/// Primary "OK" button in dialogs.
pub const PRIMARY_BLUE: Color32 = hex(0x4A7BD0);

/// Syntax colours used by the editor.
pub mod syntax {
    use super::hex;
    use egui::Color32;

    pub const KEYWORD: Color32 = hex(0xCF8E6D);
    pub const STRING: Color32 = hex(0x6AAB73);
    pub const COMMENT: Color32 = hex(0x7A7E85);
    pub const FUNCTION: Color32 = hex(0x56A8F5);
    pub const NUMBER: Color32 = hex(0x2AACB8);
    pub const ANNOTATION: Color32 = hex(0xBBB529);
    pub const TYPE: Color32 = hex(0xC77DBB);
    pub const PLAIN: Color32 = super::TEXT;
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

/// Settings › Editor › Font size (set once per frame by the editor view).
pub fn set_editor_font_size(px: u32) {
    let px = (px as f32).clamp(9.0, 32.0);
    EDITOR_FONT_PX.store(px.to_bits(), std::sync::atomic::Ordering::Relaxed);
}

/// Current editor text size in px.
pub fn editor_font_size() -> f32 {
    f32::from_bits(EDITOR_FONT_PX.load(std::sync::atomic::Ordering::Relaxed))
}

/// Line height for [`editor_font_size`], keeping the 13 px / 20 px ratio.
pub fn editor_line_height() -> f32 {
    (editor_font_size() * EDITOR_LINE_HEIGHT / EDITOR_FONT_SIZE).round()
}
/// Console metrics: 12.5 px on a 19 px line.
pub const CONSOLE_FONT_SIZE: f32 = 12.5;
pub const CONSOLE_LINE_HEIGHT: f32 = 19.0;

fn fonts() -> FontDefinitions {
    let mut defs = FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8]| {
        defs.font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    };
    add("Inter", include_bytes!("../assets/fonts/Inter-Regular.ttf"));
    add(
        "Inter SemiBold",
        include_bytes!("../assets/fonts/Inter-SemiBold.ttf"),
    );
    add(
        "JetBrains Mono",
        include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
    );
    // Keep egui's bundled fonts as fallbacks (symbols, emoji).
    let fallbacks = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let with = |first: &str| {
        std::iter::once(first.to_owned())
            .chain(fallbacks.iter().cloned())
            .collect::<Vec<_>>()
    };
    defs.families
        .insert(FontFamily::Proportional, with("Inter"));
    defs.families
        .insert(FontFamily::Monospace, with("JetBrains Mono"));
    defs.families
        .insert(semibold_family(), with("Inter SemiBold"));
    defs
}

// ---- egui style --------------------------------------------------------------

/// Install fonts and the dark theme on `ctx`.
pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, ui_font(12.0)),
            (TextStyle::Body, ui_font(13.0)),
            (TextStyle::Button, ui_font(13.0)),
            (TextStyle::Heading, semibold(18.0)),
            (TextStyle::Monospace, mono(13.0)),
        ]
        .into();
        style.visuals = visuals();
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
}

fn visuals() -> Visuals {
    let mut v = Visuals::dark();
    let r4 = CornerRadius::same(6);
    v.override_text_color = None;
    v.panel_fill = BG_EDITOR;
    v.window_fill = BG_BAR;
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.window_corner_radius = CornerRadius::same(10);
    v.window_shadow = Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(110),
    };
    v.popup_shadow = Shadow {
        offset: [0, 4],
        blur: 12,
        spread: 0,
        color: Color32::from_black_alpha(90),
    };
    v.menu_corner_radius = CornerRadius::same(8);
    v.extreme_bg_color = BG_EDITOR;
    v.text_edit_bg_color = Some(BG_EDITOR);
    v.faint_bg_color = BG_CARD;
    v.code_bg_color = BG_BUTTON;
    v.hyperlink_color = INFO;
    v.warn_fg_color = WARNING;
    v.error_fg_color = ERROR;
    v.selection.bg_fill = SELECTION;
    v.selection.stroke = Stroke::new(1.0, TEXT_EMPHASIS);
    v.text_cursor.stroke = Stroke::new(2.0, TEXT_EMPHASIS);

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = BG_BAR;
    w.noninteractive.weak_bg_fill = BG_BAR;
    w.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    w.noninteractive.corner_radius = r4;

    w.inactive.bg_fill = BG_BUTTON;
    w.inactive.weak_bg_fill = BG_BUTTON;
    w.inactive.bg_stroke = Stroke::new(1.0, BORDER_BUTTON);
    w.inactive.fg_stroke = Stroke::new(1.0, TEXT_EMPHASIS);
    w.inactive.corner_radius = r4;

    w.hovered.bg_fill = hex(0x43454A);
    w.hovered.weak_bg_fill = hex(0x43454A);
    w.hovered.bg_stroke = Stroke::new(1.0, BORDER_BUTTON);
    w.hovered.fg_stroke = Stroke::new(1.0, TEXT_EMPHASIS);
    w.hovered.corner_radius = r4;
    w.hovered.expansion = 0.0;

    w.active.bg_fill = hex(0x4E5157);
    w.active.weak_bg_fill = hex(0x4E5157);
    w.active.bg_stroke = Stroke::new(1.0, ACCENT);
    w.active.fg_stroke = Stroke::new(1.0, TEXT_EMPHASIS);
    w.active.corner_radius = r4;
    w.active.expansion = 0.0;

    w.open.bg_fill = BG_BUTTON;
    w.open.weak_bg_fill = BG_BUTTON;
    w.open.bg_stroke = Stroke::new(1.0, BORDER_BUTTON);
    w.open.fg_stroke = Stroke::new(1.0, TEXT_EMPHASIS);
    w.open.corner_radius = r4;
    v
}

/// Terminal ANSI palette (normal 0–7, bright 8–15), tuned to the theme.
pub const ANSI: [Color32; 16] = [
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
];

/// xterm 256-colour index → colour.
pub fn xterm_color(i: u8) -> Color32 {
    match i {
        0..=15 => ANSI[i as usize],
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
