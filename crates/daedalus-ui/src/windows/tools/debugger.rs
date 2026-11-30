//! Debug tool window (Debugger artboard): toolbar (resume, pause, step
//! over / into / out, stop) with the pause location; Frames and
//! Breakpoints; Variables and Watches; Console with "Evaluate expression".

use daedalus_core::debug_state::{DebugSession, DebugStatus};
use daedalus_core::{AppState, Command, CommandBus, DebugAction};
use egui::{Align2, Rect, RichText, ScrollArea, Sense, Stroke, Ui, pos2, vec2};

use crate::theme;
use crate::widgets;

const BAR_H: f32 = 36.0;
const ROW_H: f32 = 22.0;

fn act(bus: &mut CommandBus, a: DebugAction) {
    bus.push(Command::Debug(a));
}

pub fn body(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    let full = ui.available_rect_before_wrap();
    let bar = Rect::from_min_size(full.min, vec2(full.width(), BAR_H));
    toolbar(ui, bar, state, bus);
    let rest = Rect::from_min_max(pos2(full.left(), bar.bottom()), full.max);
    let w = rest.width();
    let c1 = Rect::from_min_size(rest.min, vec2(w * 0.3, rest.height()));
    let c2 = Rect::from_min_size(pos2(c1.right(), rest.top()), vec2(w * 0.35, rest.height()));
    let c3 = Rect::from_min_max(pos2(c2.right(), rest.top()), rest.max);
    for c in [c1, c2] {
        ui.painter().vline(
            c.right() + 0.5,
            c.y_range(),
            Stroke::new(1.0, theme::border()),
        );
    }
    let session = state.debug.session.as_ref();
    let (mut a, mut b) = split(ui, c1);
    frames(&mut a, session, bus);
    breakpoints(&mut b, state, bus);
    let (mut a, mut b) = split(ui, c2);
    variables(&mut a, session, bus);
    watches(&mut b, state, bus);
    let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(c3.shrink2(vec2(0.0, 1.0))));
    cui.set_clip_rect(c3);
    console(&mut cui, session, bus);
    ui.allocate_rect(full, Sense::hover());
}

/// Two stacked sections of a column.
fn split(ui: &mut Ui, r: Rect) -> (Ui, Ui) {
    let mid = r.top() + r.height() * 0.5;
    ui.painter()
        .hline(r.x_range(), mid + 0.5, Stroke::new(1.0, theme::border()));
    let a = Rect::from_min_max(r.min, pos2(r.right(), mid));
    let b = Rect::from_min_max(pos2(r.left(), mid + 1.0), r.max);
    let mut top = ui.new_child(egui::UiBuilder::new().max_rect(a));
    top.set_clip_rect(a);
    let mut bottom = ui.new_child(egui::UiBuilder::new().max_rect(b));
    bottom.set_clip_rect(b);
    (top, bottom)
}

fn header(ui: &mut Ui, text: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
    ui.painter().text(
        pos2(r.left() + 10.0, r.center().y),
        Align2::LEFT_CENTER,
        text,
        theme::ui_font(12.0),
        theme::text_secondary(),
    );
}

fn tool(ui: &mut Ui, glyph: &str, tip: &str, enabled: bool, color: egui::Color32) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(26.0, 24.0), Sense::click());
    let resp = resp.on_hover_text(tip);
    if enabled && resp.hovered() {
        ui.painter().rect_filled(r, 4.0, theme::bg_button());
    }
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        glyph,
        theme::ui_font(14.0),
        if enabled { color } else { theme::text_dim() },
    );
    enabled && resp.clicked()
}

