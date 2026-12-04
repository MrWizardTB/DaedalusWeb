//! The find / replace / go-to-line bar above the editor (Ctrl+F, Ctrl+H, Ctrl+G).

use daedalus_core::text_ops::{FindAction, FindState};
use daedalus_core::{AppState, Command, CommandBus};
use egui::{Id, Key, Modifiers, RichText, TextEdit, Ui};

use crate::theme;

fn toggle(ui: &mut Ui, on: bool, label: &str, tip: &str) -> bool {
    ui.add(egui::Button::selectable(
        on,
        RichText::new(label).monospace(),
    ))
    .on_hover_text(tip)
    .clicked()
}

/// Draw the bar when it is open. Call above the code area.
pub fn show(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    let f: &FindState = &state.find;
    if !f.open || state.active_editor.is_none() {
        return;
    }
    let seen_id = Id::unique("find_bar_focus_seen");
    let seen: u64 = ui.data(|d| d.get_temp(seen_id)).unwrap_or(0);
    let want_focus = seen != f.focus;
    if want_focus {
        ui.data_mut(|d| d.insert_temp(seen_id, f.focus));
    }
    let find = |a| Command::Find(a);
    egui::Frame::new()
        .fill(theme::current().bg_bar)
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            if f.goto {
                ui.horizontal(|ui| {
                    ui.label("Go to line");
                    let mut text = f.goto_text.clone();
                    let r = ui.add(
                        TextEdit::singleline(&mut text)
                            .hint_text("line[:column]")
                            .desired_width(120.0),
                    );
                    if want_focus {
                        r.request_focus();
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        bus.push(find(FindAction::GoTo(text)));
                        bus.push(find(FindAction::Close));
                    } else if r.changed() {
                        bus.push(find(FindAction::GoTo(text)));
                    }
                    if ui.input(|i| i.key_pressed(Key::Escape)) || ui.button("✕").clicked() {
                        bus.push(find(FindAction::Close));
                    }
                });
                return;
            }
            ui.horizontal(|ui| {
                let mut q = f.query.clone();
                let r = ui.add(
                    TextEdit::singleline(&mut q)
                        .hint_text("Find")
                        .desired_width(240.0)
                        .id(Id::unique("find_bar_query")),
                );
                if want_focus {
                    r.request_focus();
                    if let Some(mut s) = TextEdit::load_state(ui.ctx(), r.id) {
                        let all = egui::text::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(q.chars().count()),
                        );
                        s.cursor.set_char_range(Some(all));
                        s.store(ui.ctx(), r.id);
                    }
                }
                if r.changed() {
                    bus.push(find(FindAction::Query(q)));
                }
                // Enter keeps the field focused: next (Shift: previous) match.
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    let back = ui.input(|i| i.modifiers.shift);
                    bus.push(find(if back {
                        FindAction::Prev
                    } else {
                        FindAction::Next
                    }));
                    r.request_focus();
                }
                let count = match (f.matches, f.current) {
                    (0, _) if f.query.is_empty() => String::new(),
                    (0, _) => "No results".into(),
                    (n, Some(i)) => format!("{} of {n}", i + 1),
                    (n, None) => format!("{n} results"),
                };
                ui.label(RichText::new(count).color(theme::current().text_dim));
                if ui
                    .button("↑")
                    .on_hover_text("Previous (Shift+F3)")
                    .clicked()
                {
                    bus.push(find(FindAction::Prev));
                }
                if ui.button("↓").on_hover_text("Next (F3)").clicked() {
                    bus.push(find(FindAction::Next));
                }
                if toggle(ui, f.match_case, "Aa", "Match case") {
                    bus.push(find(FindAction::ToggleCase));
                }
                if toggle(ui, f.whole_word, "W", "Whole words") {
                    bus.push(find(FindAction::ToggleWord));
                }
                if !f.replace && ui.button("Replace…").clicked() {
                    bus.push(find(FindAction::Open { replace: true }));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("✕").on_hover_text("Close (Esc)").clicked() {
                        bus.push(find(FindAction::Close));
                    }
                });
            });
            if f.replace {
                ui.horizontal(|ui| {
                    let mut with = f.replacement.clone();
                    let r = ui.add(
                        TextEdit::singleline(&mut with)
                            .hint_text("Replace with")
                            .desired_width(240.0),
                    );
                    if r.changed() {
                        bus.push(find(FindAction::Replacement(with)));
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        bus.push(find(FindAction::ReplaceOne));
                        r.request_focus();
                    }
                    if ui.button("Replace").clicked() {
                        bus.push(find(FindAction::ReplaceOne));
                    }
                    if ui.button("Replace All").clicked() {
                        bus.push(find(FindAction::ReplaceAll));
                    }
                });
            }
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                bus.push(find(FindAction::Close));
            }
        });
}
