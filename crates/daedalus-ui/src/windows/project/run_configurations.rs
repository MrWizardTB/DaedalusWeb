//! Run/Debug Configurations: grouped list with + − ↑ ↓, the selected
//! configuration's form and a live command-line preview (RunConfigurations
//! artboard). Edits go to `AppState::run_dialog`; Apply / OK write
//! `.daedalus/run.toml`.

use daedalus_core::run::{BeforeLaunch, MACROS, RunConfig, RunKind};
use daedalus_core::state::RunDialog;
use daedalus_core::{AppState, Command, CommandBus, RunConfigAction, WindowId};
use egui::{Align, Align2, Layout, Rect, ScrollArea, Sense, Stroke, Ui, pos2, vec2};

use crate::theme;
use crate::widgets::{self, ButtonKind};
use crate::windows::modal;

const LIST_W: f32 = 250.0;

pub fn show(ctx: &egui::Context, state: &AppState, bus: &mut CommandBus) {
    let Some(d) = &state.run_dialog else {
        return;
    };
    let mut cmds = Vec::new();
    let r = modal::show_bare(
        ctx,
        "run_configurations",
        "Run/Debug Configurations",
        vec2(960.0, 600.0),
        42.0,
        |ui| {
            let full = ui.max_rect();
            let list = Rect::from_min_size(full.min, vec2(LIST_W, full.height()));
            ui.painter().vline(
                list.right() + 0.5,
                list.y_range(),
                Stroke::new(1.0, theme::border()),
            );
            let mut lui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(list.shrink(10.0))
                    .layout(Layout::top_down(Align::Min)),
            );
            list_column(&mut lui, d, &mut cmds);

            let content = Rect::from_min_max(pos2(list.right() + 1.0, full.top()), full.max)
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
            match (&state.project.root, d.current()) {
                (None, _) => empty(&mut bui, "Open a project to configure how it runs."),
                (_, None) => empty(&mut bui, "No configurations. Click + to add one."),
                (Some(root), Some(cfg)) => {
                    ScrollArea::vertical()
                        .id_salt("rc_form")
                        .auto_shrink(false)
                        .show(&mut bui, |ui| form(ui, state, root, cfg, &mut cmds));
                }
            }
            let mut fui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(footer)
                    .layout(Layout::right_to_left(Align::Center)),
            );
            fui.spacing_mut().item_spacing.x = 8.0;
            if widgets::button(&mut fui, ButtonKind::Primary, "OK").clicked() {
                cmds.push(Command::RunConfigs(RunConfigAction::Ok));
            }
            let changed = d.configs != state.run.configs || d.selected != state.run.selected;
            fui.add_enabled_ui(changed && state.project.root.is_some(), |ui| {
                if widgets::button(ui, ButtonKind::Accent, "Apply").clicked() {
                    cmds.push(Command::RunConfigs(RunConfigAction::Apply));
                }
            });
            if widgets::button(&mut fui, ButtonKind::Secondary, "Cancel").clicked() {
                cmds.push(Command::CloseWindow(WindowId::RunConfigurations));
            }
            if state.status.error && !state.status.activity.is_empty() {
                fui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&state.status.activity)
                                .font(theme::ui_font(12.0))
                                .color(theme::error()),
                        )
                        .truncate(),
                    );
                });
            }
        },
    );
    if r.dismissed {
        cmds.push(Command::CloseWindow(WindowId::RunConfigurations));
    }
    for c in cmds {
        bus.push(c);
    }
}

fn empty(ui: &mut Ui, msg: &str) {
    let r = ui.max_rect();
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        msg,
        theme::ui_font(13.0),
        theme::text_secondary(),
    );
}

fn tool(ui: &mut Ui, glyph: &str, tip: &str, enabled: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(24.0, 22.0), Sense::click());
    let resp = resp.on_hover_text(tip);
    if enabled && resp.hovered() {
        ui.painter().rect_filled(rect, 4.0, theme::bg_button());
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        glyph,
        theme::ui_font(14.0),
        if enabled {
            theme::text_emphasis()
        } else {
            theme::text_dim()
        },
    );
    enabled && resp.clicked()
}