fn toolbar(ui: &mut Ui, bar: Rect, state: &AppState, bus: &mut CommandBus) {
    ui.painter().hline(
        bar.x_range(),
        bar.bottom() - 0.5,
        Stroke::new(1.0, theme::border()),
    );
    let mut t = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(bar.shrink2(vec2(12.0, 0.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    t.spacing_mut().item_spacing.x = 4.0;
    widgets::text(&mut t, "Debug", theme::semibold(13.0), theme::accent());
    t.add_space(8.0);
    let s = state.debug.session.as_ref();
    let name = s
        .map(|s| s.name.as_str())
        .unwrap_or_else(|| state.run.config_name.as_str());
    if !name.is_empty() {
        widgets::chip(&mut t, name);
    }
    t.add_space(8.0);
    let paused = s.is_some_and(DebugSession::paused);
    let live = s.is_some_and(|s| {
        matches!(
            s.status,
            DebugStatus::Running
                | DebugStatus::Paused { .. }
                | DebugStatus::Starting
                | DebugStatus::Building
        )
    });
    let running = s.is_some_and(|s| s.status == DebugStatus::Running);
    let resume_tip = if live {
        "Resume (F9)"
    } else {
        "Debug (Shift+F9)"
    };
    if tool(&mut t, "▶", resume_tip, paused || !live, theme::success()) {
        act(bus, DebugAction::Continue);
    }
    if tool(&mut t, "❚❚", "Pause", running, theme::text_emphasis()) {
        act(bus, DebugAction::Pause);
    }
    if tool(&mut t, "↷", "Step Over (F8)", paused, theme::info()) {
        act(bus, DebugAction::StepOver);
    }
    if tool(&mut t, "↧", "Step Into (F7)", paused, theme::info()) {
        act(bus, DebugAction::StepInto);
    }
    if tool(&mut t, "↥", "Step Out (Shift+F8)", paused, theme::info()) {
        act(bus, DebugAction::StepOut);
    }
    if tool(&mut t, "■", "Stop", live, theme::error()) {
        act(bus, DebugAction::Stop);
    }
    t.add_space(12.0);
    let status = match s.map(|s| (&s.status, s)) {
        None => "Not debugging · Shift+F9 starts the selected configuration".to_owned(),
        Some((DebugStatus::Building, _)) => "Building…".into(),
        Some((DebugStatus::Starting, s)) => format!("Starting {}…", s.adapter.name()),
        Some((DebugStatus::Running, _)) => "Running".into(),
        Some((DebugStatus::Paused { reason }, s)) => match s.location() {
            Some((p, l)) => format!(
                "Paused at {}:{l} ({reason})",
                p.file_name().unwrap_or_default().to_string_lossy()
            ),
            None => format!("Paused ({reason})"),
        },
        Some((DebugStatus::Ended(why), _)) => why.clone(),
    };
    if matches!(
        s.map(|s| &s.status),
        Some(DebugStatus::Building | DebugStatus::Starting)
    ) {
        t.add(egui::Spinner::new().size(12.0));
    }
    widgets::text(
        &mut t,
        status,
        theme::ui_font(12.0),
        if paused {
            theme::text_emphasis()
        } else {
            theme::text_secondary()
        },
    );
}

fn frames(ui: &mut Ui, s: Option<&DebugSession>, bus: &mut CommandBus) {
    header(ui, "Frames");
    let Some(s) = s.filter(|s| !s.frames.is_empty()) else {
        dim(ui, "Frames appear when the program pauses.");
        return;
    };
    ScrollArea::vertical()
        .id_salt("dbg_frames")
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (i, f) in s.frames.iter().enumerate() {
                let (r, resp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
                if i == s.selected_frame {
                    ui.painter()
                        .rect_filled(r.shrink2(vec2(4.0, 0.0)), 3.0, theme::selection());
                } else if resp.hovered() {
                    ui.painter()
                        .rect_filled(r.shrink2(vec2(4.0, 0.0)), 3.0, theme::hover());
                }
                let file = f
                    .path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().into_owned());
                let text = match file {
                    Some(file) => format!("{}:{}, {file}", f.name, f.line),
                    None => f.name.clone(),
                };
                let text = widgets::elide(ui, &text, theme::mono(12.0), r.width() - 20.0);
                ui.painter().text(
                    pos2(r.left() + 10.0, r.center().y),
                    Align2::LEFT_CENTER,
                    text,
                    theme::mono(12.0),
                    theme::text_emphasis(),
                );
                if resp.clicked() {
                    act(bus, DebugAction::SelectFrame(i));
                }
            }
            for (_, name) in s.threads.iter().take(8) {
                ui.add_space(4.0);
                dim(ui, &format!("Thread [{name}]"));
            }
        });
}

fn breakpoints(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    header(ui, "Breakpoints");
    if state.debug.breakpoints.is_empty() {
        dim(ui, "Click the gutter (or Ctrl+F8) to add one.");
        return;
    }
    let root = state.project.root.clone().unwrap_or_default();
    ScrollArea::vertical()
        .id_salt("dbg_bps")
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (i, b) in state.debug.breakpoints.iter().enumerate() {
                let (r, resp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(r, 0.0, theme::hover());
                }
                let dot = pos2(r.left() + 16.0, r.center().y);
                let dot_r = ui
                    .interact(
                        Rect::from_center_size(dot, vec2(16.0, 16.0)),
                        resp.id.with("dot"),
                        Sense::click(),
                    )
                    .on_hover_text("Enable / disable");
                if b.enabled {
                    ui.painter().circle_filled(dot, 4.5, theme::error());
                } else {
                    ui.painter()
                        .circle_stroke(dot, 4.0, Stroke::new(1.5, theme::error()));
                }
                let rel = b.path.strip_prefix(&root).unwrap_or(&b.path);
                let name = rel.file_name().unwrap_or_default().to_string_lossy();
                let n = ui.painter().text(
                    pos2(r.left() + 30.0, r.center().y),
                    Align2::LEFT_CENTER,
                    format!("{name}:{}", b.line),
                    theme::mono(12.0),
                    if b.enabled {
                        theme::text_emphasis()
                    } else {
                        theme::text_dim()
                    },
                );
                let extra = match (&b.condition, b.enabled, b.verified) {
                    (_, false, _) => "disabled".to_owned(),
                    (Some(c), _, _) => format!("if {c}"),
                    (None, _, Some(false)) => "not verified".into(),
                    _ => String::new(),
                };
                if !extra.is_empty() {
                    ui.painter().text(
                        pos2(n.right() + 10.0, r.center().y),
                        Align2::LEFT_CENTER,
                        extra,
                        theme::ui_font(12.0),
                        theme::text_dim(),
                    );
                }
                if dot_r.clicked() {
                    act(bus, DebugAction::ToggleEnabled(i));
                } else if resp.clicked() {
                    act(bus, DebugAction::OpenBreakpoint(i));
                }
                resp.context_menu(|ui| {
                    ui.label(RichText::new("Condition").color(theme::text_secondary()));
                    let id = ui.make_persistent_id(("bp_cond", i));
                    let mut text: String = ui
                        .data(|d| d.get_temp(id))
                        .unwrap_or_else(|| b.condition.clone().unwrap_or_default());
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut text)
                            .hint_text("width > 64, Enter to set")
                            .desired_width(200.0),
                    );
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        act(bus, DebugAction::SetCondition(i, text.clone()));
                        ui.close();
                    }
                    ui.data_mut(|d| d.insert_temp(id, text));
                    ui.separator();
                    if ui
                        .button(if b.enabled { "Disable" } else { "Enable" })
                        .clicked()
                    {
                        act(bus, DebugAction::ToggleEnabled(i));
                        ui.close();
                    }
                    if ui.button("Remove").clicked() {
                        act(bus, DebugAction::RemoveBreakpoint(i));
                        ui.close();
                    }
                });
            }
        });
}

