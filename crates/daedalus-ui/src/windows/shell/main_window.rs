//! Main window: title/menu bar, run toolbar, tool strips, project tree,
//! tabbed editor, bottom tool panel and status bar.
//!
//! Layout follows the "Main window" artboard at 1440×900: 38 px title bar,
//! 36 px tool strips, 250 px project panel, 206 px run panel, 26 px status bar.

use std::sync::LazyLock;

use daedalus_core::{
    AppState, Command, CommandBus, FileAction, WindowId,
    state::{ConsoleKind, ConsoleLine, RunStatus},
};
use egui::{
    Align, Align2, Button, Frame, Layout, Margin, Panel, Rect, RichText, ScrollArea, Sense, Stroke,
    Ui, pos2, vec2,
};

use crate::actions::{self, MenuEntry};
use crate::icons::{self, Icon};
use crate::widgets::{self, PillLead};
use crate::{editor_view, theme, windows};

const TITLE_H: f32 = 38.0;
const STRIP_W: f32 = 36.0;
const STATUS_H: f32 = 26.0;
const HEADER_H: f32 = 30.0;
const TREE_ROW_H: f32 = 22.0;

static MENUS: LazyLock<Vec<(&'static str, Vec<MenuEntry>)>> = LazyLock::new(actions::menu_bar);

fn bar_frame() -> Frame {
    Frame::new().fill(theme::bg_bar())
}

pub fn show(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    actions::sync_live_edit(state);
    Panel::top("title_bar")
        .exact_size(TITLE_H)
        .frame(bar_frame().inner_margin(Margin {
            left: 12,
            right: 10,
            top: 0,
            bottom: 0,
        }))
        .show(ui, |ui| title_bar(ui, state, bus));

    Panel::bottom("status_bar")
        .exact_size(STATUS_H)
        .frame(bar_frame().inner_margin(Margin::symmetric(12, 0)))
        .show(ui, |ui| status_bar(ui, state, bus));

    let maximized = state.layout.bottom_maximized && state.layout.bottom.is_some();
    if let Some(w) = state.layout.bottom
        && !maximized
    {
        Panel::bottom("bottom_tool")
            .default_size(206.0)
            .size_range(90.0..=f32::INFINITY)
            .resizable(true)
            .frame(Frame::new().fill(theme::bg_editor()))
            .show(ui, |ui| bottom_tool(ui, state, bus, w));
    }

    Panel::left("left_strip")
        .exact_size(STRIP_W)
        .resizable(false)
        .frame(bar_frame().inner_margin(Margin {
            left: 5,
            right: 5,
            top: 8,
            bottom: 8,
        }))
        .show(ui, |ui| {
            let r = ui.max_rect();
            ui.painter().vline(
                r.right() + 4.5,
                r.y_range().expand(8.0),
                Stroke::new(1.0, theme::border()),
            );
            left_strip(ui, state, bus)
        });

    Panel::right("right_strip")
        .exact_size(STRIP_W)
        .resizable(false)
        .frame(bar_frame().inner_margin(Margin {
            left: 5,
            right: 5,
            top: 8,
            bottom: 8,
        }))
        .show(ui, |ui| {
            let r = ui.max_rect();
            ui.painter().vline(
                r.left() - 4.5,
                r.y_range().expand(8.0),
                Stroke::new(1.0, theme::border()),
            );
            right_strip(ui, state, bus)
        });

    if maximized {
        let w = state.layout.bottom.unwrap_or(WindowId::Run);
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::bg_editor()))
            .show(ui, |ui| bottom_tool(ui, state, bus, w));
        return;
    }

    if let Some(w) = state.layout.left {
        // Git keeps its own (wider) width, as the right-hand windows do.
        let (id, width) = match w {
            WindowId::VersionControl => ("left_tool_git", 380.0),
            _ => ("left_tool", 250.0),
        };
        Panel::left(id)
            .default_size(width)
            .size_range(160.0..=700.0)
            .resizable(true)
            .frame(Frame::new().fill(theme::bg_editor()))
            .show(ui, |ui| match w {
                WindowId::Project => project_panel(ui, state, bus),
                WindowId::Bookmarks => windows::bookmarks::show(ui, state, bus),
                WindowId::Structure => windows::structure::show(ui, state, bus),
                WindowId::VersionControl => windows::version_control::body(ui, state, bus),
                _ => {}
            });
    }

    if let Some(w) = state.layout.right {
        // Each right-hand window keeps its own width; Database opens wide.
        let (id, width) = match w {
            WindowId::Database => ("right_tool_database", 640.0),
            WindowId::Gradle => ("right_tool_gradle", 460.0),
            WindowId::Maven => ("right_tool_maven", 460.0),
            WindowId::Website => ("right_tool_website", 440.0),
            _ => ("right_tool", 380.0),
        };
        Panel::right(id)
            .default_size(width)
            .size_range(220.0..=1100.0)
            .resizable(true)
            .frame(Frame::new().fill(theme::bg_editor()))
            .show(ui, |ui| match w {
                WindowId::Database => windows::database::show(ui, state, bus),
                WindowId::Gradle => windows::gradle::show(ui, state, bus),
                WindowId::Maven => windows::maven::show(ui, state, bus),
                WindowId::Website => windows::website::show(ui, state, bus),
                _ => {}
            });
    }

    egui::CentralPanel::default()
        .frame(Frame::new().fill(theme::bg_editor()))
        .show(ui, |ui| editor_view::show(ui, state, bus));
}

// ---- title bar ----------------------------------------------------------------

fn title_bar(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        let (logo, logo_resp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
        if let Some(e) = daedalus_core::edition::current() {
            logo_resp.on_hover_text(format!("{}\n{}", e.product, e.summary));
        }
        icons::paint(ui.painter(), logo, Icon::Logo, theme::accent());

        // MenuBar claims the full row, so the rest of the bar lives inside it.
        egui::MenuBar::new().ui(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.spacing_mut().button_padding = vec2(8.0, 5.0);
            for (title, entries) in MENUS.iter() {
                ui.menu_button(RichText::new(*title).color(theme::text_emphasis()), |ui| {
                    ui.set_min_width(220.0);
                    menu_entries(ui, entries, bus);
                });
            }
            ui.add_space(14.0);
            title_bar_tail(ui, state, bus);
        });
    });
}