fn list_column(ui: &mut Ui, d: &RunDialog, cmds: &mut Vec<Command>) {
    let has = d.current().is_some();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let add = ui.menu_button(
            egui::RichText::new("+")
                .font(theme::ui_font(14.0))
                .color(theme::text_emphasis()),
            |ui| {
                ui.set_min_width(180.0);
                widgets::text(
                    ui,
                    "Add New Configuration",
                    theme::ui_font(12.0),
                    theme::text_secondary(),
                );
                for k in RunKind::offered() {
                    if ui.button(k.title()).clicked() {
                        cmds.push(Command::RunConfigs(RunConfigAction::Add(k)));
                        ui.close();
                    }
                }
            },
        );
        add.response.on_hover_text("Add configuration");
        if tool(ui, "−", "Remove", has) {
            cmds.push(Command::RunConfigs(RunConfigAction::Remove));
        }
        if tool(ui, "⧉", "Duplicate", has) {
            cmds.push(Command::RunConfigs(RunConfigAction::Duplicate));
        }
        if tool(ui, "↑", "Move up", has) {
            cmds.push(Command::RunConfigs(RunConfigAction::MoveUp));
        }
        if tool(ui, "↓", "Move down", has) {
            cmds.push(Command::RunConfigs(RunConfigAction::MoveDown));
        }
    });
    ui.add_space(8.0);
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for kind in RunKind::ALL {
            let items: Vec<(usize, &RunConfig)> = d
                .configs
                .iter()
                .enumerate()
                .filter(|(_, c)| c.kind == kind)
                .collect();
            if items.is_empty() {
                continue;
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                widgets::text(
                    ui,
                    kind.title(),
                    theme::ui_font(12.0),
                    theme::text_secondary(),
                );
            });
            for (i, c) in items {
                let label = if c.name.trim().is_empty() {
                    "(unnamed)"
                } else {
                    &c.name
                };
                let resp = widgets::nav_item(ui, label, i == d.selected, false);
                let resp = match c.validate() {
                    Some(e) => {
                        ui.painter().circle_filled(
                            pos2(resp.rect.right() - 10.0, resp.rect.center().y),
                            3.0,
                            theme::error(),
                        );
                        resp.on_hover_text(e)
                    }
                    None => resp,
                };
                if resp.clicked() {
                    cmds.push(Command::RunConfigs(RunConfigAction::Select(i)));
                }
            }
        }
    });
}

fn form(
    ui: &mut Ui,
    state: &AppState,
    root: &std::path::Path,
    cfg: &RunConfig,
    cmds: &mut Vec<Command>,
) {
    let mut new = cfg.clone();
    let full = ui.available_width();
    let gap = 16.0;
    let half = (full - gap) / 2.0;
    ui.spacing_mut().item_spacing = vec2(gap, 14.0);
    let name_err = cfg.name.trim().is_empty().then_some("Required");
    ui.horizontal_top(|ui| {
        if let Some(v) = widgets::labelled_input(ui, "Name", &cfg.name, half, name_err, false) {
            new.name = v;
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            widgets::field_label(ui, "Type");
            let kinds: Vec<RunKind> = RunKind::offered().collect();
            let opts: Vec<(&str, bool)> =
                kinds.iter().map(|k| (k.title(), *k == cfg.kind)).collect();
            if let Some(i) = widgets::dropdown(ui, "rc_kind", cfg.kind.title(), half - 24.0, &opts)
            {
                let kind = kinds[i];
                if cfg.command.trim() == cfg.kind.default_command() {
                    new.command = kind.default_command().into();
                }
                new.kind = kind;
            }
        });
    });
    ui.horizontal_top(|ui| {
        if let Some(v) =
            widgets::labelled_input(ui, cfg.kind.command_label(), &cfg.command, half, None, true)
        {
            new.command = v;
        }
        if let Some(v) =
            widgets::labelled_input(ui, "Program arguments", &cfg.program_args, half, None, true)
        {
            new.program_args = v;
        }
    });
    ui.horizontal_top(|ui| {
        if let Some(v) =
            widgets::labelled_input(ui, "Working directory", &cfg.working_dir, half, None, true)
        {
            new.working_dir = v;
        }
        if let Some(v) = widgets::labelled_input(
            ui,
            "Environment variables (KEY=value; …)",
            &cfg.env,
            half,
            None,
            true,
        ) {
            new.env = v;
        }
    });
    ui.horizontal_top(|ui| {
        if let Some(v) = widgets::labelled_input(
            ui,
            "Redirect input from (file; empty = type in the console)",
            &cfg.redirect_input,
            half,
            None,
            true,
        ) {
            new.redirect_input = v;
        }
        if let Some(v) = widgets::labelled_input(
            ui,
            "Environment file (.env; Environment variables win)",
            &cfg.env_file,
            half,
            None,
            true,
        ) {
            new.env_file = v;
        }
    });
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 9.0;
        if widgets::checkbox(
            ui,
            cfg.emulate_terminal,
            "Emulate terminal in the output console (prompts show at once; stdout and stderr merge)",
        )
        .clicked()
        {
            new.emulate_terminal = !cfg.emulate_terminal;
        }
        if widgets::checkbox(ui, cfg.save_before_launch, "Save all files before launch").clicked() {
            new.save_before_launch = !cfg.save_before_launch;
        }
        if widgets::checkbox(
            ui,
            cfg.activate_tool_window,
            "Activate tool window on start",
        )
        .clicked()
        {
            new.activate_tool_window = !cfg.activate_tool_window;
        }
        if widgets::checkbox(
            ui,
            cfg.restart_if_running,
            "Single instance only (restart if already running)",
        )
        .clicked()
        {
            new.restart_if_running = !cfg.restart_if_running;
        }
    });

    // What Run will actually start, with the current Settings applied.
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        widgets::field_label(ui, "Command line");
        let (text, color) = match cfg
            .validate()
            .map(Err)
            .unwrap_or_else(|| cfg.launch_with(root, &state.config, &state.launch_macros()))
        {
            Ok(l) => (
                format!(
                    "{}  $ {}",
                    daedalus_core::project::tilde(&l.cwd),
                    l.command_line()
                ),
                theme::text(),
            ),
            Err(e) => (e, theme::error()),
        };
        widgets::card(ui, egui::Margin::symmetric(10, 8), |ui| {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(text)
                        .font(theme::mono(12.0))
                        .color(color),
                )
                .wrap(),
            );
        });
    });
    let macros: Vec<String> = MACROS
        .iter()
        .map(|(m, what)| format!("{m}  {what}"))
        .collect();
    widgets::text(
        ui,
        "Macros such as $FILE$ or $PROJECT_DIR$ work in every field above (hover for the list).",
        theme::ui_font(12.0),
        theme::text_secondary(),
    )
    .on_hover_text(macros.join("\n"));
    before_launch(ui, state, cfg, &mut new, full);
    if new != *cfg {
        cmds.push(Command::RunConfigs(RunConfigAction::Update(new)));
    }
}

