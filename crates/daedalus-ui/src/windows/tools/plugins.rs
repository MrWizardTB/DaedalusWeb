//! Plugins (Plugins artboard): the language servers, debug adapters and
//! tools Daedalus integrates with, what was found on this machine, and
//! how to install what is missing. Tabs All / Installed / Missing / This
//! project, a category list on the left and a search box. Shared plugins
//! (DaedalusPlugins: Web, Mobile, Java, DevOps, Databases, Languages) show
//! a lettered tile and a Run menu with their commands.

use daedalus_core::plugins::{
    Detected, PluginCategory, PluginDef, PluginTab, PluginsView, Probe, catalog,
};
use daedalus_core::{AppState, Command, CommandBus, PluginAction, StructureAction, WindowId};
use egui::{Align, Align2, Color32, Layout, Rect, ScrollArea, Sense, Stroke, Ui, pos2, vec2};

use crate::icons::{self, FileIcon, Icon};
use crate::theme;
use crate::widgets::{self, ButtonKind};
use crate::windows::modal;

const NAV_W: f32 = 200.0;
const HEADER_H: f32 = 46.0;
const FOOTER_H: f32 = 34.0;
const ROW_H: f32 = 78.0;

pub fn show(ctx: &egui::Context, state: &AppState, bus: &mut CommandBus) {
    let mut cmds = Vec::new();
    let view = &state.plugins;
    let r = modal::show_bare(ctx, "plugins", "Plugins", vec2(1280.0, 800.0), 42.0, |ui| {
        let full = ui.max_rect();
        let header = Rect::from_min_size(full.min, vec2(full.width(), HEADER_H));
        let footer = Rect::from_min_max(pos2(full.left(), full.bottom() - FOOTER_H), full.max);
        let nav = Rect::from_min_max(
            pos2(full.left(), header.bottom()),
            pos2(full.left() + NAV_W, footer.top()),
        );
        let list = Rect::from_min_max(pos2(nav.right() + 1.0, header.bottom()), footer.right_top());
        let line = Stroke::new(1.0, theme::border());
        ui.painter()
            .hline(header.x_range(), header.bottom() - 0.5, line);
        ui.painter()
            .hline(footer.x_range(), footer.top() + 0.5, line);
        ui.painter().vline(nav.right() + 0.5, nav.y_range(), line);

        header_row(ui, header, view, &mut cmds);
        categories(ui, nav, view, &mut cmds);
        plugin_list(ui, list, state, &mut cmds);
        footer_row(ui, footer, state);
    });
    if r.dismissed {
        cmds.push(Command::CloseWindow(WindowId::Plugins));
    }
    for c in cmds {
        bus.push(c);
    }
}

fn child(ui: &mut Ui, rect: Rect, layout: Layout) -> Ui {
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout));
    c.set_clip_rect(rect.intersect(ui.clip_rect()));
    c
}

fn header_row(ui: &mut Ui, rect: Rect, view: &PluginsView, cmds: &mut Vec<Command>) {
    let mut h = child(
        ui,
        rect.shrink2(vec2(16.0, 0.0)),
        Layout::left_to_right(Align::Center),
    );
    h.spacing_mut().item_spacing.x = 18.0;
    for (tab, label) in [
        (PluginTab::All, "All"),
        (PluginTab::Installed, "Installed"),
        (PluginTab::Missing, "Missing"),
        (PluginTab::Project, "This project"),
    ] {
        let text = if view.detected.is_some() {
            format!("{label} ({})", view.count(tab))
        } else {
            label.to_owned()
        };
        let resp = widgets::header_tab(&mut h, &text, view.tab == tab);
        if view.tab == tab {
            h.painter().hline(
                resp.rect.x_range(),
                rect.bottom() - 1.5,
                Stroke::new(2.0, theme::accent()),
            );
        }
        if resp.clicked() {
            cmds.push(Command::Plugin(PluginAction::Tab(tab)));
        }
    }
    h.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let tip = if view.scanning {
            "Scanning…"
        } else {
            "Rescan"
        };
        if widgets::icon_button(ui, Icon::Refresh, theme::icon(), tip).clicked() && !view.scanning {
            cmds.push(Command::Plugin(PluginAction::Rescan));
        }
        let w = (ui.available_width() - 40.0).clamp(140.0, 280.0);
        if let Some(q) = widgets::text_input(
            ui,
            "plugins_search",
            &view.query,
            w,
            "Search plugins",
            false,
        ) {
            cmds.push(Command::Plugin(PluginAction::Query(q)));
        }
    });
}

