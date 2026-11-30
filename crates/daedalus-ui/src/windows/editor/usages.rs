//! Find Usages (Alt+F7; Alt+Shift+7 on Linux) results and the Rename Symbol dialog (Shift+F6 in
//! the editor). Both come from the language server of the active file:
//! Daedalus Basic by default, or the server picked in Settings.

use daedalus_core::insight_state::UsageItem;
use daedalus_core::{AppState, Command, CommandBus, InsightAction};
use egui::text::{LayoutJob, TextFormat};
use egui::{Align2, Rect, ScrollArea, Sense, Stroke, Ui, pos2, vec2};

use crate::theme;
use crate::widgets::{self, ButtonKind};
use crate::windows::modal;

const ROW_H: f32 = 28.0;

/// "12 usages of carve in 3 files" for the bottom panel header.
pub fn header(ui: &mut Ui, state: &AppState) {
    let Some(u) = &state.usages else { return };
    let text = if u.waiting.is_some() {
        format!("Finding usages of {}…", u.name)
    } else {
        let n = u.items.len();
        let files = u.file_count();
        format!(
            "{n} usage{} of {} in {files} file{}",
            if n == 1 { "" } else { "s" },
            u.name,
            if files == 1 { "" } else { "s" }
        )
    };
    widgets::text(ui, text, theme::ui_font(12.0), theme::text_secondary());
}

