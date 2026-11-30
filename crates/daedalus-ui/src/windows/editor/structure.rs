//! Structure tool window (Structure artboard): members of the active file
//! with kind badges (C class, ƒ function, ● field), nesting, a filter,
//! sort and fields toggles; click jumps to the declaration.

use std::sync::Arc;

use daedalus_core::outline::{self, Member, MemberKind};
use daedalus_core::{AppState, Command, CommandBus, StructureViewAction, WindowId};
use egui::{Align2, Color32, Rect, ScrollArea, Sense, Stroke, Ui, pos2, vec2};

use crate::theme;
use crate::widgets;

const HEAD_H: f32 = 34.0;
const ROW_H: f32 = 26.0;
const FOOT_H: f32 = 28.0;

fn act(bus: &mut CommandBus, a: StructureViewAction) {
    bus.push(Command::StructureView(a));
}

fn badge(kind: MemberKind) -> (&'static str, Color32) {
    match kind {
        MemberKind::Class => ("C", theme::syntax::ty()),
        MemberKind::Function => ("ƒ", theme::syntax::function()),
        MemberKind::Field => ("●", theme::accent()),
    }
}

/// Members of the active tab, cached per tab and buffer version. Shared
/// (`Arc`), so the Structure window and the breadcrumbs do not copy the
/// list every frame.
pub(crate) fn members_of(ui: &Ui, state: &AppState) -> Option<(String, Arc<Vec<Member>>)> {
    let i = state.active_editor?;
    let tab = state.editors.get(i)?;
    let syntax = tab.syntax.as_ref()?;
    let key = crate::editor_view::tab_key(tab, i).with("structure_cache");
    let version = tab.buffer.version();
    let cached: Option<(u64, Arc<Vec<Member>>)> = ui.data(|d| d.get_temp(key));
    if let Some((v, m)) = cached
        && v == version
    {
        return Some((tab.title.clone(), m));
    }
    let m = Arc::new(outline::members(tab.language, syntax, tab.buffer.rope()));
    ui.data_mut(|d| d.insert_temp(key, (version, Arc::clone(&m))));
    Some((tab.title.clone(), m))
}

