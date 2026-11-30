//! Terminal tool window: tabbed shells rendered from each session's
//! [`Screen`], keyboard input encoded to bytes for the PTY.

use daedalus_core::state::TerminalSession;
use daedalus_core::terminal::{self, Cell, CellStyle, Screen, TermColor, TermKey};
use daedalus_core::{AppState, Command, CommandBus};
use egui::text::LayoutJob;
use egui::{
    Align2, Color32, Event, Id, Key, Rect, ScrollArea, Sense, Stroke, TextFormat, Ui, pos2, vec2,
};

use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, ButtonKind};

const FONT: f32 = theme::CONSOLE_FONT_SIZE;
const LH: f32 = theme::CONSOLE_LINE_HEIGHT;
const PAD_X: f32 = 14.0;
const PAD_Y: f32 = 10.0;

/// Id of the focusable terminal area (the app checks it to let Ctrl+keys
/// through to the shell instead of the global keymap).
pub fn focus_id() -> Id {
    Id::unique("terminal_view")
}

pub fn is_focused(ctx: &egui::Context) -> bool {
    ctx.memory(|m| m.focused() == Some(focus_id()))
}

/// Session tabs, `+` and the shell menu for the bottom panel header.
pub fn header(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    let (sep, _) = ui.allocate_exact_size(vec2(1.0, 16.0), Sense::hover());
    ui.painter().rect_filled(sep, 0.0, theme::border_input());
    for (i, t) in state.terminals.sessions.iter().enumerate() {
        session_tab(ui, t, i == state.terminals.active, i, bus);
    }
    if widgets::icon_toggle(
        ui,
        Icon::Plus,
        theme::text_secondary(),
        false,
        "New terminal tab",
        vec2(22.0, 22.0),
    )
    .clicked()
    {
        bus.push(Command::NewTerminal(None));
    }
    let more =
        egui::Button::new(egui::RichText::new("⋯").color(theme::text_secondary())).frame(false);
    egui::containers::menu::MenuButton::from_button(more).ui(ui, |ui| {
        for shell in ["zsh", "bash"] {
            let available = daedalus_core::state::which(shell).is_some();
            if ui
                .add_enabled(available, egui::Button::new(format!("New {shell} tab")))
                .clicked()
            {
                bus.push(Command::NewTerminal(Some(shell.into())));
                ui.close();
            }
        }
    });
}