enum Row<'a> {
    File(&'a std::path::Path, usize),
    Item(usize, &'a UsageItem),
}

pub fn body(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    let Some(u) = &state.usages else {
        empty(
            ui,
            "Put the caret on a name and press Alt+F7 to list its usages",
        );
        return;
    };
    if u.waiting.is_some() {
        empty(ui, &format!("Finding usages of {}…", u.name));
        return;
    }
    if u.items.is_empty() {
        empty(ui, &format!("No usages of {} found", u.name));
        return;
    }
    let mut rows: Vec<Row<'_>> = Vec::new();
    for (i, item) in u.items.iter().enumerate() {
        if !matches!(rows.last(), Some(Row::Item(_, last)) if last.path == item.path) {
            let n = u.items.iter().filter(|x| x.path == item.path).count();
            rows.push(Row::File(&item.path, n));
        }
        rows.push(Row::Item(i, item));
    }
    let root = state.project.root.as_deref();
    ui.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::vertical()
        .auto_shrink(false)
        .show_rows(ui, ROW_H, rows.len(), |ui, range| {
            for row in &rows[range] {
                let (rect, resp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
                let p = ui.painter();
                let cy = rect.center().y;
                match row {
                    Row::File(path, n) => {
                        let name = path.file_name().unwrap_or_default().to_string_lossy();
                        let r = p.text(
                            pos2(rect.left() + 12.0, cy),
                            Align2::LEFT_CENTER,
                            name,
                            theme::semibold(13.0),
                            theme::text_emphasis(),
                        );
                        let dir = path
                            .parent()
                            .map(|d| match root.and_then(|r| d.strip_prefix(r).ok()) {
                                Some(rel) => rel.display().to_string(),
                                None => daedalus_core::project::tilde(d),
                            })
                            .unwrap_or_default();
                        p.text(
                            pos2(r.right() + 8.0, cy),
                            Align2::LEFT_CENTER,
                            format!("{dir}  ·  {n}"),
                            theme::ui_font(12.0),
                            theme::text_dim(),
                        );
                    }
                    Row::Item(i, item) => {
                        let selected = u.selected == Some(*i);
                        if selected {
                            p.rect_filled(rect, 0.0, theme::selection());
                        } else if resp.hovered() {
                            p.rect_filled(rect, 0.0, theme::hover());
                        }
                        let line_no = p.text(
                            pos2(rect.left() + 40.0, cy),
                            Align2::RIGHT_CENTER,
                            (item.line + 1).to_string(),
                            theme::mono(12.0),
                            theme::text_dim(),
                        );
                        let clip = Rect::from_min_max(
                            pos2(line_no.right() + 12.0, rect.top()),
                            pos2(rect.right() - 12.0, rect.bottom()),
                        );
                        let galley = ui.painter().layout_job(preview_job(item));
                        let at = pos2(clip.left(), cy - galley.size().y / 2.0);
                        ui.painter()
                            .with_clip_rect(clip.intersect(p.clip_rect()))
                            .galley(at, galley, theme::text());
                        if resp.clicked() {
                            bus.push(Command::Insight(InsightAction::OpenUsage(*i)));
                        }
                    }
                }
                ui.painter().hline(
                    rect.x_range(),
                    rect.bottom() - 0.5,
                    Stroke::new(1.0, theme::bg_card()),
                );
            }
        });
}

/// The line with leading indentation dropped and the use on a tinted
/// background.
fn preview_job(item: &UsageItem) -> LayoutJob {
    let chars: Vec<char> = item.preview.chars().collect();
    let lead = chars.iter().take_while(|c| c.is_whitespace()).count();
    let lead = lead.min(item.start);
    let part = |a: usize, b: usize| -> String {
        chars[a.min(chars.len())..b.min(chars.len())]
            .iter()
            .collect()
    };
    let font = theme::mono(12.5);
    let plain = TextFormat::simple(font.clone(), theme::text());
    let mut hit = TextFormat::simple(font, theme::text_emphasis());
    hit.background = theme::accent_tint(60);
    let mut job = LayoutJob::default();
    job.append(&part(lead, item.start), 0.0, plain.clone());
    job.append(&part(item.start, item.end), 0.0, hit);
    job.append(&part(item.end, chars.len()), 0.0, plain);
    job
}

fn empty(ui: &mut Ui, msg: &str) {
    let rect = ui.available_rect_before_wrap();
    ui.allocate_rect(rect, Sense::hover());
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        msg,
        theme::ui_font(13.0),
        theme::text_secondary(),
    );
}

/// The Rename Symbol dialog, while one is open.
pub fn rename_dialog(ctx: &egui::Context, state: &AppState, bus: &mut CommandBus) {
    let Some(r) = &state.rename else { return };
    let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
    let problem = r.problem();
    let can_ok = r.can_confirm();
    let cmds = std::cell::RefCell::new(Vec::new());
    let file = r.path.file_name().unwrap_or_default().to_string_lossy();
    let res = modal::show(
        ctx,
        "rename_symbol",
        "Rename Symbol",
        vec2(460.0, 224.0),
        |ui| {
            modal::padded(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                widgets::text(
                    ui,
                    format!(
                        "Every use of {} in the project, starting from {file}",
                        r.old
                    ),
                    theme::ui_font(12.0),
                    theme::text_dim(),
                );
                ui.add_space(4.0);
                widgets::field_label(ui, "New name");
                let w = ui.available_width();
                let (v, resp) = widgets::text_input_sized(
                    ui,
                    "rename_symbol_name",
                    &r.value,
                    vec2(w, 30.0),
                    "",
                    false,
                    problem.is_some() || r.error.is_some(),
                );
                // Focus the field with the whole name selected.
                if !resp.has_focus() && ui.memory(|m| m.focused().is_none()) {
                    resp.request_focus();
                    if let Some(mut ts) = egui::TextEdit::load_state(ui.ctx(), resp.id) {
                        ts.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(r.value.chars().count()),
                        )));
                        ts.store(ui.ctx(), resp.id);
                    }
                }
                if let Some(v) = v {
                    cmds.borrow_mut().push(Command::RenameSymbolInput(v));
                }
                let note = match (&r.error, problem) {
                    (Some(e), _) => Some((e.as_str(), theme::error())),
                    (None, Some(p)) => Some((p, theme::error())),
                    (None, None) if r.waiting.is_some() => {
                        Some(("Asking the language server…", theme::text_dim()))
                    }
                    _ => None,
                };
                if let Some((text, color)) = note {
                    widgets::text(ui, text, theme::ui_font(12.0), color);
                }
            });
        },
        |ui| {
            ui.add_enabled_ui(can_ok, |ui| {
                if widgets::button(ui, ButtonKind::Accent, "Rename").clicked() {
                    cmds.borrow_mut()
                        .push(Command::Insight(InsightAction::RenameConfirm));
                }
            });
            if widgets::button(ui, ButtonKind::Secondary, "Cancel").clicked() {
                cmds.borrow_mut()
                    .push(Command::Insight(InsightAction::RenameCancel));
            }
        },
    );
    let mut cmds = cmds.into_inner();
    if enter && can_ok {
        cmds.push(Command::Insight(InsightAction::RenameConfirm));
    }
    if res.dismissed {
        cmds.push(Command::Insight(InsightAction::RenameCancel));
    }
    for c in cmds {
        bus.push(c);
    }
}