fn categories(ui: &mut Ui, rect: Rect, view: &PluginsView, cmds: &mut Vec<Command>) {
    let mut n = child(ui, rect.shrink(10.0), Layout::top_down(Align::Min));
    n.spacing_mut().item_spacing.y = 2.0;
    if widgets::nav_item(&mut n, "All plugins", view.category.is_none(), false).clicked() {
        cmds.push(Command::Plugin(PluginAction::Category(None)));
    }
    for c in PluginCategory::ALL {
        if !catalog().iter().any(|p| p.category == c) {
            continue;
        }
        if widgets::nav_item(&mut n, c.title(), view.category == Some(c), false).clicked() {
            cmds.push(Command::Plugin(PluginAction::Category(Some(c))));
        }
    }
}

fn plugin_list(ui: &mut Ui, rect: Rect, state: &AppState, cmds: &mut Vec<Command>) {
    let view = &state.plugins;
    let shown = view.visible();
    let mut l = child(ui, rect, Layout::top_down(Align::Min));
    if shown.is_empty() {
        let msg = if view.detected.is_none() && view.tab != PluginTab::All {
            "Scanning…"
        } else {
            "No plugins match"
        };
        l.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            msg,
            theme::ui_font(13.0),
            theme::text_dim(),
        );
        return;
    }
    ScrollArea::vertical()
        .id_salt("plugins_list")
        .auto_shrink([false, false])
        .show_rows(&mut l, ROW_H, shown.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for def in &shown[range] {
                plugin_row(ui, def, state, cmds);
            }
        });
}

fn category_color(c: PluginCategory) -> Color32 {
    match c {
        PluginCategory::Languages => theme::info(),
        PluginCategory::Debugging => theme::error(),
        PluginCategory::VersionControl => theme::syntax::keyword(),
        PluginCategory::BuildTools => theme::success(),
        PluginCategory::Formatters => theme::syntax::function(),
        PluginCategory::Linters => theme::warning(),
        PluginCategory::Testing => theme::syntax::string(),
        PluginCategory::Database => theme::syntax::number(),
        PluginCategory::Profiling => theme::syntax::ty(),
        PluginCategory::Web
        | PluginCategory::Mobile
        | PluginCategory::Java
        | PluginCategory::DevOps
        | PluginCategory::Other => theme::info(),
        PluginCategory::Daedalus => theme::accent(),
    }
}

fn category_icon(c: PluginCategory) -> Icon {
    match c {
        PluginCategory::Languages => Icon::Intellisense,
        PluginCategory::Debugging => Icon::Bug,
        PluginCategory::VersionControl => Icon::Branch,
        PluginCategory::BuildTools => Icon::Build,
        PluginCategory::Formatters => Icon::Script,
        PluginCategory::Linters => Icon::Problems,
        PluginCategory::Testing => Icon::TestFile,
        PluginCategory::Database => Icon::Database,
        PluginCategory::Profiling => Icon::Profiler,
        PluginCategory::Web => Icon::Structure,
        PluginCategory::Mobile => Icon::Maximize,
        PluginCategory::Java => Icon::JavaFile,
        PluginCategory::DevOps => Icon::Package,
        PluginCategory::Other => Icon::Plugin,
        PluginCategory::Daedalus => Icon::Logo,
    }
}