fn title_bar_tail(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    ui.spacing_mut().item_spacing.x = 8.0;
    let name = if state.project.name.is_empty() {
        "No project"
    } else {
        &state.project.name
    };
    // The right-hand group (run configuration, Run, Debug, Search) is laid
    // out right to left, so on a narrow window it would draw over the menus
    // and the project pill: drop the pills that do not fit, project first.
    let gap = ui.spacing().item_spacing.x;
    let live = actions::live_edit_available();
    let icons_w = if live { 4.0 } else { 3.0 } * (28.0 + gap);
    let run_w = widgets::pill_width(ui, &state.run.config_name, true, 120.0) + gap;
    let project_w = widgets::pill_width(ui, name, true, 0.0) + gap;
    let avail = ui.available_width();
    let show_project = avail >= project_w + run_w + icons_w;
    let show_run = avail >= run_w + icons_w;
    if show_project
        && widgets::pill(ui, name, Some(PillLead::Dot(theme::accent())), 0.0)
            .on_hover_text("Switch project")
            .clicked()
    {
        bus.push(Command::ShowWindow(WindowId::Welcome));
    }

    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if widgets::icon_button(
            ui,
            Icon::Search,
            theme::text(),
            "Search Everywhere (Shift Shift)",
        )
        .clicked()
        {
            bus.push(Command::ShowWindow(WindowId::SearchEverywhere));
        }
        if live && widgets::icon_button(
            ui,
            Icon::LiveEdit,
            theme::text(),
            "Live Edit in Browser (Ctrl+Shift+L): this HTML page or the project, updates as you type",
        )
        .clicked()
        {
            bus.push(Command::LiveEdit(None));
        }
        if widgets::icon_button(ui, Icon::Bug, theme::accent(), "Debug (Shift+F9)").clicked() {
            bus.push(Command::Debug(daedalus_core::DebugAction::Start));
        }
        let running = state.run.status == RunStatus::Running;
        let (icon, color, tip, cmd) = if running {
            (Icon::Stop, theme::error(), "Stop (Ctrl+F2)", Command::Stop)
        } else {
            (
                Icon::Play,
                theme::success(),
                "Run (Shift+F10)",
                Command::Run,
            )
        };
        if widgets::icon_button(ui, icon, color, tip).clicked() {
            bus.push(cmd);
        }
        if !show_run {
            return;
        }
        let pill = widgets::pill(
            ui,
            &state.run.config_name,
            Some(PillLead::Play(theme::success())),
            120.0,
        )
        .on_hover_text("Run configurations");
        egui::Popup::menu(&pill).show(|ui| {
            ui.set_min_width(220.0);
            for (i, c) in state.run.configs.iter().enumerate() {
                if ui
                    .selectable_label(i == state.run.selected, &c.name)
                    .clicked()
                {
                    bus.push(Command::SelectRunConfig(i));
                    ui.close();
                }
            }
            if !state.run.configs.is_empty() {
                ui.separator();
            }
            if ui.button("Edit Configurations…").clicked() {
                bus.push(Command::ShowWindow(WindowId::RunConfigurations));
                ui.close();
            }
        });
    });
}

fn menu_entries(ui: &mut Ui, entries: &[MenuEntry], bus: &mut CommandBus) {
    for entry in entries {
        match entry {
            // Live Edit hides with its plugin (the menus are built once).
            MenuEntry::Action(a)
                if matches!(a.command, Command::LiveEdit(_) | Command::StopLive)
                    && !actions::live_edit_available() => {}
            MenuEntry::Action(a) => {
                let mut b = Button::new(a.label);
                if let Some(s) = &a.shortcut {
                    b = b.shortcut_text(ui.ctx().format_shortcut(s));
                } else if let Some(hint) = a.shortcut_hint {
                    b = b.shortcut_text(hint);
                }
                if ui.add(b).clicked() {
                    bus.push(a.command.clone());
                    ui.close();
                }
            }
            MenuEntry::Separator => {
                ui.separator();
            }
            MenuEntry::Submenu(title, inner) => {
                ui.menu_button(*title, |ui| {
                    ui.set_min_width(220.0);
                    menu_entries(ui, inner, bus);
                });
            }
        }
    }
}

// ---- tool strips --------------------------------------------------------------

fn left_strip(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    let top = [
        (Icon::Folder, WindowId::Project, "Project (Alt+1)"),
        (Icon::Branch, WindowId::VersionControl, "Git (Alt+9)"),
        (Icon::Structure, WindowId::Structure, "Structure (Alt+7)"),
        (Icon::Bookmark, WindowId::Bookmarks, "Bookmarks (Alt+2)"),
    ];
    let bottom = [
        (Icon::Problems, WindowId::Problems, "Problems (Alt+6)"),
        (Icon::Terminal, WindowId::Terminal, "Terminal (Alt+F12)"),
        (Icon::Play, WindowId::Run, "Run (Alt+4)"),
    ];
    // Both groups plus a gap between them; a shorter window would draw the
    // bottom group over the top one, so it gets one scrolling column instead.
    let needed = (top.len() + bottom.len()) as f32 * (STRIP_BUTTON + STRIP_GAP) + 16.0;
    ui.spacing_mut().item_spacing.y = STRIP_GAP;
    if ui.available_height() < needed {
        egui::ScrollArea::vertical()
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    for (icon, w, tip) in top.into_iter().chain(bottom) {
                        strip_button(ui, state, bus, icon, w, tip);
                    }
                });
            });
        return;
    }
    ui.vertical_centered(|ui| {
        for (icon, w, tip) in top {
            strip_button(ui, state, bus, icon, w, tip);
        }
        ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
            for (icon, w, tip) in bottom {
                strip_button(ui, state, bus, icon, w, tip);
            }
        });
    });
}

