//! "Unsaved changes" prompts for closing a tab and for exiting.

use daedalus_core::{AppState, Command, CommandBus};

use crate::theme;
use crate::widgets::{self, ButtonKind};
use crate::windows::modal;

pub fn show(ctx: &egui::Context, state: &AppState, bus: &mut CommandBus) {
    if let Some(i) = state.pending_close {
        let name = state
            .editors
            .get(i)
            .map(|t| t.title.as_str())
            .unwrap_or("This file");
        let text = format!("'{name}' has unsaved changes. Save them before closing?");
        prompt(
            ctx,
            "Unsaved changes",
            &text,
            ["Save", "Don't Save"],
            bus,
            |save| Command::ConfirmCloseTab { save },
        );
    } else if state.pending_quit {
        let n = state.editors.iter().filter(|t| t.buffer.is_dirty()).count();
        let text = if n == 1 {
            "1 file has unsaved changes.".to_owned()
        } else {
            format!("{n} files have unsaved changes.")
        };
        prompt(
            ctx,
            &format!("Exit {}", daedalus_core::edition::PRODUCT_NAME),
            &text,
            ["Save All and Exit", "Exit Without Saving"],
            bus,
            |save| Command::ConfirmQuit { save },
        );
    }
}

fn prompt(
    ctx: &egui::Context,
    title: &str,
    text: &str,
    [save_label, discard_label]: [&str; 2],
    bus: &mut CommandBus,
    answer: impl Fn(bool) -> Command,
) {
    let mut choice = None;
    let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
    let r = modal::show(
        ctx,
        ("confirm", title),
        title,
        egui::vec2(480.0, 180.0),
        |ui| {
            modal::padded(ui, |ui| {
                widgets::text(ui, text, theme::ui_font(13.0), theme::text());
            });
        },
        |ui| {
            if widgets::button(ui, ButtonKind::Accent, save_label).clicked() || enter {
                choice = Some(answer(true));
            }
            if widgets::button(ui, ButtonKind::Secondary, discard_label).clicked() {
                choice = Some(answer(false));
            }
            if widgets::button(ui, ButtonKind::Secondary, "Cancel").clicked() {
                choice = Some(Command::CancelPendingClose);
            }
        },
    );
    if let Some(c) = choice {
        bus.push(c);
    } else if r.dismissed {
        bus.push(Command::CancelPendingClose);
    }
}