fn badge(ui: &Ui, rect: Rect, def: &PluginDef) {
    // Shared plugins: a tile in the plugin's colour with its letters (the
    // same icon the HUB and the website draw).
    if let Probe::Shared(n) = def.probe
        && let Some(svg) = daedalus_core::shared_plugins::get(n as usize)
            .and_then(|p| crate::plugin_glyphs::glyph(&p.id))
    {
        // A brand glyph on a neutral tile, as the plugin marketplace shows it.
        ui.painter().rect_filled(rect, 9.0, theme::bg_editor());
        ui.painter().rect_stroke(
            rect,
            9.0,
            Stroke::new(1.0, theme::border()),
            egui::StrokeKind::Inside,
        );
        icons::paint_glyph(ui.painter(), rect.shrink(7.0), svg);
        return;
    }
    if let Probe::Shared(n) = def.probe
        && let Some((mark, [r, g, b])) = daedalus_core::shared_plugins::icon(n as usize)
    {
        ui.painter()
            .rect_filled(rect, 9.0, Color32::from_rgb(r, g, b));
        ui.painter().hline(
            (rect.left() + 9.0)..=(rect.right() - 9.0),
            rect.bottom() - 8.0,
            Stroke::new(1.5, Color32::from_white_alpha(90)),
        );
        let size = if mark.chars().count() > 1 { 15.0 } else { 19.0 };
        ui.painter().text(
            rect.center() - vec2(0.0, 2.0),
            Align2::CENTER_CENTER,
            mark,
            theme::semibold(size),
            Color32::WHITE,
        );
        return;
    }
    if !def.badge.is_empty() {
        icons::paint_file(ui.painter(), rect, FileIcon::Lang(def.badge), theme::icon());
        return;
    }
    ui.painter()
        .rect_filled(rect, 8.0, category_color(def.category));
    icons::paint(
        ui.painter(),
        rect.shrink(9.0),
        category_icon(def.category),
        theme::bg_editor(),
    );
}