const STRIP_BUTTON: f32 = 26.0;
const STRIP_GAP: f32 = 6.0;

/// Tool-strip button: accent icon on a tinted fill when its window is open
/// (the New UI look: no extra edge marker, which sat on the window border).
fn strip_button(
    ui: &mut Ui,
    state: &AppState,
    bus: &mut CommandBus,
    icon: Icon,
    w: WindowId,
    tip: &str,
) {
    let open = state.is_window_open(w);
    let color = if open { theme::accent() } else { theme::icon() };
    let size = vec2(STRIP_BUTTON, STRIP_BUTTON);
    if widgets::icon_toggle(ui, icon, color, open, tip, size).clicked() {
        bus.push(Command::ToggleWindow(w));
    }
}

fn right_strip(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        for w in [
            WindowId::Gradle,
            WindowId::Database,
            WindowId::Maven,
            WindowId::Website,
        ]
        .into_iter()
        .filter(|w| w.in_edition())
        {
            if widgets::vertical_label(ui, w.title(), state.is_window_open(w)).clicked() {
                bus.push(Command::ToggleWindow(w));
            }
        }
    });
}

// ---- project panel ------------------------------------------------------------

fn panel_header(ui: &mut Ui, title: &str) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
    ui.painter().text(
        pos2(rect.left() + 12.0, rect.center().y),
        Align2::LEFT_CENTER,
        title.to_uppercase(),
        theme::semibold(12.0),
        theme::text_secondary(),
    );
    let more = Rect::from_center_size(pos2(rect.right() - 18.0, rect.center().y), vec2(20.0, 20.0));
    let resp = ui.interact(
        more,
        ui.scope_id().with(("header_more", title)),
        Sense::click(),
    );
    if resp.hovered() {
        ui.painter().rect_filled(more, 3.0, theme::hover());
    }
    icons::paint(
        ui.painter(),
        more.shrink(3.0),
        Icon::More,
        theme::text_secondary(),
    );
    resp
}

fn project_panel(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    if panel_header(ui, "Project")
        .on_hover_text("Hide (Alt+1)")
        .clicked()
    {
        bus.push(Command::CloseWindow(WindowId::Project));
    }
    let rows = state.tree.visible_rows();
    // An invisible focusable widget over the panel holds keyboard focus for
    // the tree (rows request it on click).
    let _ = ui.interact(
        ui.max_rect(),
        tree_focus_id(),
        Sense::focusable_noninteractive(),
    );
    tree_keys(ui, state, bus, &rows);
    ui.spacing_mut().item_spacing.y = 0.0;
    let out = ScrollArea::vertical().auto_shrink(false).show_rows(
        ui,
        TREE_ROW_H,
        rows.len(),
        |ui, range| {
            for row in &rows[range] {
                tree_row(ui, state, bus, row.id, row.depth);
            }
        },
    );
    // Right-click on empty space below the rows: actions on the project root.
    let content_bottom =
        out.inner_rect.top() + rows.len() as f32 * TREE_ROW_H - out.state.clamped_offset().y;
    if state.project.root.is_some() && content_bottom < out.inner_rect.bottom() {
        let mut empty = out.inner_rect;
        empty.min.y = content_bottom.max(empty.min.y);
        let blank = ui.interact(
            empty,
            egui::Id::unique("project_tree_blank"),
            Sense::click(),
        );
        if blank.secondary_clicked() {
            bus.push(Command::SelectNode(state.tree.roots[0]));
        }
        blank.context_menu(|ui| tree_menu(ui, state, bus, true));
    }
}

/// Focus id of the Project tree, so its keys (Delete, Shift+F6, arrows)
/// only act while the tree, not the editor, has the keyboard.
pub fn tree_focus_id() -> egui::Id {
    egui::Id::unique("project_tree_focus")
}

fn tree_keys(
    ui: &mut Ui,
    state: &AppState,
    bus: &mut CommandBus,
    rows: &[daedalus_core::project::VisibleRow],
) {
    let id = tree_focus_id();
    if !ui.memory(|m| m.has_focus(id)) {
        return;
    }
    // Keep arrows and Tab from moving egui focus to other widgets.
    ui.memory_mut(|m| {
        m.set_focus_lock_filter(
            id,
            egui::EventFilter {
                tab: true,
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: false,
            },
        )
    });
    use egui::{Key, Modifiers};
    let pos = state
        .selected_node
        .and_then(|s| rows.iter().position(|r| r.id == s));
    ui.input_mut(|i| {
        let mut press = |m: Modifiers, k: Key| i.consume_key(m, k);
        if press(Modifiers::NONE, Key::Delete) {
            bus.push(Command::Files(FileAction::Delete));
        } else if press(Modifiers::SHIFT, Key::F6) || press(Modifiers::NONE, Key::F2) {
            bus.push(Command::Files(FileAction::Rename));
        } else if press(Modifiers::ALT, Key::Insert) || press(Modifiers::ALT, Key::N) {
            bus.push(Command::Files(FileAction::NewFile));
        } else if press(Modifiers::COMMAND, Key::X) {
            bus.push(Command::Files(FileAction::Cut));
        } else if press(Modifiers::COMMAND, Key::C) {
            bus.push(Command::Files(FileAction::Copy));
        } else if press(Modifiers::COMMAND, Key::V) {
            bus.push(Command::Files(FileAction::Paste));
        } else if press(Modifiers::NONE, Key::ArrowDown) {
            let next = pos.map_or(0, |p| (p + 1).min(rows.len().saturating_sub(1)));
            if let Some(r) = rows.get(next) {
                bus.push(Command::SelectNode(r.id));
            }
        } else if press(Modifiers::NONE, Key::ArrowUp) {
            if let Some(r) = rows.get(pos.map_or(0, |p| p.saturating_sub(1))) {
                bus.push(Command::SelectNode(r.id));
            }
        } else if let Some(p) = pos {
            let row = rows[p];
            let node = state.tree.node(row.id);
            let expandable = state.tree.is_expandable(row.id);
            if press(Modifiers::NONE, Key::Enter) {
                bus.push(Command::OpenNode(row.id));
            } else if press(Modifiers::NONE, Key::ArrowRight) {
                if expandable && !node.expanded {
                    bus.push(Command::ToggleNode(row.id));
                } else if let Some(child) = rows.get(p + 1).filter(|c| c.depth > row.depth) {
                    bus.push(Command::SelectNode(child.id));
                }
            } else if press(Modifiers::NONE, Key::ArrowLeft) {
                if expandable && node.expanded {
                    bus.push(Command::ToggleNode(row.id));
                } else if let Some(parent) = rows[..p].iter().rev().find(|r| r.depth < row.depth) {
                    bus.push(Command::SelectNode(parent.id));
                }
            }
        }
    });
}

