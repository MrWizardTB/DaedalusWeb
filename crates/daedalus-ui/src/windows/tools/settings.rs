//! Settings dialog: navigation tree, generic setting editors (plus the
//! pages with their own layout in `settings_extra`), Cancel / Apply / OK.
//!
//! Edits go to `AppState::settings.draft` via `SetSetting`; Apply / OK commit
//! the draft and persist it, Cancel discards it.

use daedalus_core::settings::{self, SettingDef, SettingKind, SettingValue, SettingsPage};
use daedalus_core::{AppState, Command, CommandBus, StructureAction, WindowId, config::Config};
use egui::{Align, Align2, Id, Layout, Rect, ScrollArea, Sense, Stroke, Ui, pos2, vec2};

use crate::actions;
use crate::theme;
use crate::widgets::{self, ButtonKind};
use crate::windows::modal;

const NAV_W: f32 = 230.0;

pub fn show(ctx: &egui::Context, state: &AppState, bus: &mut CommandBus) {
    let Some(draft) = &state.settings.draft else {
        actions::set_recording(false);
        return;
    };
    let page = state.settings.page;
    if page != SettingsPage::Keymap {
        actions::set_recording(false);
    }
    let filter_id = Id::unique("settings_filter");
    let mut filter: String = ctx.data(|d| d.get_temp(filter_id)).unwrap_or_default();
    let mut close = false;
    let mut footer_cmds = Vec::new();

    let r = modal::show(
        ctx,
        "settings",
        "Settings",
        vec2(960.0, 640.0),
        |ui| {
            let full = ui.max_rect();
            let nav = Rect::from_min_size(full.min, vec2(NAV_W, full.height()));
            let content = Rect::from_min_max(pos2(nav.right() + 1.0, full.top()), full.max);
            ui.painter().vline(
                nav.right() + 0.5,
                nav.y_range(),
                Stroke::new(1.0, theme::border()),
            );
            let mut nav_ui =
                ui.new_child(egui::UiBuilder::new().max_rect(nav.shrink2(vec2(10.0, 12.0))));
            nav_tree(&mut nav_ui, page, &mut filter, bus);
            let mut content_ui =
                ui.new_child(egui::UiBuilder::new().max_rect(content.shrink2(vec2(26.0, 20.0))));
            ScrollArea::vertical()
                .auto_shrink(false)
                .show(&mut content_ui, |ui| {
                    page_content(ui, page, draft, &filter, state, bus)
                });
        },
        |ui| {
            if widgets::button(ui, ButtonKind::Primary, "OK").clicked() {
                footer_cmds.push(Command::SettingsOk);
            }
            let changed = *draft != state.config;
            ui.add_enabled_ui(changed, |ui| {
                if widgets::button(ui, ButtonKind::Accent, "Apply").clicked() {
                    footer_cmds.push(Command::ApplySettings);
                }
            });
            if widgets::button(ui, ButtonKind::Secondary, "Cancel").clicked() {
                close = true;
            }
        },
    );
    for c in footer_cmds {
        bus.push(c);
    }
    if close || r.dismissed {
        bus.push(Command::CloseWindow(WindowId::Settings));
        actions::set_recording(false);
        ctx.data_mut(|d| d.remove::<String>(filter_id));
    } else {
        ctx.data_mut(|d| d.insert_temp(filter_id, filter));
    }
}

/// A page matches the filter if its title or one of its settings does.
fn page_matches(page: SettingsPage, filter: &str) -> bool {
    let f = filter.trim().to_lowercase();
    f.is_empty()
        || page.title().to_lowercase().contains(&f)
        || settings::page_defs(page).any(|d| d.label.to_lowercase().contains(&f))
        || (page == SettingsPage::Keymap
            && actions::all_actions()
                .iter()
                .any(|a| a.label.to_lowercase().contains(&f)))
}

