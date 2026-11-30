//! Small reusable widgets styled to the artboards.

use egui::{
    Align2, Color32, CornerRadius, FontId, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2,
    pos2, vec2,
};

use crate::icons::{self, Icon};
use crate::theme;

/// Frameless square icon button (toolbar / tool strip).
pub fn icon_button(ui: &mut Ui, icon: Icon, color: Color32, tooltip: &str) -> Response {
    icon_toggle(ui, icon, color, false, tooltip, vec2(28.0, 26.0))
}

/// Icon button with a selected state (tool strip). Selected shows the button fill.
pub fn icon_toggle(
    ui: &mut Ui,
    icon: Icon,
    color: Color32,
    selected: bool,
    tooltip: &str,
    size: Vec2,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let bg = if selected {
            theme::accent_tint(34)
        } else if resp.hovered() {
            theme::hover()
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, 6.0, bg);
        icons::paint(
            ui.painter(),
            icons::icon_rect(rect.center(), 16.0),
            icon,
            color,
        );
    }
    resp.on_hover_text(tooltip)
}

fn pill_outer_width(text_w: f32, lead_w: f32, min_width: f32) -> f32 {
    (10.0 + lead_w + text_w + 8.0 + 10.0 + 10.0).max(min_width)
}

/// Width [`pill`] takes for `text` (with a lead mark when `lead`).
pub fn pill_width(ui: &Ui, text: &str, lead: bool, min_width: f32) -> f32 {
    let galley =
        ui.painter()
            .layout_no_wrap(text.into(), theme::ui_font(13.0), theme::text_emphasis());
    pill_outer_width(galley.size().x, if lead { 14.0 } else { 0.0 }, min_width)
}

/// Rounded pill on the title bar: `● labyrinth-core v`.
pub fn pill(ui: &mut Ui, text: &str, lead: Option<PillLead>, min_width: f32) -> Response {
    let font = theme::ui_font(13.0);
    let galley = ui
        .painter()
        .layout_no_wrap(text.into(), font, theme::text_emphasis());
    let lead_w = if lead.is_some() { 14.0 } else { 0.0 };
    let w = pill_outer_width(galley.size().x, lead_w, min_width);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let fill = if resp.hovered() {
            theme::border_button()
        } else {
            theme::bg_button()
        };
        p.rect_filled(rect, 6.0, fill);
        let mut x = rect.left() + 10.0;
        let cy = rect.center().y;
        match lead {
            Some(PillLead::Dot(c)) => {
                p.circle_filled(egui::pos2(x + 4.0, cy), 4.0, c);
            }
            Some(PillLead::Play(c)) => {
                let pts = vec![
                    egui::pos2(x, cy - 4.5),
                    egui::pos2(x + 9.0, cy),
                    egui::pos2(x, cy + 4.5),
                ];
                p.add(egui::Shape::convex_polygon(pts, c, Stroke::NONE));
            }
            None => {}
        }
        x += lead_w;
        p.galley(
            egui::pos2(x, cy - galley.size().y / 2.0),
            galley,
            theme::text_emphasis(),
        );
        icons::paint(
            p,
            icons::icon_rect(egui::pos2(rect.right() - 14.0, cy), 12.0),
            Icon::ChevronDown,
            theme::text_dim(),
        );
    }
    resp
}

#[derive(Clone, Copy)]
pub enum PillLead {
    Dot(Color32),
    Play(Color32),
}

/// Button variants from the dialogs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    /// Bronze fill, dark text (Next, Create, Apply, New Project).
    Accent,
    /// Blue fill, white text (OK).
    Primary,
    /// Grey fill with border (Cancel, Back, Open).
    Secondary,
}

pub fn button(ui: &mut Ui, kind: ButtonKind, text: &str) -> Response {
    button_sized(ui, kind, text, None, 30.0)
}