/// Context menu of a tree row (or the blank area: `root`), laid out like
/// IntelliJ's: New, clipboard, refactor, open-in, reload.
fn tree_menu(ui: &mut Ui, state: &AppState, bus: &mut CommandBus, root: bool) {
    use daedalus_core::file_ops::NewKind;
    ui.set_min_width(240.0);
    let mut pick: Option<Command> = None;
    let mut item = |ui: &mut Ui, label: &str, hint: &str, action: FileAction, enabled: bool| {
        let b = egui::Button::new(label).shortcut_text(
            RichText::new(hint)
                .font(theme::ui_font(12.0))
                .color(theme::text_dim()),
        );
        if ui.add_enabled(enabled, b).clicked() {
            bus.push(Command::Files(action));
            ui.close();
        }
    };
    let selected = state
        .selected_node
        .and_then(|id| state.tree.nodes.get(id))
        .filter(|n| n.path.is_some());
    let is_root_node = root || state.selected_node == state.tree.roots.first().copied();
    let editable = selected.is_some() && !is_root_node;

    ui.menu_button("New", |ui| {
        ui.set_min_width(200.0);
        item(ui, "File", "Alt+Insert", FileAction::NewFile, true);
        item(ui, "Directory", "", FileAction::NewDirectory, true);
        ui.separator();
        let mut langs: Vec<daedalus_core::Language> = state
            .project
            .root
            .as_deref()
            .map(daedalus_core::state::project_languages)
            .unwrap_or_default();
        langs.extend(state.servers.keys().copied());
        langs.extend(state.editors.iter().map(|t| t.language));
        let shown = NewKind::for_project(&langs);
        for kind in &shown {
            item(ui, kind.label(), "", FileAction::NewOfKind(*kind), true);
        }
        // Every other language the IDE knows, alphabetically.
        let mut rest: Vec<NewKind> = NewKind::all()
            .into_iter()
            .filter(|k| !shown.contains(k))
            .filter(|k| daedalus_core::edition::allows(k.language()))
            .collect();
        rest.sort_by_key(|k| k.label().to_lowercase());
        ui.menu_button("More Languages", |ui| {
            ui.set_min_width(200.0);
            egui::ScrollArea::vertical()
                .max_height(420.0)
                .show(ui, |ui| {
                    for kind in rest {
                        item(ui, kind.label(), "", FileAction::NewOfKind(kind), true);
                    }
                });
        });
        // Settings › Editor › File and Code Templates, as in JetBrains IDEs.
        let templates = daedalus_core::file_templates::all(&state.config.file_templates);
        ui.menu_button("From Template", |ui| {
            ui.set_min_width(220.0);
            egui::ScrollArea::vertical()
                .max_height(420.0)
                .show(ui, |ui| {
                    for t in &templates {
                        if ui.button(&t.name).clicked() {
                            pick = Some(Command::NewFromTemplate(t.name.clone()));
                            ui.close();
                        }
                    }
                });
            ui.separator();
            if ui.button("Edit File Templates…").clicked() {
                pick = Some(Command::ShowSettingsPage(
                    daedalus_core::settings::SettingsPage::FileTemplates,
                ));
                ui.close();
            }
        });
    });
    ui.separator();
    item(ui, "Cut", "Ctrl+X", FileAction::Cut, editable);
    item(ui, "Copy", "Ctrl+C", FileAction::Copy, editable);
    ui.menu_button("Copy Path/Reference…", |ui| {
        ui.set_min_width(220.0);
        item(ui, "Absolute Path", "", FileAction::CopyPath, true);
        item(
            ui,
            "Path From Project Root",
            "",
            FileAction::CopyRelativePath,
            true,
        );
    });
    let paste_hint = match &state.file_clipboard {
        Some(c) if c.cut => "Ctrl+V (move)",
        _ => "Ctrl+V",
    };
    item(
        ui,
        "Paste",
        paste_hint,
        FileAction::Paste,
        state.file_clipboard.is_some(),
    );
    ui.separator();
    item(ui, "Rename…", "Shift+F6", FileAction::Rename, editable);
    item(ui, "Delete…", "Delete", FileAction::Delete, editable);
    ui.separator();
    ui.menu_button("Open In", |ui| {
        ui.set_min_width(180.0);
        item(ui, "Files", "", FileAction::RevealInFiles, true);
        item(ui, "Terminal", "", FileAction::OpenInTerminal, true);
        // Live Server: an HTML page (or a folder) served with reload on save.
        let live_target = selected
            .filter(|_| !root && crate::actions::live_edit_available())
            .filter(|n| {
                n.kind == daedalus_core::project::NodeKind::Dir
                    || n.path
                        .as_ref()
                        .and_then(|p| p.extension())
                        .is_some_and(|e| {
                            matches!(
                                e.to_string_lossy().to_ascii_lowercase().as_str(),
                                "html" | "htm" | "xhtml"
                            )
                        })
            })
            .and_then(|n| n.path.clone());
        if let Some(path) = live_target
            && ui.button("Browser (Live Server)").clicked()
        {
            pick = Some(Command::LiveEdit(Some(path)));
            ui.close();
        }
    });
    ui.separator();
    item(ui, "Reload from Disk", "", FileAction::Reload, true);
    if let Some(c) = pick {
        bus.push(c);
    }
}