fn dim(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        widgets::text(ui, text, theme::ui_font(12.0), theme::text_dim());
    });
}

fn variables(ui: &mut Ui, s: Option<&DebugSession>, bus: &mut CommandBus) {
    header(ui, "Variables");
    let Some(s) = s.filter(|s| s.paused()) else {
        dim(ui, "Variables of the paused frame show here.");
        return;
    };
    ScrollArea::vertical()
        .id_salt("dbg_vars")
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for scope in &s.scopes {
                if s.scopes.len() > 1 {
                    dim(ui, &scope.name);
                }
                match s.vars.get(&scope.reference) {
                    Some(vars) => var_rows(ui, s, vars, 0, bus),
                    None if scope.expensive => {
                        if ui.small_button(format!("Load {}", scope.name)).clicked() {
                            act(bus, DebugAction::ToggleVar(scope.reference));
                        }
                    }
                    None => dim(ui, "…"),
                }
            }
        });
}

fn var_rows(
    ui: &mut Ui,
    s: &DebugSession,
    vars: &[daedalus_core::dap::Variable],
    depth: usize,
    bus: &mut CommandBus,
) {
    if depth > 8 {
        return;
    }
    for v in vars {
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, 0.0, theme::hover());
        }
        let x = r.left() + 10.0 + depth as f32 * 14.0;
        let open = s.expanded.contains(&v.reference);
        if v.reference > 0 {
            ui.painter().text(
                pos2(x + 4.0, r.center().y),
                Align2::CENTER_CENTER,
                if open { "▾" } else { "▸" },
                theme::ui_font(10.0),
                theme::text_secondary(),
            );
        }
        let n = ui.painter().text(
            pos2(x + 14.0, r.center().y),
            Align2::LEFT_CENTER,
            &v.name,
            theme::mono(12.0),
            theme::syntax::number(),
        );
        let value = widgets::elide(
            ui,
            &v.value,
            theme::mono(12.0),
            (r.right() - n.right() - 20.0).max(20.0),
        );
        ui.painter().text(
            pos2(n.right() + 12.0, r.center().y),
            Align2::LEFT_CENTER,
            value,
            theme::mono(12.0),
            theme::text_emphasis(),
        );
        let resp = if v.ty.is_empty() {
            resp
        } else {
            resp.on_hover_text(format!("{}: {}\n{}", v.name, v.ty, v.value))
        };
        if v.reference > 0 && resp.clicked() {
            act(bus, DebugAction::ToggleVar(v.reference));
        }
        if open && let Some(children) = s.vars.get(&v.reference) {
            var_rows(ui, s, children, depth + 1, bus);
        }
    }
}

