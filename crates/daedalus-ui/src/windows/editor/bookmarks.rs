//! Bookmarks tool window (Bookmarks artboard): numbered bookmarks with
//! coloured digit badges, then unnumbered ones with a star; click opens,
//! right-click removes. Footer counts them.

use daedalus_core::bookmarks::{self, DIGIT_COLORS};
use daedalus_core::{AppState, BookmarkAction, Command, CommandBus, WindowId};
use egui::{Align2, Color32, Rect, ScrollArea, Sense, Stroke, Ui, pos2, vec2};

use crate::theme;

const HEAD_H: f32 = 34.0;
const ROW_H: f32 = 30.0;
const FOOT_H: f32 = 28.0;

pub fn digit_color(d: u8) -> Color32 {
    let c = DIGIT_COLORS[d as usize % DIGIT_COLORS.len()];
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

fn act(bus: &mut CommandBus, a: BookmarkAction) {
    bus.push(Command::Bookmark(a));
}

pub fn show(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    let full = ui.available_rect_before_wrap();
    let p = ui.painter().clone();
    let head = Rect::from_min_size(full.min, vec2(full.width(), HEAD_H));
    p.rect_filled(head, 0.0, theme::bg_bar());
    p.hline(
        head.x_range(),
        head.bottom() - 0.5,
        Stroke::new(1.0, theme::border()),
    );
    p.text(
        pos2(head.left() + 12.0, head.center().y),
        Align2::LEFT_CENTER,
        "Bookmarks",
        theme::semibold(13.0),
        theme::accent(),
    );
    let button = |ui: &mut Ui, x: f32, glyph: &str, tip: &str| {
        let r = Rect::from_center_size(pos2(x, head.center().y), vec2(22.0, 22.0));
        let resp = ui
            .interact(r, ui.scope_id().with(("bm_head", glyph)), Sense::click())
            .on_hover_text(tip);
        if resp.hovered() {
            ui.painter().rect_filled(r, 3.0, theme::hover());
        }
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            glyph,
            theme::ui_font(14.0),
            theme::text_secondary(),
        );
        resp
    };
    let hide = button(ui, head.right() - 16.0, "–", "Hide (Alt+2)");
    if hide.clicked() {
        bus.push(Command::CloseWindow(WindowId::Bookmarks));
    }
    let more = button(ui, head.right() - 42.0, "⋯", "More");
    egui::Popup::menu(&more).show(|ui| {
        if ui
            .add_enabled(
                !state.bookmarks.is_empty(),
                egui::Button::new("Remove All Bookmarks"),
            )
            .clicked()
        {
            act(bus, BookmarkAction::ClearAll);
            ui.close();
        }
    });
    if button(
        ui,
        head.right() - 68.0,
        "+",
        "Toggle bookmark at caret (F11)",
    )
    .clicked()
    {
        act(bus, BookmarkAction::Toggle);
    }

    let foot = Rect::from_min_max(pos2(full.left(), full.bottom() - FOOT_H), full.max);
    p.hline(
        foot.x_range(),
        foot.top() + 0.5,
        Stroke::new(1.0, theme::border()),
    );
    let n = state.bookmarks.len();
    let numbered = state.bookmarks.iter().filter(|b| b.digit.is_some()).count();
    p.text(
        pos2(foot.left() + 12.0, foot.center().y),
        Align2::LEFT_CENTER,
        format!(
            "{n} bookmark{} · {numbered} numbered",
            if n == 1 { "" } else { "s" }
        ),
        theme::ui_font(12.0),
        theme::text_dim(),
    );

    let body = Rect::from_min_max(
        pos2(full.left(), head.bottom()),
        pos2(full.right(), foot.top()),
    );
    let mut b = ui.new_child(egui::UiBuilder::new().max_rect(body));
    b.set_clip_rect(body);
    if state.project.root.is_none() || n == 0 {
        let msg = if state.project.root.is_none() {
            "Open a project to use bookmarks."
        } else {
            "No bookmarks yet.\nF11 bookmarks the caret line;\nCtrl+Shift+1…9 a numbered one."
        };
        b.painter().text(
            body.center(),
            Align2::CENTER_CENTER,
            msg,
            theme::ui_font(13.0),
            theme::text_secondary(),
        );
        ui.allocate_rect(full, Sense::hover());
        return;
    }
    let order = bookmarks::sorted(&state.bookmarks);
    ScrollArea::vertical()
        .id_salt("bookmarks")
        .auto_shrink(false)
        .show(&mut b, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut last_numbered = None;
            for &i in &order {
                let bm = &state.bookmarks[i];
                let numbered = bm.digit.is_some();
                if last_numbered != Some(numbered) {
                    group_label(
                        ui,
                        if numbered {
                            "Numbered (Ctrl+Shift+0-9)"
                        } else {
                            "Unnumbered"
                        },
                        last_numbered.is_some(),
                    );
                    last_numbered = Some(numbered);
                }
                row(ui, state, i, bus);
            }
        });
    ui.allocate_rect(full, Sense::hover());
}

fn group_label(ui: &mut Ui, text: &str, gap: bool) {
    let h = if gap { 32.0 } else { 28.0 };
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    ui.painter().text(
        pos2(r.left() + 12.0, r.bottom() - 10.0),
        Align2::LEFT_CENTER,
        text,
        theme::ui_font(12.0),
        theme::text_secondary(),
    );
}

fn row(ui: &mut Ui, state: &AppState, i: usize, bus: &mut CommandBus) {
    // Draw from the list the window was given.
    let bm = &state.bookmarks[i];
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(r, 0.0, theme::hover());
    }
    let badge = Rect::from_center_size(pos2(r.left() + 22.0, r.center().y), vec2(18.0, 18.0));
    match bm.digit {
        Some(d) => {
            p.rect_filled(badge, 4.0, digit_color(d));
            p.text(
                badge.center(),
                Align2::CENTER_CENTER,
                d.to_string(),
                theme::semibold(11.0),
                theme::bg_editor(),
            );
        }
        None => {
            p.rect_filled(badge, 4.0, theme::bg_button());
            p.text(
                badge.center(),
                Align2::CENTER_CENTER,
                "★",
                theme::ui_font(11.0),
                theme::text_secondary(),
            );
        }
    }
    let line = format!(":{}", bm.line + 1);
    let lr = p.text(
        pos2(r.right() - 12.0, r.center().y),
        Align2::RIGHT_CENTER,
        &line,
        theme::mono(12.0),
        theme::text_dim(),
    );
    let room = lr.left() - badge.right() - 22.0;
    let label = crate::widgets::elide(ui, &bm.label, theme::ui_font(13.0), room);
    p.text(
        pos2(badge.right() + 10.0, r.center().y),
        Align2::LEFT_CENTER,
        label,
        theme::ui_font(13.0),
        theme::text_emphasis(),
    );
    let tip = format!("{}:{}", bm.path.display(), bm.line + 1);
    let resp = resp.on_hover_text(tip);
    if resp.clicked() {
        act(bus, BookmarkAction::Open(i));
    }
    resp.context_menu(|ui| {
        if ui.button("Go to Bookmark").clicked() {
            act(bus, BookmarkAction::Open(i));
            ui.close();
        }
        if ui.button("Remove Bookmark").clicked() {
            act(bus, BookmarkAction::Remove(i));
            ui.close();
        }
    });
}