fn tree_row(ui: &mut Ui, state: &AppState, bus: &mut CommandBus, id: usize, depth: usize) {
    let node = state.tree.node(id);
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(width, TREE_ROW_H), Sense::click());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let p = ui.painter();
    let row = rect.shrink2(vec2(6.0, 0.0));
    let selected = state.selected_node == Some(id);
    if selected {
        p.rect_filled(row, 3.0, theme::selection());
    } else if resp.hovered() {
        p.rect_filled(row, 3.0, theme::hover());
    }

    let x = row.left() + 6.0 + depth as f32 * 16.0;
    let cy = rect.center().y;
    let expandable = state.tree.is_expandable(id);
    let chevron = Rect::from_center_size(pos2(x + 6.0, cy), vec2(12.0, 12.0));
    if expandable {
        let icon = if node.expanded {
            Icon::ChevronDown
        } else {
            Icon::ChevronRight
        };
        icons::paint(p, chevron, icon, theme::text_secondary());
    }
    let text_x = x + 16.0;
    let color = if selected {
        theme::text_emphasis()
    } else {
        theme::text()
    };
    icons::paint_file(
        p,
        icons::icon_rect(pos2(text_x + 8.0, cy), 16.0),
        icons::for_node(&node.name, node.kind, node.expanded),
        theme::icon(),
    );
    let name_rect = p.text(
        pos2(text_x + 22.0, cy),
        Align2::LEFT_CENTER,
        &node.name,
        theme::ui_font(13.0),
        color,
    );
    let mut after = name_rect.right() + 6.0;
    if let Some(badge) = node.vcs {
        let r = p.text(
            pos2(after, cy),
            Align2::LEFT_CENTER,
            badge.letter(),
            theme::ui_font(13.0),
            theme::success(),
        );
        after = r.right() + 6.0;
    }
    let mut elided_detail = None;
    if let Some(detail) = &node.detail {
        let room = row.right() - 6.0 - after;
        let shown = if room > 24.0 {
            widgets::elide(ui, detail, theme::ui_font(12.0), room)
        } else {
            String::new()
        };
        if shown != *detail {
            elided_detail = Some(detail.clone());
        }
        p.text(
            pos2(after, cy),
            Align2::LEFT_CENTER,
            shown,
            theme::ui_font(12.0),
            theme::text_dim(),
        );
    }

    let on_chevron = resp
        .interact_pointer_pos()
        .is_some_and(|pos| pos.x < text_x);
    if resp.clicked() || resp.secondary_clicked() {
        ui.memory_mut(|m| m.request_focus(tree_focus_id()));
    }
    if resp.secondary_clicked() && !selected {
        bus.push(Command::SelectNode(id));
    }
    if node.path.is_some() {
        resp.context_menu(|ui| tree_menu(ui, state, bus, false));
    }
    if let Some(full) = elided_detail
        && resp.hovered()
    {
        resp.clone().on_hover_text(full);
    }
    if resp.double_clicked() {
        bus.push(Command::OpenNode(id));
    } else if resp.clicked() {
        if on_chevron && expandable {
            bus.push(Command::ToggleNode(id));
        } else {
            bus.push(Command::SelectNode(id));
        }
    }
}

// ---- bottom tool window -------------------------------------------------------

fn bottom_tool(ui: &mut Ui, state: &AppState, bus: &mut CommandBus, active: WindowId) {
    let (header, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER_H), Sense::hover());
    ui.painter().rect_filled(header, 0.0, theme::bg_bar());
    ui.painter().hline(
        header.x_range(),
        header.bottom() - 0.5,
        Stroke::new(1.0, theme::border()),
    );
    let mut hui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(header.shrink2(vec2(12.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    hui.spacing_mut().item_spacing.x = 14.0;
    let mut tabs = vec![
        WindowId::Run,
        WindowId::Problems,
        WindowId::Terminal,
        WindowId::Profiler,
    ];
    if !tabs.contains(&active) {
        tabs.push(active);
    }
    for w in tabs {
        if widgets::header_tab(&mut hui, w.title(), w == active).clicked() {
            bus.push(Command::ShowWindow(w));
        }
        if w == WindowId::Run && active == WindowId::Run {
            widgets::chip(&mut hui, &state.run.config_name);
        }
    }
    if active == WindowId::Terminal {
        hui.spacing_mut().item_spacing.x = 2.0;
        windows::terminal::header(&mut hui, state, bus);
    }
    if active == WindowId::Problems {
        hui.spacing_mut().item_spacing.x = 10.0;
        windows::problems::header(&mut hui, state, bus);
    }
    if active == WindowId::Usages {
        windows::usages::header(&mut hui, state);
    }
    hui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if widgets::icon_toggle(
            ui,
            Icon::Minimize,
            theme::text_secondary(),
            false,
            "Hide",
            vec2(22.0, 22.0),
        )
        .clicked()
        {
            bus.push(Command::CloseWindow(active));
        }
        let max_tip = if state.layout.bottom_maximized {
            "Restore (Ctrl+Shift+')"
        } else {
            "Maximize (Ctrl+Shift+')"
        };
        if widgets::icon_toggle(
            ui,
            Icon::Maximize,
            theme::text_secondary(),
            false,
            max_tip,
            vec2(22.0, 22.0),
        )
        .clicked()
        {
            bus.push(Command::ToggleMaximizeBottom);
        }
        ui.add_space(8.0);
        if active == WindowId::Problems {
            windows::problems::scope_picker(ui, state, bus);
        }
        if active == WindowId::Run {
            let running = state.run.status == RunStatus::Running;
            if running {
                if widgets::icon_toggle(
                    ui,
                    Icon::Stop,
                    theme::error(),
                    false,
                    "Stop (Ctrl+F2)",
                    vec2(22.0, 22.0),
                )
                .clicked()
                {
                    bus.push(Command::Stop);
                }
            } else if widgets::icon_toggle(
                ui,
                Icon::Play,
                theme::success(),
                false,
                "Rerun (Shift+F10)",
                vec2(22.0, 22.0),
            )
            .clicked()
            {
                bus.push(Command::Run);
            }
            if !state.run.console.is_empty()
                && widgets::icon_toggle(
                    ui,
                    Icon::Copy,
                    theme::text_secondary(),
                    false,
                    "Copy Output",
                    vec2(22.0, 22.0),
                )
                .clicked()
            {
                ui.ctx()
                    .copy_text(console_text(&state.run.console, |_| true));
            }
            ui.add_space(8.0);
            run_status(ui, &state.run.status);
        }
    });

    match active {
        WindowId::Run => run_console(ui, state, bus),
        WindowId::Terminal => windows::terminal::body(ui, state, bus),
        WindowId::Problems => windows::problems::body(ui, state, bus),
        WindowId::Usages => windows::usages::body(ui, state, bus),
        WindowId::Profiler => windows::profiler::body(ui, state, bus),
        WindowId::Debugger => windows::debugger::body(ui, state, bus),
        _ => {}
    }
}