fn nav_tree(ui: &mut Ui, page: SettingsPage, filter: &mut String, bus: &mut CommandBus) {
    ui.add_sized(
        vec2(ui.available_width(), 28.0),
        egui::TextEdit::singleline(filter).hint_text("Search settings"),
    );
    ui.add_space(10.0);
    ui.spacing_mut().item_spacing.y = 2.0;
    for p in SettingsPage::ALL {
        // A parent stays visible while any of its children match.
        let visible = page_matches(p, filter)
            || SettingsPage::ALL
                .iter()
                .any(|c| c.parent() == Some(p) && page_matches(*c, filter));
        if !visible {
            continue;
        }
        let indent = if p.parent().is_some() { 24.0 } else { 10.0 };
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
        let selected = p == page;
        if selected {
            ui.painter().rect_filled(rect, 4.0, theme::selection());
        } else if resp.hovered() {
            ui.painter().rect_filled(rect, 4.0, theme::hover());
        }
        let color = if selected {
            theme::text_emphasis()
        } else {
            theme::text()
        };
        ui.painter().text(
            pos2(rect.left() + indent, rect.center().y),
            Align2::LEFT_CENTER,
            p.title(),
            theme::ui_font(13.0),
            color,
        );
        if resp.clicked() {
            bus.push(Command::SelectSettingsPage(p));
        }
    }
}

fn label(ui: &mut Ui, text: &str) {
    widgets::text(ui, text, theme::ui_font(12.0), theme::text_secondary());
    ui.add_space(6.0);
}

fn page_content(
    ui: &mut Ui,
    page: SettingsPage,
    draft: &Config,
    filter: &str,
    state: &AppState,
    bus: &mut CommandBus,
) {
    let crumb = page.breadcrumb();
    if !crumb.is_empty() {
        widgets::text(ui, crumb, theme::ui_font(12.0), theme::text_secondary());
        ui.add_space(4.0);
    }
    widgets::text(
        ui,
        page.title(),
        theme::semibold(18.0),
        theme::text_emphasis(),
    );
    ui.add_space(18.0);
    match page {
        SettingsPage::LanguageServers => {
            super::settings_extra::language_servers_page(ui, draft, bus)
        }
        SettingsPage::FileTemplates => super::settings_extra::file_templates_page(ui, draft, bus),
        SettingsPage::Keymap => keymap_page(ui, filter, draft, bus),
        SettingsPage::Appearance => {
            generic_page(ui, page, draft, state, bus);
            ui.add_space(18.0);
            appearance_extra(ui, draft, state, bus);
        }
        SettingsPage::Plugins => {
            widgets::text(
                ui,
                "Browse, install and update plugins in the Plugin Marketplace.",
                theme::ui_font(13.0),
                theme::text(),
            );
            ui.add_space(12.0);
            if widgets::button(ui, ButtonKind::Secondary, "Open Plugin Marketplace…").clicked() {
                bus.push(Command::ShowWindow(WindowId::Plugins));
            }
        }
        SettingsPage::Build => {
            widgets::text(
                ui,
                "Choose a sub-page: Compiler or Gradle.",
                theme::ui_font(13.0),
                theme::text(),
            );
        }
        SettingsPage::Toolchains => {
            if state.structure.sdks.is_none() && !state.structure.probing {
                bus.push(Command::Structure(StructureAction::EnsureSdks));
            }
            if daedalus_core::toolchains::available().is_empty() {
                widgets::text(
                    ui,
                    "This edition has no one-click toolchain installs yet; it uses the compilers already on PATH.",
                    theme::ui_font(13.0),
                    theme::text(),
                );
            }
            crate::windows::project::project_structure::install_section(ui, state, &mut |c| {
                bus.push(c)
            });
            if widgets::button(ui, ButtonKind::Secondary, "Refresh").clicked() {
                bus.push(Command::Structure(StructureAction::Refresh));
            }
        }
        _ => generic_page(ui, page, draft, state, bus),
    }
}

fn generic_page(
    ui: &mut Ui,
    page: SettingsPage,
    draft: &Config,
    state: &AppState,
    bus: &mut CommandBus,
) {
    let changed: Vec<&'static SettingDef> = settings::page_defs(page)
        .filter(|d| !draft.is_default(d.id))
        .collect();
    if !changed.is_empty() {
        ui.horizontal(|ui| {
            widgets::text(
                ui,
                format!("{} changed from default (●)", changed.len()),
                theme::ui_font(12.0),
                theme::text_secondary(),
            );
            if widgets::button(ui, ButtonKind::Secondary, "Reset page to defaults").clicked() {
                let defaults = Config::default();
                for d in &changed {
                    if let Some(value) = defaults.get(d.id) {
                        bus.push(Command::SetSetting { id: d.id, value });
                    }
                }
            }
        });
        ui.add_space(12.0);
    }
    let mut group = "";
    for d in settings::page_defs(page) {
        if d.group != group {
            if !group.is_empty() {
                ui.add_space(16.0);
            }
            group = d.group;
            label(ui, group);
        }
        ui.horizontal(|ui| {
            // ● marks a setting that differs from its default.
            let dot = if draft.is_default(d.id) { " " } else { "●" };
            widgets::text(ui, dot, theme::ui_font(10.0), theme::accent());
            ui.vertical(|ui| setting_row(ui, d, draft, state, bus));
        });
        ui.add_space(10.0);
    }
}

