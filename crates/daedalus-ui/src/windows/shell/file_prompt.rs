//! New File / New Directory / Rename prompt and the Delete confirmation
//! for the Project tool window.

use daedalus_core::state::FilePromptKind;
use daedalus_core::{AppState, Command, CommandBus};
use egui::vec2;

use crate::theme;
use crate::widgets::{self, ButtonKind};
use crate::windows::modal;

pub fn show(ctx: &egui::Context, state: &AppState, bus: &mut CommandBus) {
    if let Some(i) = state.vcs.pending_stash_drop {
        let what = state
            .vcs
            .snapshot()
            .and_then(|s| s.stashes.iter().find(|e| e.index == i))
            .map(|e| e.message.clone())
            .unwrap_or_default();
        let text = format!("Delete stash@{{{i}}} ({what})?\nIts changes are lost.");
        let mut answer = None;
        let r = modal::show(
            ctx,
            "confirm_stash_drop",
            "Drop Stash",
            vec2(480.0, 190.0),
            |ui| {
                modal::padded(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&text)
                                .font(theme::ui_font(13.0))
                                .color(theme::text()),
                        )
                        .wrap(),
                    );
                });
            },
            |ui| {
                if widgets::button(ui, ButtonKind::Accent, "Drop").clicked() {
                    answer = Some(true);
                }
                if widgets::button(ui, ButtonKind::Secondary, "Cancel").clicked() {
                    answer = Some(false);
                }
            },
        );
        if r.dismissed {
            answer = Some(false);
        }
        if let Some(a) = answer {
            bus.push(Command::Vcs(daedalus_core::VcsAction::ConfirmStashDrop(a)));
        }
        return;
    }
    if let Some(rel) = &state.vcs.pending_rollback {
        let untracked = state.vcs.snapshot().is_some_and(|s| {
            s.changes
                .iter()
                .any(|c| c.path == *rel && c.kind == daedalus_core::vcs::ChangeKind::Untracked)
        });
        let text = if untracked {
            format!("'{rel}' is not in Git yet. Rolling back deletes it.\nThis cannot be undone.")
        } else {
            format!(
                "Discard all changes to '{rel}' and restore it from HEAD?\nThis cannot be undone."
            )
        };
        let mut answer = None;
        let r = modal::show(
            ctx,
            "confirm_rollback",
            "Rollback Changes",
            vec2(480.0, 190.0),
            |ui| {
                modal::padded(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&text)
                                .font(theme::ui_font(13.0))
                                .color(theme::text()),
                        )
                        .wrap(),
                    );
                });
            },
            |ui| {
                if widgets::button(ui, ButtonKind::Accent, "Rollback").clicked() {
                    answer = Some(true);
                }
                if widgets::button(ui, ButtonKind::Secondary, "Cancel").clicked() {
                    answer = Some(false);
                }
            },
        );
        if r.dismissed {
            answer = Some(false);
        }
        if let Some(a) = answer {
            bus.push(Command::Vcs(daedalus_core::VcsAction::ConfirmRollback(a)));
        }
        return;
    }
    if let Some(p) = &state.file_prompt {
        let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
        let problem = p.problem();
        let can_ok = problem.is_none() && !p.value.trim().is_empty();
        let cmds = std::cell::RefCell::new(Vec::new());
        let where_ = match p.kind {
            FilePromptKind::Rename => p.target.parent().unwrap_or(&p.target),
            _ => &p.target,
        };
        let where_ = daedalus_core::project::tilde(where_);
        let typed;
        let label = match p.kind {
            FilePromptKind::NewFile if p.new_kind.is_some() => {
                let ext = p.new_kind.map(|k| k.extension()).unwrap_or_default();
                typed = format!("Name (.{ext} is added; use / for sub-folders)");
                typed.as_str()
            }
            FilePromptKind::NewFile => "Name (use / for sub-folders, e.g. util/maze.rs)",
            FilePromptKind::NewDirectory => "Name (e.g. src/maze or dev/maze/solver)",
            FilePromptKind::Rename => "New name",
        };
        let r = modal::show(
            ctx,
            ("file_prompt", p.kind as u8),
            &p.title(),
            vec2(460.0, 214.0),
            |ui| {
                modal::padded(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    widgets::text(
                        ui,
                        format!("In {where_}"),
                        theme::ui_font(12.0),
                        theme::text_dim(),
                    );
                    ui.add_space(4.0);
                    widgets::field_label(ui, label);
                    let w = ui.available_width();
                    let (v, resp) = widgets::text_input_sized(
                        ui,
                        "file_prompt_name",
                        &p.value,
                        vec2(w, 30.0),
                        "",
                        false,
                        problem.is_some(),
                    );
                    // Focus the field when the prompt opens; for Rename select
                    // the stem so typing replaces it and keeps the extension.
                    if !resp.has_focus() && ui.memory(|m| m.focused().is_none()) {
                        resp.request_focus();
                        if p.kind == FilePromptKind::Rename
                            && let Some(mut ts) = egui::TextEdit::load_state(ui.ctx(), resp.id)
                        {
                            let stem = match p.value.rfind('.') {
                                Some(i) if i > 0 => p.value[..i].chars().count(),
                                _ => p.value.chars().count(),
                            };
                            ts.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                                egui::text::CCursor::new(0),
                                egui::text::CCursor::new(stem),
                            )));
                            ts.store(ui.ctx(), resp.id);
                        }
                    }
                    if let Some(v) = v {
                        cmds.borrow_mut().push(Command::FilePromptInput(v));
                    }
                    if let Some(e) = &problem {
                        widgets::text(ui, e, theme::ui_font(12.0), theme::error());
                    }
                });
            },
            |ui| {
                let ok_label = match p.kind {
                    FilePromptKind::Rename => "Rename",
                    _ => "Create",
                };
                ui.add_enabled_ui(can_ok, |ui| {
                    if widgets::button(ui, ButtonKind::Accent, ok_label).clicked() {
                        cmds.borrow_mut().push(Command::FilePromptConfirm);
                    }
                });
                if widgets::button(ui, ButtonKind::Secondary, "Cancel").clicked() {
                    cmds.borrow_mut().push(Command::FilePromptCancel);
                }
            },
        );
        let mut cmds = cmds.into_inner();
        if enter && can_ok {
            cmds.push(Command::FilePromptConfirm);
        }
        if r.dismissed {
            cmds.push(Command::FilePromptCancel);
        }
        for c in cmds {
            bus.push(c);
        }
    } else if let Some(path) = &state.pending_delete {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let mut text = if path.is_dir() {
            format!("Delete the folder '{name}' and everything in it?")
        } else {
            format!("Delete '{name}'?")
        };
        let dirty = state.dirty_tabs_under(path);
        if dirty > 0 {
            text.push_str(&format!(
                "\n{dirty} open file{} with unsaved changes will be closed.",
                if dirty == 1 { "" } else { "s" }
            ));
        }
        text.push_str("\nThis cannot be undone.");
        let mut answer = None;
        let r = modal::show(
            ctx,
            "confirm_delete",
            "Delete",
            vec2(460.0, 196.0),
            |ui| {
                modal::padded(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&text)
                                .font(theme::ui_font(13.0))
                                .color(theme::text()),
                        )
                        .wrap(),
                    );
                });
            },
            |ui| {
                if widgets::button(ui, ButtonKind::Accent, "Delete").clicked() {
                    answer = Some(true);
                }
                if widgets::button(ui, ButtonKind::Secondary, "Cancel").clicked() {
                    answer = Some(false);
                }
            },
        );
        if r.dismissed {
            answer = Some(false);
        }
        if let Some(a) = answer {
            bus.push(Command::ConfirmDelete(a));
        }
    }
}