fn run_status(ui: &mut Ui, status: &RunStatus) {
    let (text, color) = match status {
        RunStatus::Idle => return,
        RunStatus::Running => ("● Running…".to_owned(), theme::info()),
        RunStatus::Finished { secs, success } => (
            format!("● Finished in {secs:.1} s"),
            if *success {
                theme::success()
            } else {
                theme::error()
            },
        ),
    };
    widgets::text(ui, text, theme::ui_font(12.0), color);
}

/// Height of the input row under the Run console.
const RUN_INPUT_H: f32 = 34.0;

/// Key under which the focused Run console input box records its id (the
/// console shows in the Run window and in the Cargo/Gradle/Maven windows).
fn run_input_focus_key() -> egui::Id {
    egui::Id::unique("run_console_input_focused")
}

/// A Run console input box has focus: the app lets Ctrl+keys through to it,
/// as for the terminal, so Ctrl+D ends input instead of opening Diff.
pub fn run_input_focused(ctx: &egui::Context) -> bool {
    let focused = ctx.memory(|m| m.focused());
    focused.is_some() && focused == ctx.data(|d| d.get_temp::<egui::Id>(run_input_focus_key()))
}

pub(crate) fn run_console(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    let lines = &state.run.console;
    let running = state.run.status == RunStatus::Running;
    if lines.is_empty() && !running {
        run_console_empty(ui);
        return;
    }
    let full = ui.available_rect_before_wrap();
    let input = running && state.run.accepts_input && full.height() > RUN_INPUT_H * 2.0;
    let (out_rect, in_rect) = if input {
        let (a, b) = full.split_top_bottom_at_y(full.bottom() - RUN_INPUT_H);
        (a, Some(b))
    } else {
        (full, None)
    };
    let mut oui = ui.new_child(egui::UiBuilder::new().max_rect(out_rect));
    oui.set_clip_rect(out_rect.intersect(ui.clip_rect()));
    let clicked = run_console_lines(&mut oui, lines);
    if let Some(r) = in_rect {
        let mut iui = ui.new_child(egui::UiBuilder::new().max_rect(r));
        iui.set_clip_rect(r.intersect(ui.clip_rect()));
        run_input_row(&mut iui, state, bus, clicked);
    }
    ui.allocate_rect(full, Sense::hover());
}

fn run_console_empty(ui: &mut Ui) {
    // Empty state: say what goes here and how to fill it.
    let rect = ui.available_rect_before_wrap();
    ui.allocate_rect(rect, Sense::hover());
    let p = ui.painter();
    if rect.height() > 110.0 {
        let c = rect.center() - vec2(0.0, 44.0);
        p.circle_filled(c, 20.0, theme::accent_tint(22));
        icons::paint(
            p,
            icons::icon_rect(c, 18.0),
            Icon::Play,
            theme::accent_tint(200),
        );
    }
    p.text(
        rect.center() - vec2(0.0, 10.0),
        Align2::CENTER_CENTER,
        "Nothing has run yet",
        theme::semibold(13.0),
        theme::text_secondary(),
    );
    p.text(
        rect.center() + vec2(0.0, 10.0),
        Align2::CENTER_CENTER,
        "Press Shift+F10 or the Run button in the toolbar. Output appears here; type input below it.",
        theme::ui_font(12.0),
        theme::syntax::comment(),
    );
}

fn console_color(kind: ConsoleKind) -> egui::Color32 {
    match kind {
        ConsoleKind::Normal => theme::text(),
        ConsoleKind::Dim => theme::syntax::comment(),
        ConsoleKind::Success => theme::success(),
        ConsoleKind::Warning => theme::warning(),
        ConsoleKind::Error => theme::error(),
        ConsoleKind::Info => theme::info(),
        ConsoleKind::Input => theme::accent(),
    }
}

/// The console lines matching `keep`, one per row.
fn console_text(lines: &[ConsoleLine], keep: impl Fn(&ConsoleLine) -> bool) -> String {
    let mut out = String::new();
    for line in lines.iter().filter(|l| keep(l)) {
        out.push_str(&line.text);
        out.push('\n');
    }
    out
}

/// Selected console lines (`anchor..=end`, either order), kept in egui
/// memory: selection is view state, not app state.
#[derive(Clone, Copy, Default)]
struct ConsoleSelection {
    anchor: Option<usize>,
    end: usize,
}

impl ConsoleSelection {
    fn range(self) -> Option<std::ops::RangeInclusive<usize>> {
        let a = self.anchor?;
        Some(a.min(self.end)..=a.max(self.end))
    }
}

