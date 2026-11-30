//! Clone from VCS: repository URL and parent folder; `git clone` runs in
//! the background and the clone opens as the project when it finishes.

use daedalus_core::{AppState, BrowsePurpose, Command, CommandBus, VcsAction};
use egui::vec2;

use crate::theme;
use crate::widgets::{self, ButtonKind};
use crate::windows::modal;

pub fn show(ctx: &egui::Context, state: &AppState, bus: &mut CommandBus) {
    let Some(c) = &state.clone_dialog else {
        return;
    };
    // The folder browser sits on top while it chooses the parent.
    if state.open_dialog.is_some() {
        return;
    }
    let running = c.running.is_some();
    let problem = c.problem();
    let ready = problem.is_none() && !running;
    let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
    let cmds = std::cell::RefCell::new(Vec::new());
    let push = |c: VcsAction| cmds.borrow_mut().push(Command::Vcs(c));
    let r = modal::show(
        ctx,
        "clone_dialog",
        "Clone Repository",
        vec2(560.0, 300.0),
        |ui| {
            modal::padded(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                let w = ui.available_width();
                widgets::field_label(ui, "URL");
                let (v, resp) = widgets::text_input_sized(
                    ui,
                    "clone_url",
                    &c.url,
                    vec2(w, 30.0),
                    "https://github.com/owner/repo.git or git@host:owner/repo.git",
                    true,
                    false,
                );
                if !resp.has_focus() && ui.memory(|m| m.focused().is_none()) && c.url.is_empty() {
                    resp.request_focus();
                }
                if let Some(v) = v {
                    push(VcsAction::CloneUrl(v));
                }
                ui.add_space(6.0);
                widgets::field_label(ui, "Directory");
                ui.horizontal(|ui| {
                    let (v, _) = widgets::text_input_sized(
                        ui,
                        "clone_parent",
                        &c.parent,
                        vec2(w - 96.0, 30.0),
                        "~/dev",
                        true,
                        false,
                    );
                    if let Some(v) = v {
                        push(VcsAction::CloneParent(v));
                    }
                    if widgets::button(ui, ButtonKind::Secondary, "Browse…").clicked() {
                        cmds.borrow_mut()
                            .push(Command::BrowseFolder(BrowsePurpose::CloneParent));
                    }
                });
                if let Some(dest) = c.dest() {
                    widgets::text(
                        ui,
                        format!("Clones into {}", daedalus_core::project::tilde(&dest)),
                        theme::ui_font(12.0),
                        theme::text_dim(),
                    );
                }
                ui.add_space(4.0);
                if running {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(14.0).color(theme::accent()));
                        widgets::text(
                            ui,
                            "Cloning…",
                            theme::ui_font(13.0),
                            theme::text_secondary(),
                        );
                    });
                } else if let Some(e) = c
                    .error
                    .as_ref()
                    .or(problem.as_ref().filter(|_| !c.url.is_empty()))
                {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(e)
                                .font(theme::ui_font(12.0))
                                .color(theme::error()),
                        )
                        .wrap(),
                    );
                }
            });
        },
        |ui| {
            ui.add_enabled_ui(ready, |ui| {
                if widgets::button(ui, ButtonKind::Accent, "Clone").clicked() {
                    push(VcsAction::CloneStart);
                }
            });
            ui.add_enabled_ui(!running, |ui| {
                if widgets::button(ui, ButtonKind::Secondary, "Cancel").clicked() {
                    push(VcsAction::CloneCancel);
                }
            });
        },
    );
    let mut cmds = cmds.into_inner();
    if enter && ready {
        cmds.push(Command::Vcs(VcsAction::CloneStart));
    }
    if r.dismissed && !running {
        cmds.push(Command::Vcs(VcsAction::CloneCancel));
    }
    for c in cmds {
        bus.push(c);
    }
}