fn setting_row(
    ui: &mut Ui,
    d: &'static SettingDef,
    draft: &Config,
    state: &AppState,
    bus: &mut CommandBus,
) {
    let Some(value) = draft.get(d.id) else {
        return;
    };
    let set = |bus: &mut CommandBus, value| bus.push(Command::SetSetting { id: d.id, value });
    match (d.kind, value) {
        (SettingKind::Bool, SettingValue::Bool(on)) => {
            if widgets::checkbox(ui, on, d.label).clicked() {
                set(bus, SettingValue::Bool(!on));
            }
        }
        (SettingKind::Int { min, max }, SettingValue::Int(mut n)) => {
            ui.horizontal(|ui| {
                widgets::text(ui, d.label, theme::ui_font(13.0), theme::text_emphasis());
                ui.add_space(8.0);
                if ui
                    .add_sized(
                        vec2(90.0, 28.0),
                        egui::DragValue::new(&mut n).range(min..=max),
                    )
                    .changed()
                {
                    set(bus, SettingValue::Int(n));
                }
            });
        }
        (SettingKind::Choice(options), SettingValue::Choice(i)) => {
            ui.horizontal(|ui| {
                widgets::text(ui, d.label, theme::ui_font(13.0), theme::text_emphasis());
                egui::ComboBox::from_id_salt(d.id)
                    .selected_text(options[i])
                    .width(220.0)
                    .show_ui(ui, |ui| {
                        for (j, o) in options.iter().enumerate() {
                            if ui.selectable_label(i == j, *o).clicked() {
                                set(bus, SettingValue::Choice(j));
                            }
                        }
                    });
            });
        }
        (SettingKind::Text, SettingValue::Text(mut t)) => {
            widgets::text(ui, d.label, theme::ui_font(13.0), theme::text_emphasis());
            ui.add_space(4.0);
            if ui
                .add_sized(
                    vec2(ui.available_width().min(420.0), 28.0),
                    egui::TextEdit::singleline(&mut t).font(theme::mono(12.0)),
                )
                .changed()
            {
                set(bus, SettingValue::Text(t));
            }
        }
        (SettingKind::Picker, SettingValue::Text(current)) => {
            let options = picker_options(d.id, state);
            let shown = options
                .iter()
                .find(|(_, v)| *v == current)
                .map(|(l, _)| l.clone())
                .unwrap_or_else(|| {
                    if current.is_empty() {
                        "Bundled".into()
                    } else {
                        current.clone()
                    }
                });
            ui.horizontal(|ui| {
                widgets::text(ui, d.label, theme::ui_font(13.0), theme::text_emphasis());
                egui::ComboBox::from_id_salt(d.id)
                    .selected_text(shown)
                    .width(300.0)
                    .height(360.0)
                    .show_ui(ui, |ui| {
                        for (label, value) in &options {
                            if ui.selectable_label(*value == current, label).clicked() {
                                set(bus, SettingValue::Text(value.clone()));
                            }
                        }
                    });
            });
        }
        _ => {}
    }
}

/// `(label, value)` choices for a picker setting.
fn picker_options(id: &str, state: &AppState) -> Vec<(String, String)> {
    let scan = state.settings.appearance.as_ref();
    match id {
        "appearance.theme" => {
            let mut out: Vec<(String, String)> = theme::BUILT_IN
                .iter()
                .map(|(n, _)| ((*n).to_owned(), (*n).to_owned()))
                .collect();
            for t in scan.map(|s| s.themes.as_slice()).unwrap_or_default() {
                if !out.iter().any(|(_, v)| *v == t.name) {
                    out.push((format!("{} (file)", t.name), t.name.clone()));
                }
            }
            out
        }
        "appearance.ui_font" | "appearance.editor_font" => {
            let bundled = if id == "appearance.ui_font" {
                "Bundled: Inter"
            } else {
                "Bundled: JetBrains Mono"
            };
            let mut out = vec![(bundled.to_owned(), String::new())];
            for f in scan.map(|s| s.fonts.as_slice()).unwrap_or_default() {
                out.push((f.name.clone(), f.path.to_string_lossy().into_owned()));
            }
            out
        }
        _ => Vec::new(),
    }
}