fn watches(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    header(ui, "Watches");
    ui.spacing_mut().item_spacing.y = 0.0;
    for (i, w) in state.debug.watches.iter().enumerate() {
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, 0.0, theme::hover());
        }
        let n = ui.painter().text(
            pos2(r.left() + 10.0, r.center().y),
            Align2::LEFT_CENTER,
            &w.expr,
            theme::mono(12.0),
            theme::syntax::number(),
        );
        let (text, color) = match &w.value {
            Some(Ok(v)) => (v.clone(), theme::text_emphasis()),
            Some(Err(e)) => (e.clone(), theme::error()),
            None => ("—".into(), theme::text_dim()),
        };
        let text = widgets::elide(
            ui,
            &text,
            theme::mono(12.0),
            (r.right() - n.right() - 20.0).max(20.0),
        );
        ui.painter().text(
            pos2(n.right() + 12.0, r.center().y),
            Align2::LEFT_CENTER,
            text,
            theme::mono(12.0),
            color,
        );
        resp.context_menu(|ui| {
            if ui.button("Remove Watch").clicked() {
                act(bus, DebugAction::RemoveWatch(i));
                ui.close();
            }
        });
    }
    ui.add_space(4.0);
    let id = ui.make_persistent_id("dbg_new_watch");
    let mut text: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let w = ui.available_width() - 20.0;
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        let (v, resp) = widgets::text_input_sized(
            ui,
            "dbg_watch_input",
            &text,
            vec2(w, 28.0),
            "Add a watch expression… (Enter)",
            true,
            false,
        );
        if let Some(v) = v {
            text = v;
        }
        if resp.lost_focus()
            && ui.input(|i| i.key_pressed(egui::Key::Enter))
            && !text.trim().is_empty()
        {
            act(bus, DebugAction::AddWatch(std::mem::take(&mut text)));
            resp.request_focus();
        }
    });
    ui.data_mut(|d| d.insert_temp(id, text));
}

fn console(ui: &mut Ui, s: Option<&DebugSession>, bus: &mut CommandBus) {
    header(ui, "Console");
    let Some(s) = s else {
        dim(ui, "Program output and evaluations appear here.");
        return;
    };
    let input_h = 34.0;
    let avail = ui.available_height() - input_h;
    ScrollArea::vertical()
        .id_salt("dbg_console")
        .max_height(avail)
        .auto_shrink(false)
        .stick_to_bottom(true)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (cat, text) in &s.console {
                let color = match cat.as_str() {
                    "stderr" => theme::error(),
                    "dim" | "console" | "important" => theme::text_secondary(),
                    "input" => theme::info(),
                    "result" => theme::text_emphasis(),
                    _ => theme::text(),
                };
                ui.horizontal(|ui| {
                    ui.add_space(10.0);
                    ui.add(
                        egui::Label::new(RichText::new(text).font(theme::mono(12.0)).color(color))
                            .wrap(),
                    );
                });
            }
        });
    let can = s.paused();
    let w = ui.available_width() - 20.0;
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.add_enabled_ui(can, |ui| {
            let (v, resp) = widgets::text_input_sized(
                ui,
                "dbg_eval",
                &s.eval_input,
                vec2(w, 28.0),
                "Evaluate expression (Enter)",
                true,
                false,
            );
            if let Some(v) = v {
                act(bus, DebugAction::SetEvalInput(v));
            }
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                act(bus, DebugAction::Evaluate);
                resp.request_focus();
            }
        });
    });
}
