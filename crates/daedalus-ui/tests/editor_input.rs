//! Headless check that keyboard input in the editor reaches the command bus
//! and that applying those commands edits the buffer.

use daedalus_core::state::EditorTab;
use daedalus_core::{AppState, Command, CommandBus, EditorAction, TextBuffer};
use egui::{Event, Key, Modifiers, RawInput, Rect, pos2, vec2};

fn run(ctx: &egui::Context, state: &mut AppState, events: Vec<Event>) -> Vec<Command> {
    let mut bus = CommandBus::new();
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1440.0, 900.0))),
        events,
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ui| daedalus_ui::show(ui, state, &mut bus));
    out.textures_delta.clear();
    let cmds: Vec<Command> = bus.drain().collect();
    for c in cmds.clone() {
        state.apply(c);
    }
    cmds
}

fn key(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn typing_in_the_editor_edits_the_buffer() {
    let mut state = AppState::default();
    state.open_tab(EditorTab::new(
        "a.rs",
        None,
        TextBuffer::from_text("fn main() {}\n"),
    ));
    let ctx = egui::Context::default();
    daedalus_ui::theme::install(&ctx);

    // First frames: the editor grabs focus because nothing else has it.
    run(&ctx, &mut state, vec![]);
    run(&ctx, &mut state, vec![]);

    let cmds = run(
        &ctx,
        &mut state,
        vec![key(Key::End), Event::Text("// hi".into()), key(Key::Enter)],
    );
    assert!(
        cmds.contains(&Command::Edit(EditorAction::Insert("// hi".into()))),
        "{cmds:?}"
    );
    assert_eq!(
        state.active_tab().unwrap().buffer.rope().to_string(),
        "fn main() {}// hi\n\n"
    );
    let cmds = run(&ctx, &mut state, vec![Event::Paste("x".into())]);
    assert_eq!(cmds, vec![Command::Paste("x".into())]);
}
