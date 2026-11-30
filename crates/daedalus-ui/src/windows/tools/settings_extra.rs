//! Settings pages with their own layout: Language Servers (the registry
//! from langserver.org) and Editor › File and Code Templates.

use std::sync::Arc;

use daedalus_core::config::Config;
use daedalus_core::file_templates::{self, FileTemplate, Origin, UserTemplate, Vars};
use daedalus_core::server_registry::{self, Row};
use daedalus_core::{Command, CommandBus};
use egui::{Id, RichText, ScrollArea, Ui, vec2};

use crate::theme;
use crate::widgets::{self, ButtonKind};

fn note(ui: &mut Ui, text: &str) {
    widgets::text(ui, text, theme::ui_font(12.0), theme::text_secondary());
}

// ---- Language Servers ---------------------------------------------------------

/// Probing PATH for every server takes a moment, so the rows are kept
/// until Rescan.
fn rows(ui: &Ui, rescan: bool) -> Arc<Vec<Row>> {
    let id = Id::unique("settings_lsp_rows");
    if !rescan && let Some(r) = ui.ctx().data(|d| d.get_temp::<Arc<Vec<Row>>>(id)) {
        return r;
    }
    let r = Arc::new(server_registry::rows());
    ui.ctx().data_mut(|d| d.insert_temp(id, r.clone()));
    r
}

pub fn language_servers_page(ui: &mut Ui, draft: &Config, bus: &mut CommandBus) {
    // Nothing on this page may run past the dialog's right edge.
    let width = ui.available_width();
    ui.set_max_width(width);
    ui.add(
        egui::Label::new(
            RichText::new(
                "Each language uses the best server it can start safely: a server you installed that only reads your files (marked automatic), else Daedalus Basic, built in. Servers that build or run your project, such as rust-analyzer or jdtls, start only when you pick them below.",
            )
            .font(theme::ui_font(13.0))
            .color(theme::text()),
        )
        .wrap(),
    );
    ui.horizontal_wrapped(|ui| {
        note(ui, "Servers and links from");
        ui.hyperlink_to(
            RichText::new("langserver.org").font(theme::ui_font(12.0)),
            "https://langserver.org",
        );
        note(ui, "· Daedalus never downloads servers.");
    });
    ui.add_space(8.0);
    let rescan = widgets::button(ui, ButtonKind::Secondary, "Rescan").clicked();
    ui.add_space(12.0);
    for row in rows(ui, rescan).iter() {
        language_card(ui, row, draft, bus);
        ui.add_space(10.0);
    }
}

fn language_card(ui: &mut Ui, row: &Row, draft: &Config, bus: &mut CommandBus) {
    let preferred = draft.lsp.preferred_for(row.language);
    // What would start now: the preferred one if installed, else the
    // first installed one.
    let in_use = preferred
        .and_then(|p| {
            row.servers
                .iter()
                .find(|s| s.exe == p && s.installed.is_some())
        })
        .or_else(|| row.servers.iter().find(|s| s.installed.is_some()))
        .map(|s| s.exe);
    egui::Frame::new()
        .fill(theme::bg_card())
        .stroke(egui::Stroke::new(1.0, theme::border()))
        .corner_radius(6)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                widgets::text(
                    ui,
                    row.language.display_name(),
                    theme::semibold(14.0),
                    theme::text_emphasis(),
                );
                if let Some(exe) = in_use {
                    let name = row
                        .servers
                        .iter()
                        .find(|s| s.exe == exe)
                        .map_or(exe, |s| s.name);
                    badge(ui, &format!("using {name}"), theme::success());
                }
            });
            ui.add_space(4.0);
            if ui
                .radio(preferred.is_none(), "Default (automatic)")
                .clicked()
            {
                bus.push(Command::SetPreferredServer {
                    language: row.language,
                    exe: None,
                });
            }
            for s in &row.servers {
                server_row(ui, row, s, preferred, in_use, bus);
            }
        });
}

