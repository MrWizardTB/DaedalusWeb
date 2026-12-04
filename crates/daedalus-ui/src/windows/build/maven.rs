//! Maven tool window: the project from `pom.xml`, the lifecycle phases
//! (double-click or ▶ runs one), dependencies, plugins and modules; the
//! output of a phase run here shows below; the footer has the last run,
//! the Java release and whether the Maven wrapper is used.

use daedalus_core::maven::LIFECYCLE;
use daedalus_core::state::RunStatus;
use daedalus_core::{AppState, Command, CommandBus, MavenAction, WindowId};
use egui::{Align2, Rect, ScrollArea, Sense, Stroke, Ui, pos2, vec2};

use super::gradle::row;
use crate::theme;

const BAR_H: f32 = 34.0;
const FOOT_H: f32 = 28.0;

fn act(bus: &mut CommandBus, a: MavenAction) {
    bus.push(Command::Maven(a));
}

pub fn show(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    let full = ui.available_rect_before_wrap();
    let m = &state.maven;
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
        "Maven",
        theme::semibold(13.0),
        theme::accent(),
    );
    let button = |ui: &mut Ui, x: f32, glyph: &str, tip: &str| {
        let r = Rect::from_center_size(pos2(x, bar.center().y), vec2(22.0, 22.0));
        let resp = ui
            .interact(r, ui.scope_id().with(("maven_bar", glyph)), Sense::click())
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
        bus.push(Command::CloseWindow(WindowId::Maven));
    }
    let Some(info) = &m.info else {
        let msg = if state.project.root.is_none() {
            "Open a project to see its Maven lifecycle."
        } else {
            "This project has no pom.xml."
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
        crate::widgets::elide(ui, &info.name, theme::ui_font(12.0), bar.width() - 200.0),
        theme::ui_font(12.0),
        theme::text_secondary(),
    );
    if button(ui, bar.right() - 42.0, "✎", "Open pom.xml") {
        bus.push(Command::OpenFile(info.pom.clone()));
    }
    if button(ui, bar.right() - 68.0, "↻", "Reload pom.xml") {
        act(bus, MavenAction::Refresh);
    }
    let running = state.run.status == RunStatus::Running;
    if let Some(goal) = &m.selected
        && !running
        && button(ui, bar.right() - 94.0, "▶", &format!("Run mvn {goal}"))
    {
        act(bus, MavenAction::Run(goal.clone()));
    }

    // Footer.
    let foot = Rect::from_min_max(pos2(full.left(), full.bottom() - FOOT_H), full.max);
    p.hline(
        foot.x_range(),
        foot.top() + 0.5,
        Stroke::new(1.0, theme::border()),
    );
    let ours = state.run.config_name.starts_with("mvn ");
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
    let last = match m.last_run {
        Some(t) => format!(
            "Last run: {}",
            daedalus_core::welcome::relative_time(daedalus_core::config::unix_now(), t)
        ),
        None => "Not run yet".into(),
    };
    let l = p.text(
        pos2(d.right() + 6.0, foot.center().y),
        Align2::LEFT_CENTER,
        last,
        theme::ui_font(12.0),
        theme::text_dim(),
    );
    let right = format!(
        "{} · Java {}",
        if info.wrapper { "mvnw" } else { "mvn" },
        info.java.as_deref().unwrap_or("default"),
    );
    if l.right() + 140.0 < foot.right() {
        p.text(
            pos2(foot.right() - 12.0, foot.center().y),
            Align2::RIGHT_CENTER,
            right,
            theme::ui_font(12.0),
            theme::text_dim(),
        );
    }

    // Tree on top, console below (when a phase has run from here).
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
    phase_tree(&mut tui, state, bus);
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

fn phase_tree(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    let m = &state.maven;
    let Some(info) = &m.info else { return };
    ScrollArea::vertical()
        .id_salt("maven_tree")
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(4.0);
            row(ui, 0, Some(true), &info.name, &info.coordinates, false);
            if let Some(e) = &info.error {
                row(ui, 1, None, "⚠ pom.xml not read", e, false).on_hover_text(e);
            }
            let open = m.expanded.contains("Lifecycle");
            if row(ui, 1, Some(open), "Lifecycle", "", false).clicked() {
                act(bus, MavenAction::Toggle("Lifecycle".into()));
            }
            if open {
                for (phase, what) in LIFECYCLE {
                    let sel = m.selected.as_deref() == Some(phase);
                    let resp = row(ui, 2, None, phase, what, sel)
                        .on_hover_text(format!("{what}\nDouble-click to run mvn {phase}"));
                    if resp.double_clicked() {
                        act(bus, MavenAction::Run(phase.to_owned()));
                    } else if resp.clicked() {
                        act(bus, MavenAction::Select(phase.to_owned()));
                    }
                    resp.context_menu(|ui| {
                        if ui.button(format!("Run '{phase}'")).clicked() {
                            act(bus, MavenAction::Run(phase.to_owned()));
                            ui.close();
                        }
                        if phase != "clean" && ui.button(format!("Run 'clean {phase}'")).clicked() {
                            act(bus, MavenAction::Run(format!("clean {phase}")));
                            ui.close();
                        }
                    });
                }
            }
            for (name, items) in [
                ("Dependencies", &info.dependencies),
                ("Plugins", &info.plugins),
                ("Modules", &info.modules),
            ] {
                if name == "Modules" && items.is_empty() {
                    continue;
                }
                let open = m.expanded.contains(name);
                if row(ui, 1, Some(open), name, &items.len().to_string(), false).clicked() {
                    act(bus, MavenAction::Toggle(name.to_owned()));
                }
                if open {
                    for it in items {
                        row(ui, 2, None, it, "", false);
                    }
                }
            }
        });
}
