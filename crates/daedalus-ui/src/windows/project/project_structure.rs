//! Project Structure: what the build files say about the project — name,
//! language level, modules, libraries, artifacts — plus the toolchains on
//! PATH (ProjectStructure artboard). Name and language level are editable
//! for Cargo and Gradle projects; Apply rewrites just those lines.

use daedalus_core::{AppState, Command, CommandBus, StructureAction, StructurePage, WindowId};
use egui::{Align, Align2, Layout, Rect, ScrollArea, Sense, Stroke, Ui, pos2, vec2};

use crate::theme;
use crate::widgets::{self, ButtonKind};
use crate::windows::modal;

const NAV_W: f32 = 220.0;

pub fn show(ctx: &egui::Context, state: &AppState, bus: &mut CommandBus) {
    let mut cmds = Vec::new();
    let st = &state.structure;
    let r = modal::show_bare(
        ctx,
        "project_structure",
        "Project Structure",
        vec2(1000.0, 640.0),
        42.0,
        |ui| {
            let full = ui.max_rect();
            let nav = Rect::from_min_size(full.min, vec2(NAV_W, full.height()));
            ui.painter().vline(
                nav.right() + 0.5,
                nav.y_range(),
                Stroke::new(1.0, theme::border()),
            );
            let mut nui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(nav.shrink(10.0))
                    .layout(Layout::top_down(Align::Min)),
            );
            nui.spacing_mut().item_spacing.y = 2.0;
            for p in StructurePage::ALL {
                if widgets::nav_item(&mut nui, p.title(), p == st.page, false).clicked() {
                    cmds.push(Command::Structure(StructureAction::Page(p)));
                }
            }

            let content = Rect::from_min_max(pos2(nav.right() + 1.0, full.top()), full.max)
                .shrink2(vec2(22.0, 18.0));
            let footer =
                Rect::from_min_max(pos2(content.left(), content.bottom() - 30.0), content.max);
            let body = Rect::from_min_max(content.min, pos2(content.right(), footer.top() - 10.0));
            let mut bui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(body)
                    .layout(Layout::top_down(Align::Min)),
            );
            bui.set_clip_rect(body);
            widgets::text(
                &mut bui,
                st.page.title(),
                theme::semibold(15.0),
                theme::text_emphasis(),
            );
            bui.add_space(6.0);
            match (st.page, &st.model) {
                (StructurePage::Sdks, _) => sdks(&mut bui, state, &mut cmds),
                (_, None) => {
                    widgets::text(
                        &mut bui,
                        "Open a project to see its structure.",
                        theme::ui_font(13.0),
                        theme::text_secondary(),
                    );
                }
                (StructurePage::Project, Some(_)) => project(&mut bui, state, &mut cmds),
                (StructurePage::Modules, Some(m)) => table(
                    &mut bui,
                    &["Module", "Directory"],
                    &[0.4, 0.6],
                    m.modules
                        .iter()
                        .map(|x| {
                            vec![
                                x.name.clone(),
                                if x.dir.is_empty() {
                                    ".".into()
                                } else {
                                    x.dir.clone()
                                },
                            ]
                        })
                        .collect(),
                    "No modules",
                ),
                (StructurePage::Libraries, Some(m)) => table(
                    &mut bui,
                    &["Library", "Version", "Scope", "Module"],
                    &[0.42, 0.2, 0.16, 0.22],
                    m.libraries
                        .iter()
                        .map(|l| {
                            vec![
                                l.name.clone(),
                                l.version.clone(),
                                l.scope.clone(),
                                l.module.clone(),
                            ]
                        })
                        .collect(),
                    "No dependencies declared",
                ),
                (StructurePage::Artifacts, Some(m)) => table(
                    &mut bui,
                    &["Artifact", "Kind", "Output"],
                    &[0.34, 0.22, 0.44],
                    m.artifacts
                        .iter()
                        .map(|a| vec![a.name.clone(), a.kind.clone(), a.output.clone()])
                        .collect(),
                    "No build artifacts found",
                ),
            }

            let mut fui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(footer)
                    .layout(Layout::right_to_left(Align::Center)),
            );
            fui.spacing_mut().item_spacing.x = 8.0;
            fui.add_enabled_ui(st.dirty(), |ui| {
                if widgets::button(ui, ButtonKind::Accent, "Apply").clicked() {
                    cmds.push(Command::Structure(StructureAction::Apply));
                }
            });
            let close = if st.dirty() { "Cancel" } else { "Close" };
            if widgets::button(&mut fui, ButtonKind::Secondary, close).clicked() {
                cmds.push(Command::CloseWindow(WindowId::ProjectStructure));
            }
            if let Some((msg, err)) = &st.message {
                fui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(msg)
                                .font(theme::ui_font(12.0))
                                .color(if *err {
                                    theme::error()
                                } else {
                                    theme::success()
                                }),
                        )
                        .truncate(),
                    );
                });
            }
        },
    );
    if r.dismissed {
        cmds.push(Command::CloseWindow(WindowId::ProjectStructure));
    }
    for c in cmds {
        bus.push(c);
    }
}

