//! File › Open: pick a project directory (also the wizard's Browse…).
//!
//! A small in-app directory browser (no native file dialog dependency). The
//! typed path and the cached listing are transient widget state, kept in
//! egui memory; opening goes through [`Command::OpenProject`].

use std::path::{Path, PathBuf};

use daedalus_core::{AppState, BrowsePurpose, Command, CommandBus, WizardAction};
use egui::{Align2, Id, ScrollArea, Sense, Ui, pos2, vec2};

use crate::windows::modal;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, ButtonKind};

#[derive(Clone, Default)]
struct DialogState {
    path: String,
    listed: String,
    dirs: Vec<String>,
    error: Option<String>,
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn expand(path: &str) -> PathBuf {
    daedalus_core::project::expand_tilde(path)
}

fn list(dir: &Path) -> Result<Vec<String>, String> {
    let mut dirs: Vec<String> = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    dirs.sort_by_key(|n| n.to_lowercase());
    Ok(dirs)
}

pub fn show(ctx: &egui::Context, state: &AppState, purpose: BrowsePurpose, bus: &mut CommandBus) {
    let id = Id::unique(("open_project_dialog", purpose == BrowsePurpose::OpenProject));
    let mut st: DialogState = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    if st.path.is_empty() {
        let wizard_parent = state
            .wizard
            .as_ref()
            .filter(|_| purpose == BrowsePurpose::ProjectLocation)
            .map(|w| w.parent.clone())
            .or_else(|| {
                state
                    .clone_dialog
                    .as_ref()
                    .filter(|_| purpose == BrowsePurpose::CloneParent)
                    .map(|c| daedalus_core::project::expand_tilde(&c.parent))
            });
        let start = wizard_parent
            .or_else(|| {
                state
                    .project
                    .root
                    .as_deref()
                    .and_then(Path::parent)
                    .map(Path::to_path_buf)
            })
            .or_else(|| {
                state
                    .config
                    .recent_projects
                    .first()
                    .and_then(|r| r.path.parent())
                    .filter(|p| p.is_dir())
                    .map(Path::to_path_buf)
            })
            .unwrap_or_else(home);
        st.path = daedalus_core::project::tilde(&start);
    }
    if st.listed != st.path {
        match list(&expand(&st.path)) {
            Ok(d) => {
                st.dirs = d;
                st.error = None;
            }
            Err(e) => {
                st.dirs.clear();
                st.error = Some(e);
            }
        }
        st.listed = st.path.clone();
    }

    let mut open_from_body = false;
    let mut open = false;
    let mut cancel = false;
    let (title, verb) = match purpose {
        BrowsePurpose::OpenProject => ("Open Project", "Open"),
        BrowsePurpose::ProjectLocation | BrowsePurpose::CloneParent => {
            ("Choose Parent Folder", "Select")
        }
    };
    let r = modal::show(
        ctx,
        ("open_project", title),
        title,
        vec2(640.0, 480.0),
        |ui| {
            modal::padded(ui, |ui| body(ui, &mut st, &mut open_from_body));
        },
        |ui| {
            if widgets::button(ui, ButtonKind::Accent, verb).clicked() {
                open = true;
            }
            if widgets::button(ui, ButtonKind::Secondary, "Cancel").clicked() {
                cancel = true;
            }
        },
    );
    open |= open_from_body;
    if open {
        let path = expand(&st.path);
        bus.push(match purpose {
            BrowsePurpose::OpenProject => Command::OpenProject(path),
            BrowsePurpose::ProjectLocation => Command::Wizard(WizardAction::SetParent(path)),
            BrowsePurpose::CloneParent => Command::Vcs(daedalus_core::VcsAction::CloneParent(
                daedalus_core::project::tilde(&path),
            )),
        });
    }
    if open || cancel || r.dismissed {
        bus.push(Command::CloseOpenDialog);
        ctx.data_mut(|d| d.remove::<DialogState>(id));
    } else {
        ctx.data_mut(|d| d.insert_temp(id, st));
    }
}

fn body(ui: &mut Ui, st: &mut DialogState, open: &mut bool) {
    widgets::text(
        ui,
        "Project directory",
        theme::ui_font(12.0),
        theme::TEXT_SECONDARY,
    );
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let w = ui.available_width() - 60.0;
        let edit = ui.add_sized(
            vec2(w, 30.0),
            egui::TextEdit::singleline(&mut st.path).font(theme::mono(12.0)),
        );
        if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            *open = true;
        }
        if widgets::button_sized(ui, ButtonKind::Secondary, "Up", Some(52.0), 30.0).clicked()
            && let Some(parent) = expand(&st.path).parent()
        {
            st.path = daedalus_core::project::tilde(parent);
        }
    });
    ui.add_space(10.0);
    if let Some(e) = &st.error {
        widgets::text(ui, e.as_str(), theme::ui_font(12.0), theme::ERROR);
        return;
    }
    let row_h = 26.0;
    let dirs = st.dirs.clone();
    let frame = egui::Frame::new()
        .fill(theme::BG_EDITOR)
        .stroke(egui::Stroke::new(1.0, theme::BORDER_INPUT))
        .corner_radius(5);
    frame.show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical()
            .auto_shrink(false)
            .show_rows(ui, row_h, dirs.len(), |ui, range| {
                for name in &dirs[range] {
                    let (rect, resp) =
                        ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(rect, 0.0, theme::HOVER);
                    }
                    icons::paint(
                        ui.painter(),
                        icons::icon_rect(pos2(rect.left() + 18.0, rect.center().y), 16.0),
                        Icon::Folder,
                        theme::ICON,
                    );
                    ui.painter().text(
                        pos2(rect.left() + 36.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        name,
                        theme::ui_font(13.0),
                        theme::TEXT,
                    );
                    // Clicking enters the folder; Open opens the current path.
                    if resp.clicked() {
                        st.path = daedalus_core::project::tilde(&expand(&st.path).join(name));
                    }
                }
            });
    });
}