/// Radio, status, where it lives (shortened; full path on hover), link.
fn server_row(
    ui: &mut Ui,
    row: &Row,
    s: &server_registry::ServerOption,
    preferred: Option<&str>,
    in_use: Option<&str>,
    bus: &mut CommandBus,
) {
    ui.horizontal(|ui| {
        if ui.radio(preferred == Some(s.exe), s.name).clicked() {
            bus.push(Command::SetPreferredServer {
                language: row.language,
                exe: Some(s.exe.to_owned()),
            });
        }
        let builtin = s.exe == server_registry::BUILTIN_EXE;
        match &s.installed {
            Some(_) if in_use == Some(s.exe) => badge(ui, "in use", theme::success()),
            Some(_) => badge(ui, "installed", theme::text_secondary()),
            None => badge(ui, "not installed", theme::text_dim()),
        };
        if s.automatic {
            badge(ui, "automatic", theme::accent())
                .on_hover_text("Only reads your files: used without being picked when installed");
        } else if !builtin {
            badge(ui, "when picked", theme::text_dim()).on_hover_text(
                "Builds or runs project code, or downloads schemas: starts only when you pick it",
            );
        }
        // Leave room for the homepage link.
        let link_w = if s.homepage.is_empty() { 0.0 } else { 70.0 };
        let room = (ui.available_width() - link_w - 8.0).max(40.0);
        if let Some(p) = &s.installed {
            let full = if builtin {
                "built in".to_owned()
            } else {
                daedalus_core::project::tilde(p)
            };
            let font = theme::ui_font(12.0);
            let shown = shorten_path(ui, &full, font.clone(), room);
            ui.label(RichText::new(shown).font(font).color(theme::text_dim()))
                .on_hover_text(p.display().to_string());
        }
        if !s.homepage.is_empty() {
            ui.hyperlink_to(
                RichText::new("homepage").font(theme::ui_font(12.0)),
                s.homepage,
            )
            .on_hover_text(if s.on_langserver_org {
                "Listed on langserver.org"
            } else {
                "Project homepage"
            });
        }
    });
}

fn badge(ui: &mut Ui, text: &str, color: egui::Color32) -> egui::Response {
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, color.gamma_multiply(0.6)))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(6, 1))
        .show(ui, |ui| {
            ui.label(RichText::new(text).font(theme::ui_font(11.0)).color(color));
        })
        .response
}

/// `path` cut in the middle ("~/…/bin/tsc") so the program name stays.
fn shorten_path(ui: &Ui, path: &str, font: egui::FontId, max: f32) -> String {
    let fits = |s: &str| {
        ui.painter()
            .layout_no_wrap(s.to_owned(), font.clone(), egui::Color32::WHITE)
            .size()
            .x
            <= max
    };
    if fits(path) {
        return path.to_owned();
    }
    let parts: Vec<&str> = path.split('/').collect();
    for keep in (1..parts.len()).rev() {
        let tail = parts[parts.len() - keep..].join("/");
        let s = format!("…/{tail}");
        if fits(&s) {
            return s;
        }
    }
    widgets::elide(ui, parts.last().copied().unwrap_or(path), font, max)
}

// ---- File and Code Templates --------------------------------------------------

fn selected_id() -> Id {
    Id::unique("settings_file_template")
}

/// Set when the selection changed outside the list (+ New): the list
/// scrolls to it once.
fn scroll_id() -> Id {
    Id::unique("settings_file_template_scroll")
}

pub fn file_templates_page(ui: &mut Ui, draft: &Config, bus: &mut CommandBus) {
    let cfg = &draft.file_templates;
    let list = file_templates::all(cfg);
    let mut selected: String = ui
        .ctx()
        .data(|d| d.get_temp(selected_id()))
        .filter(|n: &String| list.iter().any(|t| &t.name == n))
        .or_else(|| list.first().map(|t| t.name.clone()))
        .unwrap_or_default();

    note(
        ui,
        "Templates for File › New. Changed built-ins are bold; your own are italic.",
    );
    ui.add_space(10.0);
    let current = list.iter().find(|t| t.name == selected).cloned();
    ui.horizontal(|ui| {
        if widgets::button(ui, ButtonKind::Secondary, "+ New").clicked() {
            let name = file_templates::free_name(cfg);
            bus.push(Command::SaveFileTemplate {
                old_name: name.clone(),
                template: UserTemplate {
                    name: name.clone(),
                    extension: "txt".into(),
                    body: String::new(),
                },
            });
            selected = name;
            ui.ctx().data_mut(|d| d.insert_temp(scroll_id(), true));
        }
        if let Some(t) = &current {
            match t.origin {
                Origin::Custom => {
                    if widgets::button(ui, ButtonKind::Secondary, "Delete").clicked() {
                        bus.push(Command::RemoveFileTemplate(t.name.clone()));
                    }
                }
                Origin::Modified => {
                    if widgets::button(ui, ButtonKind::Secondary, "Reset to Default").clicked() {
                        bus.push(Command::RemoveFileTemplate(t.name.clone()));
                    }
                }
                Origin::BuiltIn => {}
            }
        }
    });
    ui.add_space(8.0);

    ui.horizontal_top(|ui| {
        // Template list.
        ui.vertical(|ui| {
            ui.set_width(220.0);
            let mut scroll = ui
                .ctx()
                .data(|d| d.get_temp::<bool>(scroll_id()))
                .unwrap_or(false);
            ScrollArea::vertical()
                .id_salt("file_template_list")
                .max_height(340.0)
                .show(ui, |ui| {
                    for t in &list {
                        let mut text = RichText::new(&t.name).font(theme::ui_font(13.0));
                        text = match t.origin {
                            Origin::BuiltIn => text,
                            Origin::Modified => text.strong(),
                            Origin::Custom => text.italics(),
                        };
                        let r = ui.selectable_label(t.name == selected, text);
                        if r.clicked() {
                            selected = t.name.clone();
                        }
                        if scroll && t.name == selected {
                            r.scroll_to_me(Some(egui::Align::Center));
                            scroll = false;
                        }
                    }
                });
            ui.ctx().data_mut(|d| d.insert_temp(scroll_id(), scroll));
        });
        ui.add_space(16.0);
        ui.vertical(|ui| match &current {
            Some(t) => editor(ui, t, bus, &mut selected),
            None => note(ui, "No templates for this edition."),
        });
    });
    ui.ctx()
        .data_mut(|d| d.insert_temp(selected_id(), selected));
}

