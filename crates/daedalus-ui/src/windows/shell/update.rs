//! "Update available": what is new since the running version, with Update
//! (download, verify, install), Skip this version and Later; then Restart.

use daedalus_core::update_state::{UpdateAction, UpdatePhase};
use daedalus_core::{AppState, Command, CommandBus};
use egui::{RichText, ScrollArea, vec2};

use crate::theme;
use crate::widgets::{self, ButtonKind};
use crate::windows::modal;

fn kind_label(kind: &str) -> (&'static str, egui::Color32) {
    match kind {
        "new" => ("New", theme::accent()),
        "fixed" => ("Fixed", theme::success()),
        "security" => ("Security", theme::error()),
        _ => ("Better", theme::info()),
    }
}

pub fn show(ctx: &egui::Context, state: &AppState, bus: &mut CommandBus) {
    let u = &state.update;
    let (true, Some(info)) = (u.open, &u.info) else {
        return;
    };
    for a in dialog(ctx, info, &u.phase) {
        bus.push(Command::Update(a));
    }
}

/// The update window for any product (IDEs and Daedalus HUB): returns what
/// was clicked; closing it while idle is [`UpdateAction::Later`].
pub fn dialog(
    ctx: &egui::Context,
    info: &daedalus_core::updates::UpdateInfo,
    phase: &UpdatePhase,
) -> Vec<UpdateAction> {
    let installing = matches!(phase, UpdatePhase::Installing(_));
    let cmds = std::cell::RefCell::new(Vec::new());
    let push = |a: UpdateAction| cmds.borrow_mut().push(a);
    let title = format!("{} {} is available", info.name, info.version);
    let r = modal::show(
        ctx,
        "update_dialog",
        &title,
        vec2(600.0, 460.0),
        |ui| {
            modal::padded(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                widgets::text(
                    ui,
                    format!("You have {}. Here is what changed:", info.current),
                    theme::ui_font(13.0),
                    theme::text_secondary(),
                );
                ui.add_space(4.0);
                let notes_h = (ui.available_height() - 64.0).max(80.0);
                ScrollArea::vertical()
                    .id_salt("update_notes")
                    .max_height(notes_h)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for rel in &info.releases {
                            ui.add_space(6.0);
                            widgets::text(
                                ui,
                                format!("{}  ·  {}", rel.version, rel.title),
                                theme::semibold(14.0),
                                theme::text_emphasis(),
                            );
                            if !rel.summary.is_empty() {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&rel.summary)
                                            .font(theme::ui_font(12.5))
                                            .color(theme::text_secondary()),
                                    )
                                    .wrap(),
                                );
                            }
                            for n in &rel.notes {
                                ui.horizontal_top(|ui| {
                                    let (label, color) = kind_label(&n.kind);
                                    let (rect, _) = ui.allocate_exact_size(
                                        vec2(64.0, 18.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().text(
                                        rect.left_center(),
                                        egui::Align2::LEFT_CENTER,
                                        label,
                                        theme::semibold(11.5),
                                        color,
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&n.text)
                                                .font(theme::ui_font(13.0))
                                                .color(theme::text()),
                                        )
                                        .wrap(),
                                    );
                                });
                            }
                        }
                        if info.releases.is_empty() {
                            widgets::text(
                                ui,
                                "No release notes were published for this version.",
                                theme::ui_font(13.0),
                                theme::text_dim(),
                            );
                        }
                    });
                ui.add_space(8.0);
                match phase {
                    UpdatePhase::Idle => {
                        let how = if info.asset.is_some() {
                            "Update downloads the release, checks its SHA-256 and installs it."
                        } else {
                            "There is no installer for this system yet: Update opens the download page."
                        };
                        widgets::text(ui, how, theme::ui_font(12.0), theme::text_dim());
                    }
                    UpdatePhase::Installing(line) => {
                        ui.horizontal(|ui| {
                            ui.add(egui::Spinner::new().size(14.0).color(theme::accent()));
                            widgets::text(ui, line, theme::ui_font(12.5), theme::text_secondary());
                        });
                    }
                    UpdatePhase::Installed(msg) => {
                        widgets::text(ui, msg, theme::semibold(13.0), theme::success());
                    }
                    UpdatePhase::Failed(e) => {
                        ui.add(
                            egui::Label::new(
                                RichText::new(e)
                                    .font(theme::ui_font(12.5))
                                    .color(theme::error()),
                            )
                            .wrap(),
                        );
                    }
                }
            });
        },
        |ui| match phase {
            UpdatePhase::Installed(_) => {
                if widgets::button(ui, ButtonKind::Accent, "Restart now").clicked() {
                    push(UpdateAction::Restart);
                }
                if widgets::button(ui, ButtonKind::Secondary, "Later").clicked() {
                    push(UpdateAction::Later);
                }
            }
            UpdatePhase::Failed(_) => {
                if widgets::button(ui, ButtonKind::Accent, "Open download page").clicked() {
                    push(UpdateAction::OpenPage);
                }
                if widgets::button(ui, ButtonKind::Secondary, "Try again").clicked() {
                    push(UpdateAction::Install);
                }
                if widgets::button(ui, ButtonKind::Secondary, "Close").clicked() {
                    push(UpdateAction::Later);
                }
            }
            _ => {
                ui.add_enabled_ui(!installing, |ui| {
                    let update = widgets::button(ui, ButtonKind::Accent, "Update").clicked();
                    if update && info.asset.is_some() {
                        push(UpdateAction::Install);
                    } else if update {
                        push(UpdateAction::OpenPage);
                    }
                    if widgets::button(ui, ButtonKind::Secondary, "Later").clicked() {
                        push(UpdateAction::Later);
                    }
                    if widgets::button(ui, ButtonKind::Secondary, "Skip this version").clicked() {
                        push(UpdateAction::Skip);
                    }
                });
            }
        },
    );
    let mut cmds = cmds.into_inner();
    if r.dismissed && !installing {
        cmds.push(UpdateAction::Later);
    }
    cmds
}