fn plugin_row(ui: &mut Ui, def: &'static PluginDef, state: &AppState, cmds: &mut Vec<Command>) {
    let view = &state.plugins;
    let enabled = state.config.plugins.is_enabled(def.id);
    let status = view.status(def.id);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
    let selected = view.selected == Some(def.id);
    if selected {
        ui.painter().rect_filled(rect, 0.0, theme::bg_card());
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, 0.0, theme::hover());
    }
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, theme::bg_button()),
    );
    if resp.clicked() {
        cmds.push(Command::Plugin(PluginAction::Select(def.id.to_owned())));
    }

    let icon = Rect::from_min_size(rect.min + vec2(16.0, 14.0), vec2(40.0, 40.0));
    badge(ui, icon, def);

    // Buttons on the right, laid out first so the text knows its width.
    let buttons = Rect::from_min_max(
        pos2(rect.right() - 230.0, rect.top()),
        pos2(rect.right() - 16.0, rect.top() + 46.0),
    );
    let mut b = child(ui, buttons, Layout::right_to_left(Align::Center));
    b.spacing_mut().item_spacing.x = 8.0;
    match status {
        None => {
            widgets::text(&mut b, "Checking…", theme::ui_font(12.0), theme::text_dim());
        }
        Some(Detected::Missing)
            if let Some(tool) = daedalus_core::plugins::toolchain_for(def)
                .or_else(|| missing_prerequisite(def, view)) =>
        {
            // One click: the official toolchain into this edition (no sudo).
            let installing = state.structure.installing;
            if installing == Some(tool) {
                widgets::text(
                    &mut b,
                    "Installing…",
                    theme::ui_font(12.0),
                    theme::warning(),
                );
            } else {
                let own = daedalus_core::plugins::toolchain_for(def) == Some(tool);
                let label = if own {
                    "Install".to_owned()
                } else {
                    format!("Install {} first", tool.short())
                };
                b.add_enabled_ui(installing.is_none(), |b| {
                    if widgets::button_sized(b, ButtonKind::Accent, &label, None, 28.0)
                        .on_hover_text(format!(
                            "Download {} into this edition (official release, SHA-256 checked, no sudo)",
                            tool.label()
                        ))
                        .clicked()
                    {
                        cmds.push(Command::Structure(StructureAction::Install(tool)));
                    }
                });
            }
            if !def.install.is_empty()
                && widgets::button_sized(&mut b, ButtonKind::Secondary, "Copy", None, 28.0)
                    .on_hover_text(def.install)
                    .clicked()
            {
                cmds.push(Command::Plugin(PluginAction::CopyInstall(
                    def.id.to_owned(),
                )));
            }
        }
        Some(Detected::Missing) => {
            if def.install.is_empty() {
                if widgets::button_sized(&mut b, ButtonKind::Secondary, "Copy steps", None, 28.0)
                    .on_hover_text(def.note)
                    .clicked()
                {
                    cmds.push(Command::Plugin(PluginAction::CopyInstall(
                        def.id.to_owned(),
                    )));
                }
            } else {
                if widgets::button_sized(&mut b, ButtonKind::Accent, "Install", None, 28.0)
                    .on_hover_text("Type the install command into a new Terminal tab")
                    .clicked()
                {
                    cmds.push(Command::Plugin(PluginAction::Install(def.id.to_owned())));
                }
                if widgets::button_sized(&mut b, ButtonKind::Secondary, "Copy", None, 28.0)
                    .on_hover_text("Copy the install command")
                    .clicked()
                {
                    cmds.push(Command::Plugin(PluginAction::CopyInstall(
                        def.id.to_owned(),
                    )));
                }
            }
        }
        Some(Detected::NotInstalled) => {
            if def.can_disable() {
                let label = if enabled { "Disable" } else { "Enable" };
                if widgets::button_sized(&mut b, ButtonKind::Secondary, label, None, 28.0)
                    .on_hover_text("Show or hide it in this IDE")
                    .clicked()
                {
                    cmds.push(Command::Plugin(PluginAction::Toggle(def.id.to_owned())));
                }
            }
            if enabled {
                run_menu(&mut b, def, cmds);
            }
            let kind = def
                .shared()
                .map_or("Library", |p| if p.service { "Service" } else { "Library" });
            widgets::text(&mut b, kind, theme::semibold(12.0), theme::text_secondary());
        }
        Some(Detected::Bundled) => {
            widgets::text(
                &mut b,
                "Bundled",
                theme::ui_font(12.0),
                theme::text_secondary(),
            );
        }
        Some(Detected::Found { .. }) => {
            if def.can_disable() {
                let label = if enabled { "Disable" } else { "Enable" };
                let kind = if enabled {
                    ButtonKind::Secondary
                } else {
                    ButtonKind::Primary
                };
                if widgets::button_sized(&mut b, kind, label, None, 28.0).clicked() {
                    cmds.push(Command::Plugin(PluginAction::Toggle(def.id.to_owned())));
                }
            }
            if enabled {
                run_menu(&mut b, def, cmds);
            }
            let (text, color) = if enabled {
                ("Installed", theme::success())
            } else {
                ("Disabled", theme::text_dim())
            };
            widgets::text(&mut b, text, theme::semibold(12.0), color);
        }
    }

    let left = icon.right() + 14.0;
    let text_w = (buttons.left() - 12.0 - left).max(60.0);
    let painter = ui.painter_at(rect);
    let name_color = if enabled {
        theme::text_emphasis()
    } else {
        theme::text_secondary()
    };
    let name = painter.text(
        pos2(left, rect.top() + 14.0),
        Align2::LEFT_TOP,
        def.name,
        theme::semibold(13.0),
        name_color,
    );
    painter.text(
        pos2(name.right() + 6.0, rect.top() + 14.0),
        Align2::LEFT_TOP,
        format!("· {}", def.vendor),
        theme::ui_font(12.0),
        theme::text_dim(),
    );
    painter.text(
        pos2(left, rect.top() + 34.0),
        Align2::LEFT_TOP,
        widgets::elide(ui, def.description, theme::ui_font(12.0), text_w),
        theme::ui_font(12.0),
        theme::text_secondary(),
    );
    let (mut meta, mut color) = meta_line(def, status, enabled);
    if view.is_used(def.id) {
        meta = format!("Used in this project · {meta}");
        color = theme::success();
    }
    if let Some(daedalus_core::state::ServerPhase::Missing(why)) = lsp_phase(def, state)
        && why.starts_with("install failed")
    {
        meta = why.clone();
        color = theme::error();
    }
    painter.text(
        pos2(left, rect.top() + 54.0),
        Align2::LEFT_TOP,
        widgets::elide(ui, &meta, theme::mono(11.5), rect.right() - 16.0 - left),
        theme::mono(11.5),
        color,
    );
}