/// Appearance: theme preview, theme files and font folders.
fn appearance_extra(ui: &mut Ui, draft: &Config, state: &AppState, bus: &mut CommandBus) {
    if state.settings.appearance.is_none() && !state.settings.scanning_appearance {
        bus.push(Command::ScanAppearance);
    }
    label(ui, "Preview");
    let p = theme::current();
    let (rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width().min(520.0), 92.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, p.bg_editor);
    painter.rect_stroke(
        rect,
        6.0,
        Stroke::new(1.0, p.border_input),
        egui::StrokeKind::Inside,
    );
    let lines: [&[(&str, egui::Color32)]; 4] = [
        &[
            ("// ", p.syntax_comment),
            ("A small example", p.syntax_comment),
        ],
        &[
            ("@inline ", p.syntax_annotation),
            ("fn ", p.syntax_keyword),
            ("greet", p.syntax_function),
            ("(name: ", p.text),
            ("&str", p.syntax_type),
            (") {", p.text),
        ],
        &[
            ("    let ", p.syntax_keyword),
            ("n = ", p.text),
            ("42", p.syntax_number),
            ("; println!(", p.text),
            ("\"hi {name}\"", p.syntax_string),
            (");", p.text),
        ],
        &[("}", p.text)],
    ];
    for (i, parts) in lines.iter().enumerate() {
        let mut x = rect.left() + 14.0;
        let y = rect.top() + 12.0 + i as f32 * 18.0;
        for (t, c) in parts.iter() {
            let r = painter.text(pos2(x, y), Align2::LEFT_TOP, *t, theme::mono(12.5), *c);
            x = r.right();
        }
    }
    ui.add_space(16.0);

    label(ui, "Theme files");
    let dir = daedalus_core::themes::themes_dir()
        .map(|d| d.display().to_string())
        .unwrap_or_else(|| "(no settings folder)".into());
    widgets::text(
        ui,
        format!(
            "Put .toml themes in {dir}; .ttf/.otf fonts in its sibling fonts folder or your system font folders."
        ),
        theme::ui_font(12.0),
        theme::text_secondary(),
    );
    ui.add_space(6.0);
    let name_id = Id::unique("settings_theme_export_name");
    let mut name: String = ui
        .ctx()
        .data(|d| d.get_temp(name_id))
        .unwrap_or_else(|| "My Theme".to_owned());
    ui.horizontal(|ui| {
        ui.add_sized(
            vec2(200.0, 28.0),
            egui::TextEdit::singleline(&mut name).hint_text("Theme name"),
        );
        let can = !name.trim().is_empty();
        ui.add_enabled_ui(can, |ui| {
            if widgets::button(
                ui,
                ButtonKind::Secondary,
                "Save current colours as theme file",
            )
            .on_hover_text("Writes every colour of the theme shown now, ready to edit")
            .clicked()
            {
                let base = theme::BUILT_IN
                    .iter()
                    .find(|(_, b)| b.dark == p.dark)
                    .map(|(n, _)| (*n).to_owned())
                    .unwrap_or_default();
                let colors = p
                    .entries()
                    .into_iter()
                    .map(|(k, c)| (k, theme::to_hex(c)))
                    .collect();
                bus.push(Command::SaveThemeFile(daedalus_core::themes::ThemeFile {
                    name: name.trim().to_owned(),
                    base,
                    colors,
                    path: Default::default(),
                }));
            }
        });
        let busy = state.settings.scanning_appearance;
        ui.add_enabled_ui(!busy, |ui| {
            if widgets::button(
                ui,
                ButtonKind::Secondary,
                if busy { "Scanning…" } else { "Rescan" },
            )
            .clicked()
            {
                bus.push(Command::ScanAppearance);
            }
        });
    });
    ui.ctx().data_mut(|d| d.insert_temp(name_id, name));
    if let Some((msg, ok)) = &state.settings.theme_note {
        let c = if *ok {
            theme::success()
        } else {
            theme::error()
        };
        widgets::text(ui, msg, theme::ui_font(12.0), c);
    }
    if let Some(scan) = &state.settings.appearance {
        widgets::text(
            ui,
            format!(
                "{} theme file(s), {} font(s) found.",
                scan.themes.len(),
                scan.fonts.len()
            ),
            theme::ui_font(12.0),
            theme::text_dim(),
        );
        for p in scan.problems.iter().take(5) {
            widgets::text(ui, p, theme::ui_font(12.0), theme::warning());
        }
    }
    let _ = draft;
}