fn editor(ui: &mut Ui, t: &FileTemplate, bus: &mut CommandBus, selected: &mut String) {
    let save = |bus: &mut CommandBus, template: UserTemplate| {
        bus.push(Command::SaveFileTemplate {
            old_name: t.name.clone(),
            template,
        });
    };
    let base = UserTemplate {
        name: t.name.clone(),
        extension: t.extension.clone(),
        body: t.body.clone(),
    };
    let built_in = t.origin != Origin::Custom;
    ui.horizontal(|ui| {
        widgets::text(ui, "Name", theme::ui_font(13.0), theme::text_emphasis());
        let mut name = t.name.clone();
        let r = ui.add_enabled(
            !built_in,
            egui::TextEdit::singleline(&mut name).desired_width(220.0),
        );
        if r.changed() && !name.trim().is_empty() {
            *selected = name.clone();
            save(
                bus,
                UserTemplate {
                    name,
                    ..base.clone()
                },
            );
        }
        ui.add_space(12.0);
        widgets::text(
            ui,
            "Extension",
            theme::ui_font(13.0),
            theme::text_emphasis(),
        );
        let mut ext = t.extension.clone();
        if ui
            .add(egui::TextEdit::singleline(&mut ext).desired_width(70.0))
            .changed()
        {
            let ext: String = ext
                .trim_start_matches('.')
                .chars()
                .filter(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
                .collect();
            save(
                bus,
                UserTemplate {
                    extension: ext,
                    ..base.clone()
                },
            );
        }
    });
    if t.origin == Origin::Custom && !daedalus_core::edition::allows(t.language()) {
        note(
            ui,
            "This extension is not part of this edition; the template is hidden.",
        );
    }
    ui.add_space(8.0);
    let mut body = t.body.clone();
    let r = ui.add(
        egui::TextEdit::multiline(&mut body)
            .font(theme::mono(12.0))
            .code_editor()
            .desired_rows(10)
            .desired_width(f32::INFINITY),
    );
    if r.changed() {
        save(
            bus,
            UserTemplate {
                body,
                ..base.clone()
            },
        );
    }
    ui.add_space(10.0);
    widgets::text(ui, "Preview", theme::semibold(13.0), theme::text_emphasis());
    let example =
        std::path::Path::new("/project/src/main/java/com/example").join(t.file_name("Example"));
    let mut vars = Vars::for_file(&example, Some(std::path::Path::new("/project")));
    vars.set("USER", "you");
    let preview = file_templates::render(&t.body, &vars);
    egui::Frame::new()
        .fill(theme::bg_editor())
        .inner_margin(8.0)
        .corner_radius(4.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let shown = if preview.trim().is_empty() {
                "(empty file)"
            } else {
                preview.as_str()
            };
            ui.label(
                RichText::new(shown)
                    .font(theme::mono(12.0))
                    .color(theme::text()),
            );
        });
    ui.add_space(10.0);
    widgets::text(
        ui,
        "Variables",
        theme::semibold(13.0),
        theme::text_emphasis(),
    );
    note(
        ui,
        "Use ${NAME}; \\$ for a literal $; #if (${VAR}) … #else … #end lines.",
    );
    ui.add_space(4.0);
    egui::Grid::new("template_vars")
        .spacing(vec2(16.0, 2.0))
        .show(ui, |ui| {
            for (k, v) in file_templates::VARIABLES {
                ui.label(
                    RichText::new(format!("${{{k}}}"))
                        .font(theme::mono(12.0))
                        .color(theme::text()),
                );
                note(ui, v);
                ui.end_row();
            }
        });
}
