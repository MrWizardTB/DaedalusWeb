//! Settings dialog: navigation tree, generic setting editors (plus the
//! artboard's custom "Daedalus Labyrinth" page), Cancel / Apply / OK.
//!
//! Edits go to `AppState::settings.draft` via `SetSetting`; Apply / OK commit
//! the draft and persist it, Cancel discards it.

use daedalus_core::settings::{self, SettingDef, SettingKind, SettingValue, SettingsPage};
use daedalus_core::{AppState, Command, CommandBus, WindowId, config::Config};
use egui::{Align, Align2, Id, Layout, Rect, ScrollArea, Sense, Stroke, Ui, pos2, vec2};

use crate::windows::modal;
use crate::actions;
use crate::theme;
use crate::widgets::{self, ButtonKind};

const NAV_W: f32 = 230.0;

pub fn show(ctx: &egui::Context, state: &AppState, bus: &mut CommandBus) {
    let Some(draft) = &state.settings.draft else {
        return;
    };
    let page = state.settings.page;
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
                Stroke::new(1.0, theme::BORDER),
            );
            let mut nav_ui =
                ui.new_child(egui::UiBuilder::new().max_rect(nav.shrink2(vec2(10.0, 12.0))));
            nav_tree(&mut nav_ui, page, &mut filter, bus);
            let mut content_ui =
                ui.new_child(egui::UiBuilder::new().max_rect(content.shrink2(vec2(26.0, 20.0))));
            ScrollArea::vertical()
                .auto_shrink(false)
                .show(&mut content_ui, |ui| {
                    page_content(ui, page, draft, &filter, bus)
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
            ui.painter().rect_filled(rect, 4.0, theme::SELECTION);
        } else if resp.hovered() {
            ui.painter().rect_filled(rect, 4.0, theme::HOVER);
        }
        let color = if selected || p == SettingsPage::Labyrinth {
            theme::TEXT_EMPHASIS
        } else {
            theme::TEXT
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
    widgets::text(ui, text, theme::ui_font(12.0), theme::TEXT_SECONDARY);
    ui.add_space(6.0);
}

fn page_content(
    ui: &mut Ui,
    page: SettingsPage,
    draft: &Config,
    filter: &str,
    bus: &mut CommandBus,
) {
    let crumb = page.breadcrumb();
    if !crumb.is_empty() {
        widgets::text(ui, crumb, theme::ui_font(12.0), theme::TEXT_SECONDARY);
        ui.add_space(4.0);
    }
    widgets::text(
        ui,
        page.title(),
        theme::semibold(18.0),
        theme::TEXT_EMPHASIS,
    );
    ui.add_space(18.0);
    match page {
        SettingsPage::Labyrinth => labyrinth_page(ui, draft, bus),
        SettingsPage::Keymap => keymap_page(ui, filter),
        SettingsPage::Plugins => {
            widgets::text(
                ui,
                "Browse, install and update plugins in the Plugin Marketplace.",
                theme::ui_font(13.0),
                theme::TEXT,
            );
            ui.add_space(12.0);
            if widgets::button(ui, ButtonKind::Secondary, "Open Plugin Marketplace…").clicked() {
                bus.push(Command::ShowWindow(WindowId::Plugins));
            }
        }
        SettingsPage::Build => {
            widgets::text(
                ui,
                "Choose a sub-page: Compiler, Gradle or Daedalus Labyrinth.",
                theme::ui_font(13.0),
                theme::TEXT,
            );
        }
        _ => generic_page(ui, page, draft, bus),
    }
}

fn generic_page(ui: &mut Ui, page: SettingsPage, draft: &Config, bus: &mut CommandBus) {
    let mut group = "";
    for d in settings::page_defs(page) {
        if d.group != group {
            if !group.is_empty() {
                ui.add_space(16.0);
            }
            group = d.group;
            label(ui, group);
        }
        setting_row(ui, d, draft, bus);
        ui.add_space(10.0);
    }
}

fn setting_row(ui: &mut Ui, d: &'static SettingDef, draft: &Config, bus: &mut CommandBus) {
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
                widgets::text(ui, d.label, theme::ui_font(13.0), theme::TEXT_EMPHASIS);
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
                widgets::text(ui, d.label, theme::ui_font(13.0), theme::TEXT_EMPHASIS);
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
            widgets::text(ui, d.label, theme::ui_font(13.0), theme::TEXT_EMPHASIS);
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
        _ => {}
    }
}