fn session_tab(ui: &mut Ui, t: &TerminalSession, active: bool, index: usize, bus: &mut CommandBus) {
    let font = theme::ui_font(12.0);
    let color = if active {
        theme::text_emphasis()
    } else {
        theme::text_secondary()
    };
    let label = if t.exited.is_some() {
        format!("{} (exited)", t.title)
    } else {
        t.title.clone()
    };
    let galley = ui.painter().layout_no_wrap(label, font, color);
    let w = galley.size().x + 20.0 + 16.0;
    let h = ui.available_height().max(28.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let p = ui.painter();
    if active {
        p.rect_filled(rect, 0.0, theme::bg_editor());
        p.rect_filled(
            Rect::from_min_size(rect.min, vec2(rect.width(), 2.0)),
            0.0,
            theme::accent(),
        );
    } else if resp.hovered() {
        p.rect_filled(rect, 0.0, theme::hover());
    }
    p.galley(
        pos2(rect.left() + 10.0, rect.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
    let close_rect =
        Rect::from_center_size(pos2(rect.right() - 12.0, rect.center().y), vec2(14.0, 14.0));
    let close = ui.interact(
        close_rect,
        ui.scope_id().with(("term_close", t.id)),
        Sense::click(),
    );
    if active || resp.hovered() || close.hovered() {
        icons::paint(
            ui.painter(),
            close_rect.shrink(2.0),
            Icon::Close,
            theme::text_dim(),
        );
    }
    if close.clicked() || resp.middle_clicked() {
        bus.push(Command::CloseTerminal(t.id));
    } else if resp.clicked() {
        bus.push(Command::SelectTerminal(index));
    }
}

pub fn body(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    let Some(t) = state.terminals.active() else {
        let rect = ui.available_rect_before_wrap();
        ui.allocate_rect(rect, Sense::hover());
        ui.painter().text(
            rect.center() - vec2(0.0, 18.0),
            Align2::CENTER_CENTER,
            "No terminal sessions",
            theme::ui_font(13.0),
            theme::text_secondary(),
        );
        let btn = Rect::from_center_size(rect.center() + vec2(0.0, 14.0), vec2(150.0, 30.0));
        let mut b = ui.new_child(egui::UiBuilder::new().max_rect(btn));
        if widgets::button_sized(
            &mut b,
            ButtonKind::Secondary,
            "New terminal",
            Some(150.0),
            30.0,
        )
        .clicked()
        {
            bus.push(Command::NewTerminal(None));
        }
        return;
    };
    let screen = &t.screen;
    let font = theme::mono(FONT);
    let cw = ui.fonts_mut(|f| f.glyph_width(&font, 'M'));
    let area = ui.available_rect_before_wrap();
    ui.allocate_rect(area, Sense::hover());

    // Fit the PTY to the panel.
    let cols = (((area.width() - 2.0 * PAD_X - 10.0) / cw).floor() as usize).max(2);
    let rows = (((area.height() - 2.0 * PAD_Y) / LH).floor() as usize).max(1);
    if (cols, rows) != screen.size() {
        bus.push(Command::TerminalResize {
            id: t.id,
            cols: cols as u16,
            rows: rows as u16,
        });
    }

    let resp = ui.interact(area, focus_id(), Sense::click());
    if resp.clicked() {
        resp.request_focus();
    }
    let focused = resp.has_focus();
    if focused {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                focus_id(),
                egui::EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: true,
                },
            )
        });
        if t.exited.is_none() {
            let bytes = input_bytes(ui, screen);
            if !bytes.is_empty() {
                bus.push(Command::TerminalInput { id: t.id, bytes });
            }
        }
    }

    let inner = area.shrink2(vec2(PAD_X, PAD_Y));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    child.set_clip_rect(area);
    child.spacing_mut().item_spacing.y = 0.0;
    let total = screen.total_lines();
    let cursor_line = screen.total_lines() - screen.size().1 + screen.cursor().0;
    ScrollArea::vertical()
        .id_salt(("terminal_scroll", t.id))
        .auto_shrink(false)
        .stick_to_bottom(true)
        .show_rows(&mut child, LH, total, |ui, range| {
            for i in range {
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), LH), Sense::hover());
                paint_line(ui, rect, screen.line(i), &font, cw);
                if i == cursor_line && screen.cursor_visible && t.exited.is_none() {
                    let col = screen.cursor().1;
                    let r = Rect::from_min_size(
                        pos2(rect.left() + col as f32 * cw, rect.top() + 1.0),
                        vec2(cw, LH - 2.0),
                    );
                    if focused {
                        ui.painter().rect_filled(r, 0.0, theme::text());
                        let ch = screen.line(i).get(col).map(|c| c.ch).unwrap_or(' ');
                        ui.painter().text(
                            r.left_center(),
                            Align2::LEFT_CENTER,
                            ch,
                            font.clone(),
                            theme::bg_editor(),
                        );
                    } else {
                        ui.painter().rect_stroke(
                            r,
                            0.0,
                            Stroke::new(1.0, theme::text_secondary()),
                            egui::StrokeKind::Inside,
                        );
                    }
                }
            }
        });
    if let Some(msg) = &t.exited {
        ui.painter().text(
            pos2(area.left() + PAD_X, area.bottom() - 8.0),
            Align2::LEFT_BOTTOM,
            format!("[{msg}]  Click + to start a new session."),
            theme::mono(12.0),
            theme::text_dim(),
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::Text);
}

fn color_of(c: TermColor, default: Color32) -> Color32 {
    match c {
        TermColor::Default => default,
        TermColor::Indexed(i) => theme::xterm_color(i),
        TermColor::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
    }
}

/// Resolved foreground / background for a cell style.
fn colors(s: &CellStyle) -> (Color32, Option<Color32>) {
    let fg_c = match s.fg {
        // Bold brightens the eight base colours, as most terminals do.
        TermColor::Indexed(i @ 0..=7) if s.bold => TermColor::Indexed(i + 8),
        c => c,
    };
    let mut fg = color_of(fg_c, theme::text());
    let mut bg = match s.bg {
        TermColor::Default => None,
        c => Some(color_of(c, theme::bg_editor())),
    };
    if s.inverse {
        let new_fg = bg.unwrap_or(theme::bg_editor());
        bg = Some(fg);
        fg = new_fg;
    }
    if s.dim {
        fg = fg.gamma_multiply(0.6);
    }
    (fg, bg)
}