/// The output lines; returns whether the area was clicked (focus the input).
/// Click selects a line, Shift+click extends, Ctrl+C copies the selection
/// (or everything); right-click offers Copy / Copy All / Copy Errors.
fn run_console_lines(ui: &mut Ui, lines: &[ConsoleLine]) -> bool {
    let font = theme::mono(theme::CONSOLE_FONT_SIZE);
    let area = ui.interact(
        ui.max_rect(),
        ui.scope_id().with("run_console_area"),
        Sense::click(),
    );
    let sel_id = ui.scope_id().with("run_console_selection");
    let mut sel: ConsoleSelection = ui.data(|d| d.get_temp(sel_id)).unwrap_or_default();
    if sel.anchor.is_some_and(|a| a >= lines.len()) || sel.end >= lines.len() {
        sel = ConsoleSelection::default();
    }
    let mut copy: Option<String> = None;
    let mut line_clicked = false;
    // Rows as wide as their text (monospace), so the horizontal scroll reaches
    // the end of a long line (a PATH in an error) instead of cutting it off.
    let char_w = ui.fonts_mut(|f| f.glyph_width(&font, 'M'));
    Frame::new()
        .inner_margin(Margin::symmetric(14, 8))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::both()
                .id_salt("run_console_scroll")
                .auto_shrink(false)
                .stick_to_bottom(true)
                .show_rows(ui, theme::CONSOLE_LINE_HEIGHT, lines.len(), |ui, range| {
                    for (i, line) in lines[range.clone()].iter().enumerate() {
                        let i = range.start + i;
                        let color = console_color(line.kind);
                        let text_w = line.text.chars().count() as f32 * char_w + 8.0;
                        let (rect, resp) = ui.allocate_exact_size(
                            vec2(ui.available_width().max(text_w), theme::CONSOLE_LINE_HEIGHT),
                            Sense::click(),
                        );
                        if resp.clicked() {
                            line_clicked = true;
                            if ui.input(|i| i.modifiers.shift) && sel.anchor.is_some() {
                                sel.end = i;
                            } else {
                                sel = ConsoleSelection {
                                    anchor: Some(i),
                                    end: i,
                                };
                            }
                        }
                        if resp.secondary_clicked() && !sel.range().is_some_and(|r| r.contains(&i))
                        {
                            sel = ConsoleSelection {
                                anchor: Some(i),
                                end: i,
                            };
                        }
                        resp.context_menu(|ui| {
                            if ui.button("Copy").clicked() {
                                let r = sel.range().unwrap_or(i..=i);
                                copy = Some(console_text(&lines[r], |_| true));
                                ui.close();
                            }
                            if ui.button("Copy All").clicked() {
                                copy = Some(console_text(lines, |_| true));
                                ui.close();
                            }
                            let errors = lines.iter().any(|l| l.kind == ConsoleKind::Error);
                            if ui.add_enabled(errors, Button::new("Copy Errors")).clicked() {
                                copy = Some(console_text(lines, |l| l.kind == ConsoleKind::Error));
                                ui.close();
                            }
                        });
                        let p = ui.painter();
                        if sel.range().is_some_and(|r| r.contains(&i)) {
                            p.rect_filled(rect.expand2(vec2(14.0, 0.0)), 0.0, theme::selection());
                        }
                        let pos = pos2(rect.left(), rect.center().y);
                        match line.input_from.filter(|&i| line.text.is_char_boundary(i)) {
                            // Prompt in the line's colour, the echoed answer as input.
                            Some(i) => {
                                let (head, tail) = line.text.split_at(i);
                                let r = p.text(pos, Align2::LEFT_CENTER, head, font.clone(), color);
                                p.text(
                                    pos2(r.right(), pos.y),
                                    Align2::LEFT_CENTER,
                                    tail,
                                    font.clone(),
                                    console_color(ConsoleKind::Input),
                                );
                            }
                            None => {
                                p.text(pos, Align2::LEFT_CENTER, &line.text, font.clone(), color);
                            }
                        }
                    }
                });
        });
    // Ctrl+C over the console (no text box focused): the selection, or all.
    let hovered = ui.rect_contains_pointer(ui.max_rect());
    if hovered
        && ui.memory(|m| m.focused().is_none())
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::C))
    {
        let r = sel.range().unwrap_or(0..=lines.len().saturating_sub(1));
        copy = Some(console_text(lines.get(r).unwrap_or_default(), |_| true));
    }
    if area.clicked() && !line_clicked {
        sel = ConsoleSelection::default();
    }
    if let Some(text) = copy {
        ui.ctx().copy_text(text);
    }
    ui.data_mut(|d| d.insert_temp(sel_id, sel));
    area.clicked() || line_clicked
}

/// `›` input box: Enter sends a line, Ctrl+D ends input, ↑/↓ recall.
fn run_input_row(ui: &mut Ui, state: &AppState, bus: &mut CommandBus, focus: bool) {
    let r = ui.max_rect();
    let p = ui.painter();
    p.rect_filled(r, 0.0, theme::bg_bar());
    p.hline(
        r.x_range(),
        r.top() + 0.5,
        Stroke::new(1.0, theme::border()),
    );
    let draft_id = egui::Id::unique("run_console_draft");
    let hist_id = egui::Id::unique("run_console_history_pos");
    let mut draft: String = ui.data(|d| d.get_temp(draft_id)).unwrap_or_default();
    let history = &state.run.input_history;
    let id = ui.scope_id().with("run_console_input");
    let focused = ui.memory(|m| m.focused() == Some(id));
    // Keys the text box does not handle itself, read before it consumes them.
    let (enter, eof, up, down) = if focused {
        ui.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::D),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
            )
        })
    } else {
        (false, false, false, false)
    };
    if up || down {
        let pos: usize = ui.data(|d| d.get_temp(hist_id)).unwrap_or(history.len());
        let pos = if up {
            pos.saturating_sub(1)
        } else {
            (pos + 1).min(history.len())
        };
        draft = history.get(pos).cloned().unwrap_or_default();
        ui.data_mut(|d| d.insert_temp(hist_id, pos));
    }
    let row = r.shrink2(vec2(10.0, 5.0));
    let mut cui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(row)
            .layout(Layout::left_to_right(Align::Center)),
    );
    widgets::text(&mut cui, "›", theme::mono(14.0), theme::accent());
    cui.add_space(6.0);
    let hint = if state.run.terminal {
        "Input for the program · Enter sends · Ctrl+D ends input · ↑ previous"
    } else {
        "Input for the program (stdin) · Enter sends · Ctrl+D ends input · ↑ previous"
    };
    let edit = egui::TextEdit::singleline(&mut draft)
        .id(id)
        .font(theme::mono(theme::CONSOLE_FONT_SIZE))
        .text_color(theme::text_emphasis())
        .hint_text(RichText::new(hint).color(theme::text_dim()))
        .frame(Frame::NONE)
        .desired_width(f32::INFINITY);
    let resp = cui.add(edit);
    if focus && !resp.has_focus() {
        resp.request_focus();
    }
    if resp.has_focus() {
        ui.data_mut(|d| d.insert_temp(run_input_focus_key(), id));
    }
    if enter {
        bus.push(Command::RunInput(std::mem::take(&mut draft)));
        ui.data_mut(|d| d.remove::<usize>(hist_id));
        resp.request_focus();
    }
    if eof {
        bus.push(Command::RunInputEof);
    }
    ui.data_mut(|d| d.insert_temp(draft_id, draft));
}