/// `width: None` sizes the button to its label.
pub fn button_sized(
    ui: &mut Ui,
    kind: ButtonKind,
    text: &str,
    width: Option<f32>,
    height: f32,
) -> Response {
    let font = match kind {
        ButtonKind::Secondary => theme::ui_font(13.0),
        _ => theme::semibold(13.0),
    };
    let (fill, fg, stroke) = match kind {
        ButtonKind::Accent => (theme::accent(), theme::on_accent(), Stroke::NONE),
        ButtonKind::Primary => (theme::primary_blue(), Color32::WHITE, Stroke::NONE),
        ButtonKind::Secondary => (
            theme::bg_button(),
            theme::text_emphasis(),
            Stroke::new(1.0, theme::border_button()),
        ),
    };
    let galley = ui.painter().layout_no_wrap(text.into(), font, fg);
    let w = width.unwrap_or(galley.size().x + 32.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, height), Sense::click());
    if ui.is_rect_visible(rect) {
        let (fill, fg) = if ui.is_enabled() {
            (fill, fg)
        } else {
            (fill.gamma_multiply(0.45), fg.gamma_multiply(0.6))
        };
        let fill = if resp.is_pointer_button_down_on() {
            fill.gamma_multiply(0.85)
        } else if resp.hovered() {
            fill.gamma_multiply(1.12)
        } else {
            fill
        };
        let p = ui.painter();
        p.rect(rect, 6.0, fill, stroke, StrokeKind::Inside);
        if kind != ButtonKind::Secondary && ui.is_enabled() {
            // Soft top highlight so filled buttons read as raised.
            p.hline(
                rect.x_range().shrink(5.0),
                rect.top() + 0.5,
                Stroke::new(1.0, Color32::from_white_alpha(40)),
            );
        }
        if resp.has_focus() {
            p.rect_stroke(
                rect.expand(2.0),
                8.0,
                Stroke::new(1.5, theme::accent_tint(140)),
                StrokeKind::Inside,
            );
        }
        let pos = if width.is_some() && w > 200.0 {
            egui::pos2(rect.left() + 14.0, rect.center().y - galley.size().y / 2.0)
        } else {
            rect.center() - galley.size() / 2.0
        };
        p.galley(pos, galley, fg);
    }
    resp
}

/// Text label rotated 90° clockwise (right tool strip).
pub fn vertical_label(ui: &mut Ui, text: &str, selected: bool) -> Response {
    let font = theme::ui_font(12.0);
    let color = if selected {
        theme::text_emphasis()
    } else {
        theme::icon()
    };
    let galley = ui.painter().layout_no_wrap(text.into(), font, color);
    let size = vec2(26.0, galley.size().x + 16.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        if selected || resp.hovered() {
            let bg = if selected {
                theme::accent_tint(34)
            } else {
                theme::hover()
            };
            ui.painter().rect_filled(rect, 6.0, bg);
        }
        // Rotated text pivots around its top-left corner.
        let pos = egui::pos2(rect.center().x + galley.size().y / 2.0, rect.top() + 8.0);
        ui.painter().add(
            egui::epaint::TextShape::new(pos, galley, color)
                .with_angle(std::f32::consts::FRAC_PI_2),
        );
    }
    resp
}

/// A clickable text tab in a tool-window header ("Run", "Problems"):
/// takes the header's full height; the active tab gets an accent underline.
pub fn header_tab(ui: &mut Ui, text: &str, active: bool) -> Response {
    let (font, color) = if active {
        (theme::semibold(12.0), theme::text_emphasis())
    } else {
        (theme::ui_font(12.0), theme::text_secondary())
    };
    let galley = ui.painter().layout_no_wrap(text.into(), font, color);
    let h = ui.available_height().max(galley.size().y + 10.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 8.0, h), Sense::click());
    let color = if resp.hovered() && !active {
        theme::text_emphasis()
    } else {
        color
    };
    let p = ui.painter();
    p.galley(rect.center() - galley.size() / 2.0, galley, color);
    if active {
        p.rect_filled(
            Rect::from_min_max(pos2(rect.left(), rect.bottom() - 2.0), rect.max),
            1.0,
            theme::accent(),
        );
    } else if resp.hovered() {
        p.rect_filled(
            Rect::from_min_max(pos2(rect.left(), rect.bottom() - 2.0), rect.max),
            1.0,
            theme::border_button(),
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Small rounded chip ("MazeApp" next to the Run tab).
pub fn chip(ui: &mut Ui, text: &str) -> Response {
    let font = theme::ui_font(12.0);
    let galley = ui
        .painter()
        .layout_no_wrap(text.into(), font, theme::text_emphasis());
    let (rect, resp) = ui.allocate_exact_size(galley.size() + vec2(16.0, 4.0), Sense::hover());
    ui.painter().rect_filled(rect, 5.0, theme::bg_button());
    ui.painter().galley(
        rect.center() - galley.size() / 2.0,
        galley,
        theme::text_emphasis(),
    );
    resp
}

/// Coloured text without allocating a full `RichText` chain at call sites.
pub fn text(ui: &mut Ui, s: impl Into<String>, font: FontId, color: Color32) -> Response {
    ui.add(
        egui::Label::new(egui::RichText::new(s).font(font).color(color))
            .selectable(false)
            .wrap_mode(egui::TextWrapMode::Extend),
    )
}

/// Paint a horizontal hairline across `ui`'s full width at its cursor.
pub fn hairline(ui: &mut Ui) {
    let r = ui.available_rect_before_wrap();
    ui.painter()
        .hline(r.x_range(), r.top(), Stroke::new(1.0, theme::border()));
}

pub fn corner(r: u8) -> CornerRadius {
    CornerRadius::same(r)
}

/// Square 14 px checkbox with label (accent fill when on), as in the dialogs.
/// Returns the response; `clicked()` means "toggle".
pub fn checkbox(ui: &mut Ui, on: bool, label: &str) -> Response {
    let font = theme::ui_font(13.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.into(), font, theme::text_emphasis());
    let size = vec2(14.0 + 8.0 + galley.size().x, galley.size().y.max(20.0));
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let bx = egui::Rect::from_min_size(
            egui::pos2(rect.left(), rect.center().y - 7.0),
            vec2(14.0, 14.0),
        );
        if on {
            p.rect_filled(bx, 3.0, theme::accent());
            let pts = vec![
                egui::pos2(bx.left() + 3.0, bx.center().y),
                egui::pos2(bx.left() + 6.0, bx.bottom() - 3.5),
                egui::pos2(bx.right() - 3.0, bx.top() + 3.5),
            ];
            p.add(egui::Shape::line(pts, Stroke::new(1.6, theme::on_accent())));
        } else {
            let stroke = if resp.hovered() {
                theme::text_secondary()
            } else {
                theme::text_dim()
            };
            p.rect_stroke(bx, 3.0, Stroke::new(1.0, stroke), StrokeKind::Inside);
        }
        p.galley(
            egui::pos2(bx.right() + 8.0, rect.center().y - galley.size().y / 2.0),
            galley,
            theme::text_emphasis(),
        );
    }
    resp
}

/// Small monospace key chip ("Esc", "Shift Shift").
pub fn kbd(ui: &mut Ui, text: &str) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.into(), theme::mono(11.0), theme::text_dim());
    let (rect, resp) = ui.allocate_exact_size(galley.size() + vec2(12.0, 4.0), Sense::hover());
    ui.painter().rect(
        rect,
        4.0,
        theme::bg_bar(),
        Stroke::new(1.0, theme::border_input()),
        StrokeKind::Inside,
    );
    ui.painter().galley(
        rect.center() - galley.size() / 2.0,
        galley,
        theme::text_dim(),
    );
    resp
}

