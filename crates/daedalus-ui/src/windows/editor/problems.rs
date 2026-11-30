//! Problems tool window: language-server diagnostics with severity filters,
//! current-file / project scope, file grouping and jump-to-location.

use daedalus_core::lsp::{Diagnostic, Severity};
use daedalus_core::state::ProblemsScope;
use daedalus_core::{AppState, Command, CommandBus};
use egui::{Align2, Color32, Painter, Pos2, Rect, ScrollArea, Sense, Stroke, Ui, pos2, vec2};

use crate::theme;

const ROW_H: f32 = 30.0;

pub fn severity_color(s: Severity) -> Color32 {
    match s {
        Severity::Error => theme::error(),
        Severity::Warning => theme::warning(),
        Severity::Info => theme::info(),
    }
}

/// Severity glyph: filled dot (error), triangle (warning), ringed "i" (info).
pub fn paint_severity(p: &Painter, center: Pos2, s: Severity, size: f32) {
    let c = severity_color(s);
    let r = size / 2.0;
    match s {
        Severity::Error => {
            p.circle_filled(center, r * 0.8, c);
        }
        Severity::Warning => {
            let pts = vec![
                center + vec2(0.0, -r),
                center + vec2(r, r * 0.8),
                center + vec2(-r, r * 0.8),
            ];
            p.add(egui::Shape::convex_polygon(pts, c, Stroke::NONE));
        }
        Severity::Info => {
            p.circle_stroke(center, r * 0.85, Stroke::new(1.2, c));
            p.line_segment(
                [center + vec2(0.0, -r * 0.1), center + vec2(0.0, r * 0.45)],
                Stroke::new(1.3, c),
            );
            p.circle_filled(center + vec2(0.0, -r * 0.42), 0.9, c);
        }
    }
}

/// Counts and scope picker for the bottom panel header.
pub fn header(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    let current = state.active_tab().and_then(|t| t.path.as_deref());
    let (e, w, i) = state.problems.counts(current);
    let plural =
        |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    for (sev, label) in [
        (Severity::Error, plural(e, "error", "errors")),
        (Severity::Warning, plural(w, "warning", "warnings")),
        (Severity::Info, plural(i, "info", "info")),
    ] {
        let hidden = state.problems.hidden.contains(&sev);
        let color = if hidden {
            theme::text_dim()
        } else if sev == Severity::Info {
            theme::text_secondary()
        } else {
            severity_color(sev)
        };
        let galley = ui
            .painter()
            .layout_no_wrap(label, theme::ui_font(12.0), color);
        let (rect, resp) =
            ui.allocate_exact_size(vec2(galley.size().x + 18.0, 22.0), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(rect, 4.0, theme::hover());
        }
        paint_severity(
            ui.painter(),
            pos2(rect.left() + 6.0, rect.center().y),
            sev,
            if hidden { 8.0 } else { 10.0 },
        );
        ui.painter().galley(
            pos2(rect.left() + 16.0, rect.center().y - galley.size().y / 2.0),
            galley,
            color,
        );
        let tip = if hidden { "Show" } else { "Hide" };
        if resp.on_hover_text(format!("{tip} {sev:?} items")).clicked() {
            bus.push(Command::ToggleProblemsSeverity(sev));
        }
    }
}

/// Scope dropdown, drawn right-aligned in the header.
pub fn scope_picker(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    let label = match state.problems.scope {
        ProblemsScope::CurrentFile => "Current file",
        ProblemsScope::Project => "Project",
    };
    egui::ComboBox::from_id_salt("problems_scope")
        .selected_text(label)
        .width(120.0)
        .show_ui(ui, |ui| {
            for (scope, name) in [
                (ProblemsScope::CurrentFile, "Current file"),
                (ProblemsScope::Project, "Project"),
            ] {
                if ui
                    .selectable_label(state.problems.scope == scope, name)
                    .clicked()
                {
                    bus.push(Command::SetProblemsScope(scope));
                }
            }
        });
}

enum Row<'a> {
    File(&'a std::path::Path, usize),
    Item(&'a Diagnostic),
}

pub fn body(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    let current = state.active_tab().and_then(|t| t.path.as_deref());
    let groups = state.problems.visible(current);
    let grouped = state.problems.scope == ProblemsScope::Project;
    let mut rows: Vec<Row<'_>> = Vec::new();
    for (path, items) in &groups {
        if grouped {
            rows.push(Row::File(path, items.len()));
        }
        rows.extend(items.iter().map(|d| Row::Item(d)));
    }

    if rows.is_empty() {
        let rect = ui.available_rect_before_wrap();
        ui.allocate_rect(rect, Sense::hover());
        let msg = match (state.problems.scope, current) {
            (ProblemsScope::CurrentFile, None) => "Open a file to see its problems".to_owned(),
            (ProblemsScope::CurrentFile, Some(p)) => format!(
                "No problems in {}",
                p.file_name().unwrap_or_default().to_string_lossy()
            ),
            (ProblemsScope::Project, _) => "No problems in the project".to_owned(),
        };
        ui.painter().text(
            rect.center() - vec2(0.0, 8.0),
            Align2::CENTER_CENTER,
            msg,
            theme::ui_font(13.0),
            theme::text_secondary(),
        );
        if !state.lsp_status.is_empty() {
            ui.painter().text(
                rect.center() + vec2(0.0, 14.0),
                Align2::CENTER_CENTER,
                &state.lsp_status,
                theme::ui_font(12.0),
                theme::text_dim(),
            );
        }
        return;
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
                if resp.hovered() {
                    p.rect_filled(rect, 0.0, theme::hover());
                }
                p.hline(
                    rect.x_range(),
                    rect.bottom() - 0.5,
                    Stroke::new(1.0, theme::bg_card()),
                );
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
                    Row::Item(d) => {
                        let indent = if grouped { 28.0 } else { 12.0 };
                        paint_severity(p, pos2(rect.left() + indent + 5.0, cy), d.severity, 10.0);
                        let loc = format!(
                            "{}:{}",
                            d.path.file_name().unwrap_or_default().to_string_lossy(),
                            d.line + 1
                        );
                        let loc_rect = p.text(
                            pos2(rect.right() - 12.0, cy),
                            Align2::RIGHT_CENTER,
                            loc,
                            theme::ui_font(12.0),
                            theme::text_dim(),
                        );
                        let mut msg = d.message.clone();
                        if let Some(code) = &d.code {
                            msg.push_str(&format!("  [{code}]"));
                        }
                        let clip = Rect::from_min_max(
                            pos2(rect.left(), rect.top()),
                            pos2(loc_rect.left() - 12.0, rect.bottom()),
                        );
                        p.with_clip_rect(clip.intersect(p.clip_rect())).text(
                            pos2(rect.left() + indent + 18.0, cy),
                            Align2::LEFT_CENTER,
                            msg,
                            theme::ui_font(13.0),
                            theme::text(),
                        );
                        if resp.clicked() {
                            bus.push(Command::JumpToDiagnostic {
                                path: d.path.clone(),
                                line: d.line,
                                col: d.col,
                                unit: d.unit,
                            });
                        }
                        let tip = match &d.source {
                            Some(s) => format!("{s}: {}", d.message),
                            None => d.message.clone(),
                        };
                        resp.on_hover_text(tip);
                    }
                }
            }
        });
}