fn keymap_page(ui: &mut Ui, filter: &str, draft: &Config, bus: &mut CommandBus) {
    let f = filter.trim().to_lowercase();
    let overrides = &draft.keymap.overrides;
    let all = actions::all_actions();
    let ctx = ui.ctx().clone();
    let rec_id = Id::unique("settings_keymap_recording");
    let mut recording: Option<String> = ctx.data(|d| d.get_temp(rec_id)).flatten();

    // Waiting for a chord: the next key with its modifiers becomes the
    // shortcut; Escape cancels.
    if let Some(action) = recording.clone() {
        let pressed = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => Some((*key, *modifiers)),
                _ => None,
            })
        });
        if let Some((key, m)) = pressed {
            if key != egui::Key::Escape {
                let chord = actions::format_chord(&egui::KeyboardShortcut::new(m, key));
                bus.push(Command::SetKeybinding {
                    action,
                    chord: Some(chord),
                });
            }
            recording = None;
        }
    }
    actions::set_recording(recording.is_some());

    ui.horizontal(|ui| {
        widgets::text(
            ui,
            format!("{} shortcut(s) changed", overrides.len()),
            theme::ui_font(12.0),
            theme::text_secondary(),
        );
        ui.add_enabled_ui(!overrides.is_empty(), |ui| {
            if widgets::button(ui, ButtonKind::Secondary, "Reset all to defaults").clicked() {
                bus.push(Command::ResetKeymap);
            }
        });
    });
    ui.add_space(8.0);

    let effective: Vec<(String, Option<egui::KeyboardShortcut>)> = all
        .iter()
        .map(|a| {
            (
                actions::action_id(&a.command),
                actions::effective_shortcut(a, overrides),
            )
        })
        .collect();
    for (i, a) in all.iter().enumerate() {
        if !(f.is_empty() || a.label.to_lowercase().contains(&f)) {
            continue;
        }
        let (id, shortcut) = &effective[i];
        let changed = overrides.contains_key(id);
        let keys = shortcut
            .map(|s| ctx.format_shortcut(&s))
            .or(if changed {
                None
            } else {
                a.shortcut_hint.map(str::to_owned)
            })
            .unwrap_or_default();
        let clash = shortcut.and_then(|s| {
            effective
                .iter()
                .enumerate()
                .find(|(j, (_, o))| *j != i && *o == Some(s))
                .map(|(j, _)| all[j].label.trim_end_matches('…'))
        });
        let is_rec = recording.as_deref() == Some(id.as_str());
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), 28.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                let dot = if changed { "●" } else { " " };
                widgets::text(ui, dot, theme::ui_font(10.0), theme::accent());
                widgets::text(
                    ui,
                    a.label.trim_end_matches('…'),
                    theme::ui_font(13.0),
                    theme::text(),
                );
                if let Some(other) = clash {
                    widgets::text(
                        ui,
                        format!("  also: {other}"),
                        theme::ui_font(11.5),
                        theme::warning(),
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if changed
                        && widgets::button(ui, ButtonKind::Secondary, "Reset")
                            .on_hover_text("Back to the default shortcut")
                            .clicked()
                    {
                        bus.push(Command::SetKeybinding {
                            action: id.clone(),
                            chord: None,
                        });
                    }
                    if !keys.is_empty()
                        && widgets::button(ui, ButtonKind::Secondary, "Remove").clicked()
                    {
                        bus.push(Command::SetKeybinding {
                            action: id.clone(),
                            chord: Some(String::new()),
                        });
                    }
                    let label = if is_rec {
                        "Press keys… (Esc)"
                    } else {
                        "Change"
                    };
                    if widgets::button(ui, ButtonKind::Secondary, label).clicked() {
                        recording = if is_rec { None } else { Some(id.clone()) };
                    }
                    if !keys.is_empty() {
                        widgets::kbd(ui, &keys);
                    }
                });
            },
        );
    }
    ctx.data_mut(|d| d.insert_temp(rec_id, recording));
}