/// "Run ▾" with a shared plugin's commands; each runs in a new Terminal
/// tab in the project folder.
fn run_menu(ui: &mut Ui, def: &PluginDef, cmds: &mut Vec<Command>) {
    let Some(p) = def.shared().filter(|p| !p.tasks.is_empty()) else {
        return;
    };
    ui.menu_button("Run ▾", |ui| {
        for (n, t) in p.tasks.iter().enumerate() {
            if ui
                .button(&t.name)
                .on_hover_text(format!("$ {}", t.run))
                .clicked()
            {
                cmds.push(Command::Plugin(PluginAction::RunTask(def.id.to_owned(), n)));
                ui.close();
            }
        }
    })
    .response
    .on_hover_text("Run one of its commands in the project folder");
}

/// The toolchain this plugin's install command needs, when it is missing.
fn missing_prerequisite(
    def: &PluginDef,
    view: &PluginsView,
) -> Option<daedalus_core::toolchains::Tool> {
    let (tool, plugin) = daedalus_core::plugins::prerequisite(def)?;
    matches!(view.status(plugin), Some(Detected::Missing)).then_some(tool)
}

fn meta_line(def: &PluginDef, status: Option<&Detected>, enabled: bool) -> (String, Color32) {
    match status {
        None => ("…".into(), theme::text_dim()),
        Some(Detected::Bundled) => (
            format!("Built into {}", daedalus_core::edition::PRODUCT_NAME),
            theme::text_dim(),
        ),
        Some(Detected::Found { path, version }) => {
            let mut s = path.display().to_string();
            if !version.is_empty() {
                s = format!("{version} · {s}");
            }
            if !enabled {
                s = format!("disabled · {s}");
            }
            let used = daedalus_core::plugins::used_by(def);
            if !used.is_empty() {
                s = format!("Used by {} · {s}", used.join(", "));
            }
            (s, theme::text_dim())
        }
        Some(Detected::NotInstalled) => (
            match def.shared() {
                Some(p) if !p.home.is_empty() && !def.note.is_empty() => {
                    format!("{} · {}", def.note, p.home)
                }
                Some(p) if !p.home.is_empty() => p.home.clone(),
                _ => def.note.to_owned(),
            },
            theme::text_dim(),
        ),
        Some(Detected::Missing) if def.install.is_empty() => {
            (format!("Not found · {}", def.note), theme::warning())
        }
        Some(Detected::Missing) => (format!("Not found · $ {}", def.install), theme::warning()),
    }
}

fn lsp_phase<'a>(
    def: &PluginDef,
    state: &'a AppState,
) -> Option<&'a daedalus_core::state::ServerPhase> {
    match def.probe {
        Probe::Lsp(lang) => state.servers.get(&lang.server_family()).map(|i| &i.phase),
        _ => None,
    }
}

fn footer_row(ui: &mut Ui, rect: Rect, state: &AppState) {
    let view = &state.plugins;
    let st = &state.structure;
    let (text, color) = match (&st.installing, &st.install_result) {
        (Some(t), _) => (
            format!(
                "Installing {}… {}",
                t.short(),
                st.install_log.last().map(String::as_str).unwrap_or("")
            ),
            theme::warning(),
        ),
        (None, Some((msg, ok))) if !view.scanning => (
            msg.lines().next().unwrap_or("").to_owned(),
            if *ok {
                theme::success()
            } else {
                theme::error()
            },
        ),
        _ => (footer_text(view), theme::text_secondary()),
    };
    ui.painter().text(
        pos2(rect.left() + 16.0, rect.center().y),
        Align2::LEFT_CENTER,
        widgets::elide(ui, &text, theme::ui_font(12.0), rect.width() - 32.0),
        theme::ui_font(12.0),
        color,
    );
}

fn footer_text(view: &PluginsView) -> String {
    match &view.detected {
        _ if view.scanning => "Scanning PATH and toolchain directories…".to_owned(),
        None => String::new(),
        Some(_) => format!(
            "{} of {} installed · Daedalus never downloads language servers (their commands are typed into a Terminal tab for you to run); toolchains install in one click, official and SHA-256 checked",
            view.count(PluginTab::Installed),
            catalog().len()
        ),
    }
}
