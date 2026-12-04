//! Gradle tool window (Gradle artboard): project, task groups from
//! `gradle tasks` (defaults until it answers), dependencies and plugins
//! from the build file; double-click or ▶ runs a task, its output shows
//! below; the footer has last run, daemon state, Gradle and JDK versions.

use daedalus_core::state::RunStatus;
use daedalus_core::{AppState, Command, CommandBus, GradleAction, WindowId};
use egui::{Align2, Rect, ScrollArea, Sense, Stroke, Ui, pos2, vec2};

use crate::theme;

const BAR_H: f32 = 34.0;
const ROW_H: f32 = 24.0;
const FOOT_H: f32 = 28.0;

fn act(bus: &mut CommandBus, a: GradleAction) {
    bus.push(Command::Gradle(a));
}

pub fn show(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    let full = ui.available_rect_before_wrap();
    let g = &state.gradle;
    let p = ui.painter().clone();
    let bar = Rect::from_min_size(full.min, vec2(full.width(), BAR_H));
    p.rect_filled(bar, 0.0, theme::bg_bar());
    p.hline(
        bar.x_range(),
        bar.bottom() - 0.5,
        Stroke::new(1.0, theme::border()),
    );
    let t = p.text(
        pos2(bar.left() + 12.0, bar.center().y),
        Align2::LEFT_CENTER,
        "Gradle",
        theme::semibold(13.0),
        theme::accent(),
    );
    let Some(info) = &g.info else {
        let msg = if state.project.root.is_none() {
            "Open a project to see its Gradle tasks."
        } else {
            "This project has no Gradle build.\n(settings.gradle(.kts) or build.gradle(.kts))"
        };
        p.text(
            full.center(),
            Align2::CENTER_CENTER,
            msg,
            theme::ui_font(13.0),
            theme::text_secondary(),
        );
        ui.allocate_rect(full, Sense::hover());
        return;
    };
    p.text(
        pos2(t.right() + 10.0, bar.center().y),
        Align2::LEFT_CENTER,
        &info.name,
        theme::ui_font(12.0),
        theme::text_secondary(),
    );
    let button = |ui: &mut Ui, x: f32, glyph: &str, tip: &str| {
        let r = Rect::from_center_size(pos2(x, bar.center().y), vec2(22.0, 22.0));
        let resp = ui
            .interact(r, ui.scope_id().with(("gradle_bar", glyph)), Sense::click())
            .on_hover_text(tip);
        if resp.hovered() {
            ui.painter().rect_filled(r, 3.0, theme::hover());
        }
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            glyph,
            theme::ui_font(13.0),
            theme::text_secondary(),
        );
        resp.clicked()
    };
    if button(ui, bar.right() - 16.0, "–", "Hide") {
        bus.push(Command::CloseWindow(WindowId::Gradle));
    }
    if let Some(f) = &info.build_file
        && button(ui, bar.right() - 42.0, "✎", "Open the build script")
    {
        bus.push(Command::OpenFile(f.clone()));
    }
    if button(
        ui,
        bar.right() - 68.0,
        "↻",
        "Reload the Gradle project (gradle tasks)",
    ) {
        act(bus, GradleAction::Refresh);
    }
    let selected = g.selected.clone();
    if let Some(task) = &selected {
        let running = state.run.status == RunStatus::Running;
        if !running && button(ui, bar.right() - 94.0, "▶", &format!("Run {task}")) {
            act(bus, GradleAction::Run(task.clone()));
        }
    }

    // Footer.
    let foot = Rect::from_min_max(pos2(full.left(), full.bottom() - FOOT_H), full.max);
    p.hline(
        foot.x_range(),
        foot.top() + 0.5,
        Stroke::new(1.0, theme::border()),
    );
    let ours = state.run.config_name.starts_with("gradle ");
    let busy = ours && state.run.status == RunStatus::Running;
    let last = match g.last_run {
        Some(t) => format!(
            "Last run: {}",
            daedalus_core::welcome::relative_time(daedalus_core::config::unix_now(), t)
        ),
        None => "Not run yet".into(),
    };
    let dot = match (&state.run.status, ours) {
        (RunStatus::Running, true) => theme::accent(),
        (RunStatus::Finished { success: false, .. }, true) => theme::error(),
        (_, true) => theme::success(),
        _ => theme::text_dim(),
    };
    let d = p.text(
        pos2(foot.left() + 12.0, foot.center().y),
        Align2::LEFT_CENTER,
        "●",
        theme::ui_font(11.0),
        dot,
    );
    let l = p.text(
        pos2(d.right() + 6.0, foot.center().y),
        Align2::LEFT_CENTER,
        last,
        theme::ui_font(12.0),
        theme::text_dim(),
    );
    let daemon = if busy { "Daemon: busy" } else { "Daemon: idle" };
    let dm = p.text(
        pos2(l.right() + 16.0, foot.center().y),
        Align2::LEFT_CENTER,
        daemon,
        theme::ui_font(12.0),
        theme::text_dim(),
    );
    let versions = format!(
        "Gradle {} · JDK {}",
        info.gradle_version
            .as_deref()
            .unwrap_or(if info.wrapper { "?" } else { "(no wrapper)" }),
        info.jdk.as_deref().unwrap_or("default"),
    );
    if dm.right() + 140.0 < foot.right() {
        p.text(
            pos2(foot.right() - 12.0, foot.center().y),
            Align2::RIGHT_CENTER,
            versions,
            theme::ui_font(12.0),
            theme::text_dim(),
        );
    }

    // Tree on top, console below (when a Gradle task has run).
    let body = Rect::from_min_max(
        pos2(full.left(), bar.bottom()),
        pos2(full.right(), foot.top()),
    );
    let console_h = if ours {
        (body.height() * 0.45).max(120.0).min(body.height() - 120.0)
    } else {
        0.0
    };
    let tree = Rect::from_min_max(body.min, pos2(body.right(), body.bottom() - console_h));
    let mut tui = ui.new_child(egui::UiBuilder::new().max_rect(tree));
    tui.set_clip_rect(tree);
    task_tree(&mut tui, state, bus);
    if ours {
        let c = Rect::from_min_max(pos2(body.left(), tree.bottom()), body.max);
        p.hline(
            c.x_range(),
            c.top() + 0.5,
            Stroke::new(1.0, theme::border()),
        );
        let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(c.shrink2(vec2(0.0, 1.0))));
        cui.set_clip_rect(c);
        crate::windows::main_window::run_console(&mut cui, state, bus);
    }
    ui.allocate_rect(full, Sense::hover());
}