/// The artboard's page: build-tool cards, engine picker, grid size, options.
fn labyrinth_page(ui: &mut Ui, draft: &Config, bus: &mut CommandBus) {
    // Build tool cards.
    label(ui, "Build tool");
    let tools = ["Gradle", "Maven", "Daedalus Native"];
    let current = match draft.get("build.tool") {
        Some(SettingValue::Choice(i)) => i,
        _ => 0,
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let w = (ui.available_width() - 16.0) / 3.0;
        for (i, name) in tools.iter().enumerate() {
            let (rect, resp) = ui.allocate_exact_size(vec2(w, 36.0), Sense::click());
            let selected = i == current;
            let (fill, stroke) = if selected {
                (theme::SELECTION, theme::ACCENT)
            } else if resp.hovered() {
                (theme::HOVER, theme::BORDER_INPUT)
            } else {
                (egui::Color32::TRANSPARENT, theme::BORDER_INPUT)
            };
            ui.painter().rect(
                rect,
                6.0,
                fill,
                Stroke::new(1.0, stroke),
                egui::StrokeKind::Inside,
            );
            let r = ui.painter().text(
                pos2(rect.left() + 12.0, rect.center().y),
                Align2::LEFT_CENTER,
                *name,
                theme::ui_font(13.0),
                if selected {
                    theme::TEXT_EMPHASIS
                } else {
                    theme::TEXT
                },
            );
            if i == 0 {
                ui.painter().text(
                    pos2(r.right() + 6.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    "· recommended",
                    theme::ui_font(12.0),
                    theme::TEXT_SECONDARY,
                );
            }
            if resp.clicked() {
                bus.push(Command::SetSetting {
                    id: "build.tool",
                    value: SettingValue::Choice(i),
                });
            }
        }
    });
    ui.add_space(16.0);

    // Maze engine.
    label(ui, "Maze engine");
    let engines = [
        ("Thread solver", "carves with depth-first backtracking"),
        ("Prim", "grows from a random frontier"),
        ("Kruskal", "joins random disjoint sets"),
    ];
    let engine = match draft.get("labyrinth.engine") {
        Some(SettingValue::Choice(i)) => i.min(2),
        _ => 0,
    };
    let (name, blurb) = engines[engine];
    egui::ComboBox::from_id_salt("labyrinth.engine")
        .selected_text(format!("{name}   ({blurb})"))
        .width(ui.available_width())
        .show_ui(ui, |ui| {
            for (i, (n, b)) in engines.iter().enumerate() {
                if ui
                    .selectable_label(i == engine, format!("{n}   ({b})"))
                    .clicked()
                {
                    bus.push(Command::SetSetting {
                        id: "labyrinth.engine",
                        value: SettingValue::Choice(i),
                    });
                }
            }
        });
    ui.add_space(16.0);

    // Grid size: "64 by 48 cells".
    label(ui, "Default grid size");
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        for (i, id) in ["labyrinth.grid_width", "labyrinth.grid_height"]
            .into_iter()
            .enumerate()
        {
            if i == 1 {
                widgets::text(ui, "by", theme::ui_font(13.0), theme::TEXT_SECONDARY);
            }
            if let Some(SettingValue::Int(mut n)) = draft.get(id)
                && ui
                    .add_sized(
                        vec2(90.0, 28.0),
                        egui::DragValue::new(&mut n).range(2..=4096),
                    )
                    .changed()
            {
                bus.push(Command::SetSetting {
                    id,
                    value: SettingValue::Int(n),
                });
            }
        }
        widgets::text(ui, "cells", theme::ui_font(12.0), theme::TEXT_SECONDARY);
    });
    ui.add_space(16.0);

    label(ui, "Options");
    for id in [
        "labyrinth.rerun",
        "labyrinth.dead_ends",
        "labyrinth.shortest",
    ] {
        if let Some(d) = settings::def(id) {
            setting_row(ui, d, draft, bus);
            ui.add_space(10.0);
        }
    }
}

fn keymap_page(ui: &mut Ui, filter: &str) {
    let f = filter.trim().to_lowercase();
    let rows: Vec<_> = actions::all_actions()
        .into_iter()
        .filter(|a| a.shortcut.is_some() || a.shortcut_hint.is_some())
        .filter(|a| f.is_empty() || a.label.to_lowercase().contains(&f))
        .collect();
    let ctx = ui.ctx().clone();
    for a in rows {
        let keys = a
            .shortcut
            .map(|s| ctx.format_shortcut(&s))
            .or(a.shortcut_hint.map(str::to_owned))
            .unwrap_or_default();
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), 26.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                widgets::text(
                    ui,
                    a.label.trim_end_matches('…'),
                    theme::ui_font(13.0),
                    theme::TEXT,
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    widgets::kbd(ui, &keys);
                });
            },
        );
    }
}