pub fn show(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    let full = ui.available_rect_before_wrap();
    let p = ui.painter().clone();
    let view = &state.structure_view;
    let data = members_of(ui, state);

    // Header: title, file, sort and fields toggles, hide.
    let head = Rect::from_min_size(full.min, vec2(full.width(), HEAD_H));
    p.rect_filled(head, 0.0, theme::bg_bar());
    p.hline(
        head.x_range(),
        head.bottom() - 0.5,
        Stroke::new(1.0, theme::border()),
    );
    let t = p.text(
        pos2(head.left() + 12.0, head.center().y),
        Align2::LEFT_CENTER,
        "Structure",
        theme::semibold(13.0),
        theme::accent(),
    );
    if let Some((title, _)) = &data {
        p.text(
            pos2(t.right() + 10.0, head.center().y),
            Align2::LEFT_CENTER,
            title,
            theme::ui_font(12.0),
            theme::text_secondary(),
        );
    }
    let toggle = |ui: &mut Ui, x: f32, glyph: &str, on: bool, tip: &str| {
        let r = Rect::from_center_size(pos2(x, head.center().y), vec2(22.0, 22.0));
        let resp = ui
            .interact(
                r,
                ui.scope_id().with(("structure_head", glyph)),
                Sense::click(),
            )
            .on_hover_text(tip);
        if on {
            ui.painter().rect_filled(r, 3.0, theme::bg_button());
        } else if resp.hovered() {
            ui.painter().rect_filled(r, 3.0, theme::hover());
        }
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            glyph,
            theme::ui_font(13.0),
            if on {
                theme::text_emphasis()
            } else {
                theme::text_secondary()
            },
        );
        resp.clicked()
    };
    if toggle(ui, head.right() - 16.0, "–", false, "Hide (Alt+7)") {
        bus.push(Command::CloseWindow(WindowId::Structure));
    }
    if toggle(
        ui,
        head.right() - 42.0,
        "≡",
        view.hide_fields,
        "Hide fields",
    ) {
        act(bus, StructureViewAction::ToggleFields);
    }
    if toggle(
        ui,
        head.right() - 68.0,
        "⇅",
        view.sort_alpha,
        "Sort alphabetically",
    ) {
        act(bus, StructureViewAction::ToggleSort);
    }

    // Filter field.
    let filter_rect = Rect::from_min_size(
        pos2(full.left() + 10.0, head.bottom() + 8.0),
        vec2(full.width() - 20.0, 28.0),
    );
    let mut fui = ui.new_child(egui::UiBuilder::new().max_rect(filter_rect));
    if let Some(v) = widgets::text_input(
        &mut fui,
        "structure_filter",
        &view.filter,
        filter_rect.width(),
        "Filter members",
        false,
    ) {
        act(bus, StructureViewAction::SetFilter(v));
    }

    let foot = Rect::from_min_max(pos2(full.left(), full.bottom() - FOOT_H), full.max);
    p.hline(
        foot.x_range(),
        foot.top() + 0.5,
        Stroke::new(1.0, theme::border()),
    );
    let body = Rect::from_min_max(
        pos2(full.left(), filter_rect.bottom() + 8.0),
        pos2(full.right(), foot.top()),
    );
    let Some((_, members)) = data else {
        let msg = match state.active_tab() {
            None => "Open a file to see its structure.",
            Some(_) => "No outline for this file type.",
        };
        p.text(
            body.center(),
            Align2::CENTER_CENTER,
            msg,
            theme::ui_font(13.0),
            theme::text_secondary(),
        );
        ui.allocate_rect(full, Sense::hover());
        return;
    };
    let members_n = members
        .iter()
        .filter(|m| m.kind != MemberKind::Class)
        .count();
    let classes_n = members.len() - members_n;
    p.text(
        pos2(foot.left() + 12.0, foot.center().y),
        Align2::LEFT_CENTER,
        format!(
            "{members_n} member{} · {classes_n} class{}",
            if members_n == 1 { "" } else { "s" },
            if classes_n == 1 { "" } else { "es" }
        ),
        theme::ui_font(12.0),
        theme::text_dim(),
    );

    let needle = view.filter.trim().to_lowercase();
    let mut rows: Vec<&Member> = members
        .iter()
        .filter(|m| !(view.hide_fields && m.kind == MemberKind::Field))
        .filter(|m| needle.is_empty() || m.name.to_lowercase().contains(&needle))
        .collect();
    let flat = view.sort_alpha || !needle.is_empty();
    if view.sort_alpha {
        rows.sort_by(|a, b| {
            a.kind
                .cmp(&b.kind)
                .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
    }
    let caret_line = state.active_tab().map(|t| t.buffer.cursor_line_col().line);
    // The member the caret is in: the last one starting at or above it.
    let current = caret_line.and_then(|l| {
        rows.iter()
            .rposition(|m| m.line <= l)
            .filter(|_| !view.sort_alpha)
    });

    let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(body));
    bui.set_clip_rect(body);
    ScrollArea::vertical()
        .id_salt("structure_rows")
        .auto_shrink(false)
        .show_rows(&mut bui, ROW_H, rows.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for i in range {
                let m = rows[i];
                let (r, resp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
                let painter = ui.painter();
                if current == Some(i) {
                    painter.rect_filled(r.shrink2(vec2(6.0, 1.0)), 3.0, theme::selection());
                } else if resp.hovered() {
                    painter.rect_filled(r.shrink2(vec2(6.0, 1.0)), 3.0, theme::hover());
                }
                let depth = if flat { 0 } else { m.depth.min(6) };
                let x = r.left() + 14.0 + depth as f32 * 18.0;
                let (glyph, color) = badge(m.kind);
                painter.text(
                    pos2(x + 6.0, r.center().y),
                    Align2::CENTER_CENTER,
                    glyph,
                    theme::semibold(12.0),
                    color,
                );
                let label = if m.detail.is_empty() {
                    m.name.clone()
                } else {
                    m.detail.clone()
                };
                let room = r.right() - x - 30.0;
                let label = widgets::elide(ui, &label, theme::mono(12.5), room);
                let lr = painter.text(
                    pos2(x + 20.0, r.center().y),
                    Align2::LEFT_CENTER,
                    label,
                    theme::mono(12.5),
                    theme::text_emphasis(),
                );
                if !m.flavour.is_empty() && lr.right() + 60.0 < r.right() {
                    painter.text(
                        pos2(lr.right() + 10.0, r.center().y),
                        Align2::LEFT_CENTER,
                        &m.flavour,
                        theme::ui_font(12.0),
                        theme::text_dim(),
                    );
                }
                let resp = resp.on_hover_text(format!("Line {}", m.line + 1));
                if resp.clicked() {
                    act(bus, StructureViewAction::Jump(m.line));
                }
            }
        });
    ui.allocate_rect(full, Sense::hover());
}