/// Key on the left, an editor on the right, hairline below.
fn edit_row(ui: &mut Ui, key: &str, add: impl FnOnce(&mut Ui)) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::hover());
    ui.painter().text(
        pos2(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        key,
        theme::ui_font(13.0),
        theme::text_secondary(),
    );
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, theme::bg_button()),
    );
    let mut c = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(vec2(0.0, 5.0)))
            .layout(Layout::right_to_left(Align::Center)),
    );
    add(&mut c);
}

fn project(ui: &mut Ui, state: &AppState, cmds: &mut Vec<Command>) {
    let st = &state.structure;
    let Some(m) = &st.model else { return };
    ui.spacing_mut().item_spacing.y = 0.0;
    let editable = m.editable();
    if editable {
        edit_row(ui, "Name", |ui| {
            if let Some(v) = widgets::text_input(ui, "ps_name", &st.name, 280.0, "", false) {
                cmds.push(Command::Structure(StructureAction::SetName(v)));
            }
        });
    } else {
        widgets::kv_row(ui, "Name", &m.name, false, false, theme::bg_button());
    }
    widgets::kv_row(
        ui,
        "Build system",
        m.build.title(),
        false,
        false,
        theme::bg_button(),
    );
    if !m.language.is_empty() {
        widgets::kv_row(ui, "Language", m.language, false, false, theme::bg_button());
    }
    let choices = m.build.level_choices();
    if editable && !choices.is_empty() {
        edit_row(ui, m.build.level_label(), |ui| {
            let mut opts: Vec<(&str, bool)> =
                choices.iter().map(|c| (*c, *c == st.level)).collect();
            if !choices.contains(&st.level.as_str()) && !st.level.is_empty() {
                opts.push((st.level.as_str(), true));
            }
            if let Some(i) = widgets::dropdown(ui, "ps_level", &st.level, 120.0, &opts) {
                cmds.push(Command::Structure(StructureAction::SetLevel(
                    opts[i].0.to_owned(),
                )));
            }
        });
    } else {
        let level = if m.language_level.is_empty() {
            "—"
        } else {
            &m.language_level
        };
        widgets::kv_row(
            ui,
            m.build.level_label(),
            level,
            false,
            false,
            theme::bg_button(),
        );
    }
    if let Some(out) = &m.output_dir {
        widgets::kv_row(
            ui,
            "Compiler output",
            &daedalus_core::project::tilde(out),
            true,
            false,
            theme::bg_button(),
        );
    }
    let names: Vec<&str> = m.modules.iter().map(|x| x.name.as_str()).take(4).collect();
    let more = if m.modules.len() > 4 { ", …" } else { "" };
    widgets::kv_row(
        ui,
        "Module count",
        &format!("{} ({}{more})", m.modules.len(), names.join(", ")),
        false,
        false,
        theme::bg_button(),
    );
    match &m.build_file {
        Some(f) => edit_row(ui, "Build file", |ui| {
            if widgets::link(ui, "Open in editor").clicked() {
                cmds.push(Command::Structure(StructureAction::OpenBuildFile));
            }
            ui.add_space(12.0);
            widgets::text(
                ui,
                f.file_name().unwrap_or_default().to_string_lossy(),
                theme::mono(12.0),
                theme::text_emphasis(),
            );
        }),
        None => widgets::kv_row(ui, "Build file", "none", false, true, theme::bg_button()),
    }
    ui.spacing_mut().item_spacing.y = 6.0;
    ui.add_space(12.0);
    for w in &m.warnings {
        widgets::text(ui, w, theme::ui_font(12.0), theme::warning());
    }
    if !editable && m.build_file.is_some() {
        widgets::text(
            ui,
            "Edit the build file to change these settings.",
            theme::ui_font(12.0),
            theme::text_dim(),
        );
    }
}

