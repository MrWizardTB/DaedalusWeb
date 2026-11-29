//! Diff window (Diff artboard): HEAD on the left, the working copy on the
//! right, changed lines tinted, ↑ Prev / ↓ Next between hunks, and
//! per-hunk or whole-file revert.

use daedalus_core::diff::RowKind;
use daedalus_core::git_ui::DiffView;
use daedalus_core::{AppState, Command, CommandBus, DiffAction};
use egui::{Align2, Color32, Rect, ScrollArea, Sense, Stroke, Ui, pos2, vec2};

use crate::windows::modal;
use crate::theme;

const LINE_H: f32 = 20.0;
const GUTTER_W: f32 = 44.0;
const BAR_H: f32 = 36.0;
const SIDE_HEAD_H: f32 = 26.0;
const FOOT_H: f32 = 30.0;

const DEL_BG: Color32 = Color32::from_rgb(0x48, 0x2A, 0x2E);
const ADD_BG: Color32 = Color32::from_rgb(0x2A, 0x3D, 0x2E);
const CHANGE_BG: Color32 = Color32::from_rgb(0x2B, 0x35, 0x48);
const CURRENT: Color32 = Color32::from_rgba_premultiplied(0x56, 0xA8, 0xF5, 0x30);

pub fn show(ctx: &egui::Context, state: &AppState, bus: &mut CommandBus) {
    let Some(d) = &state.diff else {
        return;
    };
    let mut cmds = Vec::new();
    let keys = ctx.input(|i| {
        (
            i.key_pressed(egui::Key::F7) && !i.modifiers.shift,
            i.key_pressed(egui::Key::F7) && i.modifiers.shift,
        )
    });
    if keys.0 {
        cmds.push(Command::Diff(DiffAction::Next));
    }
    if keys.1 {
        cmds.push(Command::Diff(DiffAction::Prev));
    }
    let screen = ctx.content_rect().size();
    let size = vec2(
        1280.0f32.min(screen.x - 48.0),
        600.0f32.max(screen.y * 0.7).min(screen.y - 48.0),
    );
    let r = modal::show_bare(ctx, "diff", "Diff", size, 0.0, |ui| body(ui, d, &mut cmds));
    if r.dismissed {
        cmds.push(Command::Diff(DiffAction::Close));
    }
    for c in cmds {
        bus.push(c);
    }
}

fn bar_button(ui: &mut Ui, rect: Rect, label: &str, enabled: bool) -> bool {
    let resp = ui.interact(rect, ui.scope_id().with(label), Sense::click());
    let fill = if enabled && resp.hovered() {
        theme::BORDER_BUTTON
    } else {
        theme::BG_BUTTON
    };
    ui.painter().rect_filled(rect, 4.0, fill);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        theme::ui_font(13.0),
        if enabled {
            theme::TEXT
        } else {
            theme::TEXT_DIM
        },
    );
    enabled && resp.clicked()
}