fn paint_line(ui: &Ui, rect: Rect, cells: &[Cell], font: &egui::FontId, cw: f32) {
    let p = ui.painter();
    // Backgrounds first, merged into runs.
    let mut x0 = 0;
    while x0 < cells.len() {
        let (_, bg) = colors(&cells[x0].style);
        let mut x1 = x0 + 1;
        while x1 < cells.len() && colors(&cells[x1].style).1 == bg {
            x1 += 1;
        }
        if let Some(bg) = bg {
            p.rect_filled(
                Rect::from_min_max(
                    pos2(rect.left() + x0 as f32 * cw, rect.top()),
                    pos2(rect.left() + x1 as f32 * cw, rect.bottom()),
                ),
                0.0,
                bg,
            );
        }
        x0 = x1;
    }
    // Text, trimmed of trailing default blanks, in style runs.
    let end = cells
        .iter()
        .rposition(|c| c.ch != ' ' || c.style != CellStyle::default())
        .map_or(0, |i| i + 1);
    if end == 0 {
        return;
    }
    let mut job = LayoutJob::default();
    let mut run = String::new();
    let mut run_style = cells[0].style;
    for c in &cells[..end] {
        if c.style != run_style {
            append_run(&mut job, &mut run, &run_style, font);
            run_style = c.style;
        }
        run.push(c.ch);
    }
    append_run(&mut job, &mut run, &run_style, font);
    let galley = p.layout_job(job);
    p.galley(
        pos2(rect.left(), rect.center().y - galley.size().y / 2.0),
        galley,
        theme::text(),
    );
}

fn append_run(job: &mut LayoutJob, run: &mut String, style: &CellStyle, font: &egui::FontId) {
    if run.is_empty() {
        return;
    }
    let (fg, _) = colors(style);
    let mut fmt = TextFormat::simple(font.clone(), fg);
    if style.underline {
        fmt.underline = Stroke::new(1.0, fg);
    }
    if style.italic {
        fmt.italics = true;
    }
    job.append(run, 0.0, fmt);
    run.clear();
}

/// Encode this frame's keyboard events for the PTY.
fn input_bytes(ui: &Ui, screen: &Screen) -> Vec<u8> {
    let events = ui.input(|i| i.events.clone());
    let clip_event = events.iter().any(|e| matches!(e, Event::Copy | Event::Cut));
    let mut out = Vec::new();
    for ev in events {
        match ev {
            Event::Text(t) => out.extend_from_slice(t.as_bytes()),
            Event::Paste(t) => out.extend(terminal::paste_bytes(&t, screen.bracketed_paste)),
            // In a terminal Ctrl+C / Ctrl+X are signals, not clipboard actions.
            Event::Copy => out.push(0x03),
            Event::Cut => out.push(0x18),
            Event::Key {
                key,
                pressed: true,
                modifiers: m,
                ..
            } => {
                let tk = if m.ctrl && !m.alt {
                    let name = key.name();
                    let letter = (name.len() == 1)
                        .then(|| name.chars().next())
                        .flatten()
                        .filter(|c| c.is_ascii_alphabetic());
                    match letter {
                        Some(c) if clip_event && matches!(c, 'C' | 'X') => None,
                        // Ctrl+V pastes (the Paste event carries the text).
                        Some('V') => None,
                        Some(c) => Some(TermKey::Ctrl(c)),
                        None => None,
                    }
                } else {
                    match key {
                        Key::Enter => Some(TermKey::Enter),
                        Key::Backspace => Some(TermKey::Backspace),
                        Key::Tab => Some(TermKey::Tab),
                        Key::Escape => Some(TermKey::Escape),
                        Key::ArrowUp => Some(TermKey::Up),
                        Key::ArrowDown => Some(TermKey::Down),
                        Key::ArrowLeft => Some(TermKey::Left),
                        Key::ArrowRight => Some(TermKey::Right),
                        Key::Home => Some(TermKey::Home),
                        Key::End => Some(TermKey::End),
                        Key::PageUp => Some(TermKey::PageUp),
                        Key::PageDown => Some(TermKey::PageDown),
                        Key::Delete => Some(TermKey::Delete),
                        Key::Insert => Some(TermKey::Insert),
                        _ => None,
                    }
                };
                if let Some(k) = tk {
                    out.extend(terminal::key_bytes(k, screen.app_cursor_keys));
                }
            }
            _ => {}
        }
    }
    out
}