pub(crate) fn row(
    ui: &mut Ui,
    depth: usize,
    chevron: Option<bool>,
    label: &str,
    detail: &str,
    selected: bool,
) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
    let p = ui.painter();
    if selected {
        p.rect_filled(r.shrink2(vec2(6.0, 0.0)), 3.0, theme::selection());
    } else if resp.hovered() {
        p.rect_filled(r.shrink2(vec2(6.0, 0.0)), 3.0, theme::hover());
    }
    let x = r.left() + 14.0 + depth as f32 * 16.0;
    if let Some(open) = chevron {
        p.text(
            pos2(x, r.center().y),
            Align2::CENTER_CENTER,
            if open { "▾" } else { "▸" },
            theme::ui_font(11.0),
            theme::text_secondary(),
        );
    }
    let n = p.text(
        pos2(x + 12.0, r.center().y),
        Align2::LEFT_CENTER,
        label,
        theme::ui_font(13.0),
        if selected {
            theme::text_emphasis()
        } else {
            theme::text()
        },
    );
    if !detail.is_empty() && n.right() + 60.0 < r.right() {
        let room = r.right() - n.right() - 22.0;
        let d = crate::widgets::elide(ui, detail, theme::ui_font(11.5), room);
        ui.painter().text(
            pos2(n.right() + 10.0, r.center().y),
            Align2::LEFT_CENTER,
            d,
            theme::ui_font(11.5),
            theme::text_dim(),
        );
    }
    resp
}

fn task_tree(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    let g = &state.gradle;
    let Some(info) = &g.info else { return };
    ScrollArea::vertical()
        .id_salt("gradle_tree")
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(4.0);
            row(
                ui,
                0,
                Some(true),
                &info.name,
                if g.loading { "loading tasks…" } else { "" },
                false,
            );
            if let Some(Err(e)) = &g.groups {
                let msg = format!("gradle tasks failed: {e}");
                row(ui, 1, None, "⚠ Tasks not loaded", &msg, false).on_hover_text(msg);
            }
            for group in g.shown_groups() {
                let open = g.expanded.contains(&group.name);
                if row(ui, 1, Some(open), &group.name, "", false).clicked() {
                    act(bus, GradleAction::Toggle(group.name.clone()));
                }
                if !open {
                    continue;
                }
                for t in &group.tasks {
                    let sel = g.selected.as_deref() == Some(t.name.as_str());
                    let resp = row(ui, 2, None, &t.name, &t.description, sel);
                    let resp = resp.on_hover_text(if t.description.is_empty() {
                        "Double-click to run".to_owned()
                    } else {
                        format!("{}\nDouble-click to run", t.description)
                    });
                    if resp.double_clicked() {
                        act(bus, GradleAction::Run(t.name.clone()));
                    } else if resp.clicked() {
                        act(bus, GradleAction::Select(t.name.clone()));
                    }
                    resp.context_menu(|ui| {
                        if ui.button(format!("Run '{}'", t.name)).clicked() {
                            act(bus, GradleAction::Run(t.name.clone()));
                            ui.close();
                        }
                    });
                }
            }
            for (name, items) in [
                ("Dependencies", &info.dependencies),
                ("Plugins", &info.plugins),
            ] {
                let open = g.expanded.contains(name);
                if row(ui, 1, Some(open), name, &items.len().to_string(), false).clicked() {
                    act(bus, GradleAction::Toggle(name.to_owned()));
                }
                if open {
                    for it in items {
                        row(ui, 2, None, it, "", false);
                    }
                }
            }
        });
}