/// Rounded filter chip ("All", "Files"): accent fill when active.
pub fn filter_chip(ui: &mut Ui, text: &str, active: bool) -> Response {
    let (font, fg, bg) = if active {
        (theme::semibold(12.0), theme::on_accent(), theme::accent())
    } else {
        (theme::ui_font(12.0), theme::text(), theme::bg_button())
    };
    let galley = ui.painter().layout_no_wrap(text.into(), font, fg);
    let (rect, resp) = ui.allocate_exact_size(galley.size() + vec2(18.0, 6.0), Sense::click());
    let bg = if resp.hovered() && !active {
        theme::border_button()
    } else {
        bg
    };
    ui.painter().rect_filled(rect, rect.height() / 2.0, bg);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, fg);
    resp
}

/// Small grey label above a form field ("Project name").
pub fn field_label(ui: &mut Ui, label: &str) {
    text(ui, label, theme::ui_font(12.0), theme::text_secondary());
}

/// Single-line text box of `width` × `height`. Returns the new text when the
/// user edited it (views are stateless: the caller turns it into a command).
pub fn text_input(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    value: &str,
    width: f32,
    hint: &str,
    mono: bool,
) -> Option<String> {
    text_input_sized(ui, id_salt, value, vec2(width, 30.0), hint, mono, false).0
}

/// As [`text_input`], with the response and an error outline.
pub fn text_input_sized(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    value: &str,
    size: egui::Vec2,
    hint: &str,
    mono: bool,
    error: bool,
) -> (Option<String>, Response) {
    let mut s = value.to_owned();
    let font = if mono {
        theme::mono(12.0)
    } else {
        theme::ui_font(13.0)
    };
    let edit = egui::TextEdit::singleline(&mut s)
        .id_salt(id_salt)
        .font(font)
        .text_color(theme::text_emphasis())
        .hint_text(egui::RichText::new(hint).color(theme::text_dim()))
        .margin(egui::Margin::symmetric(10, 7))
        .align(egui::Align2::LEFT_CENTER);
    let resp = ui.add_sized(size, edit);
    if error {
        ui.painter().rect_stroke(
            resp.rect,
            6.0,
            Stroke::new(1.0, theme::error()),
            StrokeKind::Inside,
        );
    } else if resp.has_focus() {
        // Focus ring in the edition's accent, with a soft outer glow.
        let p = ui.painter();
        p.rect_stroke(
            resp.rect,
            6.0,
            Stroke::new(1.0, theme::accent()),
            StrokeKind::Inside,
        );
        p.rect_stroke(
            resp.rect.expand(1.5),
            7.5,
            Stroke::new(2.0, theme::accent_tint(60)),
            StrokeKind::Inside,
        );
    }
    let changed = resp.changed() && s != value;
    (changed.then_some(s), resp)
}