fn table(ui: &mut Ui, headers: &[&str], widths: &[f32], rows: Vec<Vec<String>>, empty: &str) {
    if rows.is_empty() {
        widgets::text(ui, empty, theme::ui_font(13.0), theme::text_secondary());
        return;
    }
    let w = ui.available_width();
    let cols: Vec<f32> = widths
        .iter()
        .scan(0.0, |x, f| {
            let start = *x;
            *x += f * w;
            Some(start)
        })
        .collect();
    let draw = |ui: &mut Ui, cells: &[String], header: bool| {
        let (rect, _) = ui.allocate_exact_size(vec2(w, 30.0), Sense::hover());
        let p = ui.painter();
        for (i, cell) in cells.iter().enumerate() {
            let x0 = rect.left() + cols[i];
            let x1 = rect.left() + cols.get(i + 1).copied().unwrap_or(w) - 8.0;
            let clip = Rect::from_min_max(pos2(x0, rect.top()), pos2(x1, rect.bottom()));
            let (font, color) = if header {
                (theme::ui_font(12.0), theme::text_secondary())
            } else if i == 0 {
                (theme::ui_font(13.0), theme::text_emphasis())
            } else {
                (theme::ui_font(13.0), theme::text())
            };
            p.with_clip_rect(clip.intersect(p.clip_rect())).text(
                pos2(x0, rect.center().y),
                Align2::LEFT_CENTER,
                cell,
                font,
                color,
            );
        }
        p.hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            Stroke::new(1.0, theme::bg_button()),
        );
    };
    ui.spacing_mut().item_spacing.y = 0.0;
    let header: Vec<String> = headers
        .iter()
        .enumerate()
        .map(|(i, h)| {
            if i == 0 {
                format!("{h} ({})", rows.len())
            } else {
                (*h).to_owned()
            }
        })
        .collect();
    draw(ui, &header, true);
    ScrollArea::vertical()
        .auto_shrink(false)
        .show_rows(ui, 30.0, rows.len(), |ui, range| {
            for r in &rows[range] {
                draw(ui, r, false);
            }
        });
}

fn sdks(ui: &mut Ui, state: &AppState, cmds: &mut Vec<Command>) {
    let st = &state.structure;
    ui.horizontal(|ui| {
        widgets::text(
            ui,
            "Toolchains found on PATH",
            theme::ui_font(13.0),
            theme::text_secondary(),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_enabled_ui(!st.probing, |ui| {
                if widgets::button(ui, ButtonKind::Secondary, "Refresh").clicked() {
                    cmds.push(Command::Structure(StructureAction::Refresh));
                }
            });
        });
    });
    ui.add_space(8.0);
    install_section(ui, state, &mut |c| cmds.push(c));
    match &st.sdks {
        None => {
            widgets::text(
                ui,
                "Looking for toolchains…",
                theme::ui_font(13.0),
                theme::text_dim(),
            );
        }
        Some(list) => table(
            ui,
            &["SDK", "Version", "Path"],
            &[0.24, 0.36, 0.40],
            list.iter()
                .map(|s| match &s.path {
                    Some(p) => vec![
                        s.name.to_owned(),
                        s.version.clone(),
                        daedalus_core::project::tilde(std::path::Path::new(p)),
                    ],
                    None => vec![s.name.to_owned(), "not found".into(), String::new()],
                })
                .collect(),
            "No toolchains",
        ),
    }
}

/// SDKs › Install: the toolchains this edition can download into its own
/// folder, with progress and the last result.
pub(crate) fn install_section(ui: &mut Ui, state: &AppState, push: &mut dyn FnMut(Command)) {
    use daedalus_core::toolchains;
    let st = &state.structure;
    let tools = toolchains::available();
    if tools.is_empty() {
        return;
    }
    let found = |name: &str| {
        st.sdks
            .as_ref()
            .and_then(|l| l.iter().find(|s| s.name == name))
            .is_some_and(|s| s.path.is_some())
    };
    widgets::text(
        ui,
        "Install into this edition (official downloads, SHA-256 checked)",
        theme::ui_font(13.0),
        theme::text_secondary(),
    );
    ui.add_space(4.0);
    let busy = st.installing.is_some();
    for &tool in tools {
        ui.horizontal(|ui| {
            let have = tool.provides().iter().all(|n| found(n));
            let status = if st.installing == Some(tool) {
                ("installing…", theme::warning())
            } else if have {
                ("found", theme::success())
            } else {
                ("missing", theme::text_dim())
            };
            widgets::text(
                ui,
                tool.label(),
                theme::ui_font(13.0),
                theme::text_emphasis(),
            );
            widgets::text(ui, status.0, theme::ui_font(12.0), status.1);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_enabled_ui(!busy && st.sdks.is_some(), |ui| {
                    let label = if have { "Reinstall" } else { "Install" };
                    let kind = if have {
                        ButtonKind::Secondary
                    } else {
                        ButtonKind::Accent
                    };
                    if widgets::button(ui, kind, label).clicked() {
                        push(Command::Structure(StructureAction::Install(tool)));
                    }
                });
            });
        });
    }
    ui.add_space(4.0);
    if widgets::checkbox(
        ui,
        st.shell_path,
        "Also add to my shell PATH (~/.profile) so my own terminals find it",
    )
    .clicked()
    {
        push(Command::Structure(StructureAction::SetShellPath(
            !st.shell_path,
        )));
    }
    for line in st.install_log.iter().rev().take(3).rev() {
        widgets::text(ui, line, theme::mono(12.0), theme::text_dim());
    }
    if let Some((msg, ok)) = &st.install_result {
        let color = if *ok {
            theme::success()
        } else {
            theme::error()
        };
        widgets::text(ui, msg, theme::ui_font(12.0), color);
    }
    ui.add_space(10.0);
}
