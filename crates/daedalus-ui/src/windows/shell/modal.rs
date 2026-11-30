//! Shared chrome for modal dialogs: title row with ×, body, footer buttons.

use egui::{Align, Align2, Frame, Layout, Margin, Sense, Stroke, Ui, pos2, vec2};

use crate::icons::{self, Icon};
use crate::theme;

/// What the user did with the modal chrome this frame.
#[derive(Default)]
pub struct ModalResponse {
    /// × clicked, Escape pressed or backdrop clicked.
    pub dismissed: bool,
}

/// Show a modal of `size` (clamped to the screen) with a 42 px title row.
/// `body` gets the area between title and footer; `footer` lays out
/// right-to-left.
pub fn show(
    ctx: &egui::Context,
    id: impl std::hash::Hash + std::fmt::Debug,
    title: &str,
    size: egui::Vec2,
    body: impl FnOnce(&mut Ui),
    footer: impl FnOnce(&mut Ui),
) -> ModalResponse {
    show_impl(ctx, id, title, size, 42.0, Some(56.0), body, footer)
}

/// Title row only: `body` gets everything below it (the wizard and the
/// two-column dialogs put their buttons inside the content column).
pub fn show_bare(
    ctx: &egui::Context,
    id: impl std::hash::Hash + std::fmt::Debug,
    title: &str,
    size: egui::Vec2,
    title_h: f32,
    body: impl FnOnce(&mut Ui),
) -> ModalResponse {
    show_impl(ctx, id, title, size, title_h, None, body, |_| {})
}

#[allow(clippy::too_many_arguments)]
fn show_impl(
    ctx: &egui::Context,
    id: impl std::hash::Hash + std::fmt::Debug,
    title: &str,
    size: egui::Vec2,
    title_h: f32,
    footer_h: Option<f32>,
    body: impl FnOnce(&mut Ui),
    footer: impl FnOnce(&mut Ui),
) -> ModalResponse {
    let screen = ctx.content_rect();
    let size = size.min(screen.size() - vec2(48.0, 48.0));
    let mut out = ModalResponse::default();
    let modal = egui::Modal::new(egui::Id::unique(id))
        .backdrop_color(egui::Color32::from_black_alpha(120))
        .frame(
            Frame::new()
                .fill(theme::bg_bar())
                .stroke(Stroke::new(1.0, theme::border()))
                .corner_radius(8)
                .shadow(ctx.global_style().visuals.window_shadow),
        )
        .show(ctx, |ui| {
            ui.set_min_size(size);
            ui.set_max_size(size);
            ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
            let (row, _) = ui.allocate_exact_size(vec2(size.x, title_h), Sense::hover());
            ui.painter().text(
                pos2(row.left() + 16.0, row.center().y),
                Align2::LEFT_CENTER,
                title,
                theme::semibold(14.0),
                theme::text_emphasis(),
            );
            ui.painter().hline(
                row.x_range(),
                row.bottom() - 0.5,
                Stroke::new(1.0, theme::border()),
            );
            let close = egui::Rect::from_center_size(
                pos2(row.right() - 20.0, row.center().y),
                vec2(22.0, 22.0),
            );
            let resp = ui.interact(close, ui.scope_id().with("modal_x"), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(close, 4.0, theme::hover());
            }
            icons::paint(
                ui.painter(),
                close.shrink(4.0),
                Icon::Close,
                theme::text_secondary(),
            );
            out.dismissed |= resp.clicked();

            let body_h = (size.y - title_h - footer_h.unwrap_or(0.0)).max(0.0);
            let (body_rect, _) = ui.allocate_exact_size(vec2(size.x, body_h), Sense::hover());
            let mut body_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(body_rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            body_ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
            body(&mut body_ui);

            let Some(footer_h) = footer_h else { return };
            let (foot, _) = ui.allocate_exact_size(vec2(size.x, footer_h), Sense::hover());
            ui.painter().hline(
                foot.x_range(),
                foot.top() + 0.5,
                Stroke::new(1.0, theme::border()),
            );
            let mut foot_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(foot.shrink2(vec2(16.0, 13.0)))
                    .layout(Layout::right_to_left(Align::Center)),
            );
            foot_ui.spacing_mut().item_spacing.x = 8.0;
            footer(&mut foot_ui);
        });
    out.dismissed |= modal.should_close();
    out
}

/// Standard inner padding for a modal body.
pub fn padded(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    Frame::new()
        .inner_margin(Margin::symmetric(20, 16))
        .show(ui, add);
}