/// Labelled text field with an optional error line underneath.
pub fn labelled_input(
    ui: &mut Ui,
    label: &str,
    value: &str,
    width: f32,
    error: Option<&str>,
    mono: bool,
) -> Option<String> {
    let mut out = None;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        field_label(ui, label);
        out = text_input_sized(
            ui,
            label,
            value,
            vec2(width, 32.0),
            "",
            mono,
            error.is_some(),
        )
        .0;
        if let Some(e) = error {
            text(ui, e, theme::ui_font(12.0), theme::error());
        }
    });
    out
}

/// Styled drop-down. `options` are (label, selected); returns the clicked index.
pub fn dropdown(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    current: &str,
    width: f32,
    options: &[(&str, bool)],
) -> Option<usize> {
    let mut picked = None;
    ui.scope(|ui| {
        let w = &mut ui.visuals_mut().widgets;
        for s in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            s.weak_bg_fill = theme::bg_editor();
            s.bg_stroke = Stroke::new(1.0, theme::border_input());
            s.fg_stroke = Stroke::new(1.0, theme::text_emphasis());
        }
        ui.spacing_mut().interact_size.y = 32.0;
        egui::ComboBox::from_id_salt(id_salt)
            .selected_text(egui::RichText::new(current).color(theme::text_emphasis()))
            .width(width)
            .height(320.0)
            .show_ui(ui, |ui| {
                for (i, (label, selected)) in options.iter().enumerate() {
                    if ui.selectable_label(*selected, *label).clicked() {
                        picked = Some(i);
                    }
                }
            });
    });
    picked
}

/// Blue link text ("Keymap cheat sheet").
pub fn link(ui: &mut Ui, label: &str) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.into(), theme::ui_font(13.0), theme::info());
    let (rect, resp) = ui.allocate_exact_size(galley.size(), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.hovered() {
        ui.painter().hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            Stroke::new(1.0, theme::info()),
        );
    }
    ui.painter().galley(rect.min, galley, theme::info());
    resp
}

/// Navigation row in a dialog's left column (selected: blue fill).
pub fn nav_item(ui: &mut Ui, label: &str, selected: bool, dim: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
    let bg = if selected {
        Some(theme::selection())
    } else if resp.hovered() {
        Some(theme::hover())
    } else {
        None
    };
    if let Some(bg) = bg {
        ui.painter().rect_filled(rect, 4.0, bg);
    }
    let color = match (selected, dim) {
        (true, _) => theme::text_emphasis(),
        (false, true) => theme::text_dim(),
        (false, false) => theme::text(),
    };
    ui.painter().text(
        egui::pos2(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        theme::ui_font(13.0),
        color,
    );
    resp
}

/// Key / value row with a hairline under it (Project Structure, Review).
pub fn kv_row(ui: &mut Ui, key: &str, value: &str, mono: bool, last: bool, line: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
    let p = ui.painter();
    p.text(
        egui::pos2(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        key,
        theme::ui_font(13.0),
        theme::text_secondary(),
    );
    let font = if mono {
        theme::mono(12.0)
    } else {
        theme::ui_font(13.0)
    };
    let key_w = 180.0f32.min(rect.width() / 2.0);
    let clip = egui::Rect::from_min_max(egui::pos2(rect.left() + key_w, rect.top()), rect.max);
    p.with_clip_rect(clip.intersect(p.clip_rect())).text(
        egui::pos2(rect.right(), rect.center().y),
        Align2::RIGHT_CENTER,
        value,
        font,
        theme::text_emphasis(),
    );
    if !last {
        p.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, line));
    }
}

/// Rounded card (BG_CARD fill) around `add`.
pub fn card<R>(ui: &mut Ui, pad: egui::Margin, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(theme::bg_card())
        .stroke(Stroke::new(1.0, theme::bg_editor()))
        .corner_radius(8)
        .inner_margin(pad)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// `text` cut with "…" to fit `max_width` in `font`.
pub fn elide(ui: &Ui, text: &str, font: FontId, max_width: f32) -> String {
    let width = |s: &str| {
        ui.painter()
            .layout_no_wrap(s.to_owned(), font.clone(), Color32::WHITE)
            .size()
            .x
    };
    if width(text) <= max_width {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    // Binary search the longest prefix that fits with the ellipsis.
    let (mut lo, mut hi) = (0, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let s: String = chars[..mid].iter().collect::<String>() + "…";
        if width(&s) <= max_width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    chars[..lo].iter().collect::<String>() + "…"
}