fn body(ui: &mut Ui, d: &DiffView, cmds: &mut Vec<Command>) {
    let full = ui.max_rect();
    let p = ui.painter().clone();
    // Toolbar.
    let bar = Rect::from_min_size(full.min, vec2(full.width(), BAR_H));
    p.rect_filled(bar, 0.0, theme::BG_BAR);
    p.hline(
        bar.x_range(),
        bar.bottom() - 0.5,
        Stroke::new(1.0, theme::BORDER),
    );
    let t = p.text(
        pos2(bar.left() + 12.0, bar.center().y),
        Align2::LEFT_CENTER,
        "Diff",
        theme::semibold(13.0),
        theme::ACCENT,
    );
    let name = d.rel.rsplit('/').next().unwrap_or(&d.rel);
    let what = if d.tracked {
        format!("{name} · HEAD vs working tree")
    } else {
        format!("{name} · new file")
    };
    p.text(
        pos2(t.right() + 12.0, bar.center().y),
        Align2::LEFT_CENTER,
        what,
        theme::ui_font(12.0),
        theme::TEXT_SECONDARY,
    );
    let has = !d.sbs.hunks.is_empty();
    let close = Rect::from_min_size(pos2(bar.right() - 40.0, bar.top() + 7.0), vec2(28.0, 22.0));
    if bar_button(ui, close, "×", true) {
        cmds.push(Command::Diff(DiffAction::Close));
    }
    let next = Rect::from_min_size(pos2(close.left() - 78.0, bar.top() + 7.0), vec2(70.0, 22.0));
    let prev = Rect::from_min_size(pos2(next.left() - 78.0, bar.top() + 7.0), vec2(70.0, 22.0));
    if bar_button(ui, prev, "↑ Prev", has) {
        cmds.push(Command::Diff(DiffAction::Prev));
    }
    if bar_button(ui, next, "↓ Next", has) {
        cmds.push(Command::Diff(DiffAction::Next));
    }
    if has {
        p.text(
            pos2(prev.left() - 12.0, bar.center().y),
            Align2::RIGHT_CENTER,
            format!("change {} of {}", d.hunk + 1, d.sbs.hunks.len()),
            theme::ui_font(12.0),
            theme::TEXT_DIM,
        );
    }

    // Footer.
    let foot = Rect::from_min_max(pos2(full.left(), full.bottom() - FOOT_H), full.max);
    p.hline(
        foot.x_range(),
        foot.top() + 0.5,
        Stroke::new(1.0, theme::BORDER),
    );
    let plural = |n: usize| if n == 1 { "line" } else { "lines" };
    let a = p.text(
        pos2(foot.left() + 12.0, foot.center().y),
        Align2::LEFT_CENTER,
        format!("+{} {}", d.sbs.added, plural(d.sbs.added)),
        theme::ui_font(12.0),
        theme::SUCCESS,
    );
    p.text(
        pos2(a.right() + 12.0, foot.center().y),
        Align2::LEFT_CENTER,
        format!("-{} {}", d.sbs.removed, plural(d.sbs.removed)),
        theme::ui_font(12.0),
        theme::ERROR,
    );
    let revert = Rect::from_min_size(
        pos2(foot.right() - 150.0, foot.top() + 4.0),
        vec2(138.0, 22.0),
    );
    if bar_button(ui, revert, "Revert this change", has) {
        cmds.push(Command::Diff(DiffAction::RevertHunk(d.hunk)));
    }
    let accept = Rect::from_min_size(
        pos2(revert.left() - 88.0, foot.top() + 4.0),
        vec2(80.0, 22.0),
    );
    if bar_button(ui, accept, "Accept", true) {
        cmds.push(Command::Diff(DiffAction::Close));
    }
    let all = Rect::from_min_size(
        pos2(accept.left() - 98.0, foot.top() + 4.0),
        vec2(90.0, 22.0),
    );
    if bar_button(ui, all, "Revert all", has && d.tracked) {
        cmds.push(Command::Diff(DiffAction::RevertAll));
    }

    // Two synchronised panes in one scroll area: rows line up by design.
    let pane = Rect::from_min_max(
        pos2(full.left(), bar.bottom()),
        pos2(full.right(), foot.top()),
    );
    let half = pane.width() / 2.0;
    for (i, title) in ["HEAD (before)", "Working tree (after)"].iter().enumerate() {
        let h = Rect::from_min_size(
            pos2(pane.left() + half * i as f32, pane.top()),
            vec2(half, SIDE_HEAD_H),
        );
        p.rect_filled(h, 0.0, theme::BG_CARD);
        p.text(
            pos2(h.left() + 12.0, h.center().y),
            Align2::LEFT_CENTER,
            title,
            theme::ui_font(12.0),
            theme::TEXT_SECONDARY,
        );
    }
    let rows_rect = Rect::from_min_max(pos2(pane.left(), pane.top() + SIDE_HEAD_H), pane.max);
    p.vline(
        pane.center().x,
        pane.y_range(),
        Stroke::new(1.0, theme::BORDER),
    );
    let mut rui = ui.new_child(egui::UiBuilder::new().max_rect(rows_rect));
    rui.set_clip_rect(rows_rect);
    if d.sbs.rows.is_empty() || !has {
        rui.painter().text(
            rows_rect.center(),
            Align2::CENTER_CENTER,
            "No differences",
            theme::ui_font(13.0),
            theme::TEXT_SECONDARY,
        );
        return;
    }
    let old = d.old_lines();
    let new = d.new_lines();
    let current = d.sbs.hunks.get(d.hunk).map(|h| h.rows.clone());
    let mut area = ScrollArea::vertical()
        .id_salt("diff_rows")
        .auto_shrink(false);
    // Jump to the current hunk when it changes.
    let jump_id = egui::Id::unique("diff_last_hunk");
    let last: Option<(String, usize)> = rui.data(|m| m.get_temp(jump_id));
    if last.as_ref() != Some(&(d.rel.clone(), d.hunk))
        && let Some(r) = &current
    {
        area = area
            .vertical_scroll_offset((r.start as f32 * LINE_H - rows_rect.height() / 3.0).max(0.0));
        rui.data_mut(|m| m.insert_temp(jump_id, (d.rel.clone(), d.hunk)));
    }
    ui.spacing_mut().item_spacing.y = 0.0;
    area.show_rows(&mut rui, LINE_H, d.sbs.rows.len(), |ui, range| {
        for i in range {
            let row = d.sbs.rows[i];
            let (rect, resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), LINE_H), Sense::click());
            let left = Rect::from_min_size(rect.min, vec2(half, LINE_H));
            let right = Rect::from_min_max(pos2(rect.left() + half, rect.top()), rect.max);
            let (lbg, rbg) = match row.kind {
                RowKind::Same => (None, None),
                RowKind::Changed => (Some(DEL_BG), Some(CHANGE_BG)),
                RowKind::Deleted => (Some(DEL_BG), None),
                RowKind::Inserted => (None, Some(ADD_BG)),
            };
            let painter = ui.painter();
            if let Some(c) = lbg {
                painter.rect_filled(left, 0.0, c);
            }
            if let Some(c) = rbg {
                painter.rect_filled(right, 0.0, c);
            }
            if current.as_ref().is_some_and(|r| r.contains(&i)) {
                painter.rect_filled(rect, 0.0, CURRENT);
            }
            side(
                painter,
                left,
                row.old.map(|n| (n, old.get(n).copied().unwrap_or(""))),
            );
            side(
                painter,
                right,
                row.new.map(|n| (n, new.get(n).copied().unwrap_or(""))),
            );
            painter.vline(
                right.left() + 0.5,
                rect.y_range(),
                Stroke::new(1.0, theme::BORDER),
            );
            // Clicking a changed row makes its hunk current.
            if resp.clicked()
                && row.kind != RowKind::Same
                && let Some(h) = d.sbs.hunks.iter().position(|h| h.rows.contains(&i))
            {
                let steps = (h + d.sbs.hunks.len() - d.hunk) % d.sbs.hunks.len();
                for _ in 0..steps {
                    cmds.push(Command::Diff(DiffAction::Next));
                }
            }
        }
    });
}

fn side(p: &egui::Painter, rect: Rect, line: Option<(usize, &str)>) {
    let Some((n, text)) = line else { return };
    p.text(
        pos2(rect.left() + GUTTER_W - 10.0, rect.center().y),
        Align2::RIGHT_CENTER,
        (n + 1).to_string(),
        theme::mono(12.0),
        theme::GUTTER_TEXT,
    );
    let text = text.trim_end_matches(['\n', '\r']).replace('\t', "    ");
    p.with_clip_rect(rect).text(
        pos2(rect.left() + GUTTER_W, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        theme::mono(13.0),
        theme::TEXT,
    );
}