// ---- status bar ---------------------------------------------------------------

fn status_bar(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        let small = theme::ui_font(12.0);
        // Right-hand items first: the left-hand texts get only the space
        // left over and end in "…" instead of running under them.
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let s = &state.status;
            let mem = if s.memory_used_mb == 0 {
                String::new()
            } else if s.memory_total_mb > 0 {
                format!("{} MB of {} MB", s.memory_used_mb, s.memory_total_mb)
            } else {
                format!("{} MB", s.memory_used_mb)
            };
            widgets::text(ui, mem, small.clone(), theme::text_secondary());
            let current = state.active_tab().and_then(|t| t.path.as_deref());
            let (e, w, _) = state.problems.counts(current);
            if e + w > 0 {
                let label = format!("● {e}  ▲ {w}");
                let color = if e > 0 {
                    theme::error()
                } else {
                    theme::warning()
                };
                if ui
                    .add(
                        egui::Label::new(
                            egui::RichText::new(label).font(small.clone()).color(color),
                        )
                        .sense(Sense::click()),
                    )
                    .on_hover_text("Problems in this file (Alt+6)")
                    .clicked()
                {
                    bus.push(Command::ShowWindow(WindowId::Problems));
                }
            }
            if let Some(tab) = state.active_tab() {
                let pos = tab.buffer.cursor_line_col();
                widgets::text(
                    ui,
                    tab.language.display_name(),
                    small.clone(),
                    theme::accent(),
                );
                widgets::text(
                    ui,
                    state.config.editor.indent_label(),
                    small.clone(),
                    theme::text_secondary(),
                );
                widgets::text(ui, "UTF-8", small.clone(), theme::text_secondary());
                widgets::text(
                    ui,
                    tab.buffer.line_ending().label(),
                    small.clone(),
                    theme::text_secondary(),
                );
                widgets::text(
                    ui,
                    format!("{}:{}", pos.line + 1, pos.col + 1),
                    small.clone(),
                    theme::text_secondary(),
                );
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if !state.status.branch.is_empty() {
                    status_text(
                        ui,
                        &state.status.branch,
                        small.clone(),
                        theme::text_emphasis(),
                    );
                }
                if !state.status.activity.is_empty() {
                    let (mark, color) = if state.status.error {
                        ("⚠", theme::error())
                    } else {
                        ("✓", theme::text_secondary())
                    };
                    let r = status_text(
                        ui,
                        format!("{mark} {}", state.status.activity),
                        small.clone(),
                        color,
                    )
                    .interact(Sense::click());
                    // The message is cut with "…": hover shows all of it,
                    // a click (or the menu) copies it.
                    let r = r.on_hover_text(format!("{}\n\nClick to copy", state.status.activity));
                    if r.clicked() {
                        ui.ctx().copy_text(state.status.activity.clone());
                    }
                    r.context_menu(|ui| {
                        if ui.button("Copy Message").clicked() {
                            ui.ctx().copy_text(state.status.activity.clone());
                            ui.close();
                        }
                    });
                }
                if let Some(url) = &state.live_url {
                    let r = status_text(ui, "● Live", small.clone(), theme::success())
                        .interact(Sense::click())
                        .on_hover_text(format!(
                            "Live Edit at {url}\nClick to open, right-click for more"
                        ));
                    if r.clicked() {
                        bus.push(Command::OpenExternally(url.into()));
                    }
                    r.context_menu(|ui| {
                        if ui.button("Open in Browser").clicked() {
                            bus.push(Command::OpenExternally(url.into()));
                            ui.close();
                        }
                        if ui.button("Copy URL").clicked() {
                            ui.ctx().copy_text(url.clone());
                            ui.close();
                        }
                        if ui.button("Stop Live Edit").clicked() {
                            bus.push(Command::StopLive);
                            ui.close();
                        }
                    });
                }
                if !state.lsp_status.is_empty() {
                    let r = status_text(ui, &state.lsp_status, small.clone(), theme::text_dim());
                    if !state.servers.is_empty() {
                        r.on_hover_ui(|ui| {
                            widgets::text(
                                ui,
                                "Language servers",
                                theme::ui_font(12.0),
                                theme::text_secondary(),
                            );
                            for (lang, info) in &state.servers {
                                widgets::text(
                                    ui,
                                    info.summary(*lang),
                                    theme::ui_font(12.0),
                                    theme::text(),
                                );
                            }
                        });
                    }
                }
            });
        });
    });
}

/// Status-bar text on the left: cut with "…" when the bar is narrow.
fn status_text(
    ui: &mut Ui,
    s: impl Into<String>,
    font: egui::FontId,
    color: egui::Color32,
) -> egui::Response {
    ui.add(
        egui::Label::new(RichText::new(s.into()).font(font).color(color))
            .selectable(false)
            .truncate(),
    )
}