/// Before launch: steps run in the Run console before the program starts
/// (Run and Debug), in order; a failing step cancels the launch.
fn before_launch(ui: &mut Ui, state: &AppState, cfg: &RunConfig, new: &mut RunConfig, width: f32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.horizontal(|ui| {
            widgets::field_label(ui, "Before launch");
            // Other configurations of the project (not this one: no loops).
            let others: Vec<&str> = state
                .run_dialog
                .as_ref()
                .map(|d| {
                    d.configs
                        .iter()
                        .map(|c| c.name.as_str())
                        .filter(|n| *n != cfg.name && !n.trim().is_empty())
                        .collect()
                })
                .unwrap_or_default();
            let mut opts: Vec<String> = vec!["Build Project".into(), "Run command…".into()];
            opts.extend(others.iter().map(|n| format!("Run “{n}”")));
            let refs: Vec<(&str, bool)> = opts.iter().map(|o| (o.as_str(), false)).collect();
            if let Some(i) = widgets::dropdown(ui, "rc_before_add", "+ Add step", 140.0, &refs) {
                new.before_launch.push(match i {
                    0 => BeforeLaunch::Build,
                    1 => BeforeLaunch::Command(String::new()),
                    n => BeforeLaunch::RunConfig(others[n - 2].to_owned()),
                });
            }
        });
        if cfg.before_launch.is_empty() {
            widgets::text(
                ui,
                "None: the configuration starts at once.",
                theme::ui_font(12.0),
                theme::text_secondary(),
            );
        }
        let last = cfg.before_launch.len().saturating_sub(1);
        for (i, step) in cfg.before_launch.iter().enumerate() {
            ui.push_id(("rc_before", i), |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    widgets::text(
                        ui,
                        format!("{}.", i + 1),
                        theme::ui_font(12.0),
                        theme::text_secondary(),
                    );
                    match step {
                        BeforeLaunch::Command(c) => {
                            if let Some(v) =
                                widgets::labelled_input(ui, "Command", c, width - 140.0, None, true)
                            {
                                new.before_launch[i] = BeforeLaunch::Command(v);
                            }
                        }
                        other => {
                            widgets::text(ui, other.label(), theme::ui_font(13.0), theme::text());
                        }
                    }
                    if tool(ui, "↑", "Move up", i > 0) && i > 0 {
                        new.before_launch.swap(i, i - 1);
                    }
                    if tool(ui, "↓", "Move down", i < last) && i < last {
                        new.before_launch.swap(i, i + 1);
                    }
                    if tool(ui, "×", "Remove step", true) {
                        new.before_launch.remove(i);
                    }
                })
            });
        }
    });
}
