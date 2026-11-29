//! Headless checks for code insight in the editor: the completion popup
//! opens while typing, follows the keyboard and inserts on Enter.

use daedalus_core::{AppState, Command, CommandBus};
use egui::{Event, Key, Modifiers, RawInput, Rect, pos2, vec2};

struct Harness {
    ctx: egui::Context,
    state: AppState,
    texts: Vec<(Rect, String)>,
}

impl Harness {
    fn new(state: AppState) -> Self {
        let ctx = egui::Context::default();
        daedalus_ui::theme::install(&ctx);
        let mut h = Self {
            ctx,
            state,
            texts: Vec::new(),
        };
        h.settle();
        h
    }

    fn frame(&mut self, events: Vec<Event>) {
        let mut bus = CommandBus::new();
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1440.0, 900.0))),
            events,
            ..Default::default()
        };
        let mut out = self
            .ctx
            .run_ui(input, |ui| daedalus_ui::show(ui, &self.state, &mut bus));
        out.textures_delta.clear();
        self.texts = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.rect.translate(t.pos.to_vec2()),
                    t.galley.text().to_owned(),
                )),
                _ => None,
            })
            .collect();
        let cmds: Vec<Command> = bus.drain().collect();
        for c in cmds {
            // Effects (indexing, language servers) are not needed here.
            let _ = self.state.apply(c);
        }
    }

    fn settle(&mut self) {
        for _ in 0..4 {
            self.frame(vec![]);
        }
    }

    fn has(&self, s: &str) -> bool {
        self.texts.iter().any(|(_, t)| t.contains(s))
    }

    fn key(&mut self, key: Key) {
        let ev = |pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![ev(true), ev(false)]);
        self.settle();
    }
}

#[test]
fn typing_opens_completion_and_enter_inserts() {
    let dir = std::env::temp_dir().join(format!("daedalus-ui-insight-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"m\"\n").unwrap();
    let main = dir.join("src/main.rs");
    std::fs::write(
        &main,
        "fn carve_maze() {}\nfn carve_room() {}\nfn main() {\n    \n}\n",
    )
    .unwrap();
    let mut state = AppState::default();
    state.apply(Command::OpenProject(dir.clone()));
    state.apply(Command::OpenFile(main.clone()));
    // Caret at the empty line inside main().
    state.apply(Command::Edit(daedalus_core::EditorAction::SetCursor {
        char_idx: 54,
        extend: false,
    }));
    let mut h = Harness::new(state);
    for c in ["c", "a", "r", "v"] {
        h.frame(vec![Event::Text(c.into())]);
    }
    h.settle();
    assert!(
        h.has("carve_maze") && h.has("carve_room"),
        "popup rows: {:?}",
        h.texts
    );
    assert!(h.has("matches · Enter/Tab to insert"));
    h.key(Key::ArrowDown);
    let sel = h.state.completion.as_ref().unwrap();
    let chosen = sel.current().unwrap().label.clone();
    h.key(Key::Enter);
    assert!(h.state.completion.is_none());
    let text = h.state.active_tab().unwrap().buffer.rope().to_string();
    assert!(text.contains(&format!("    {chosen}\n")), "{text:?}");
    assert!(!h.has("matches ·"), "popup closed");

    // Ctrl+Space opens it on demand; Escape closes it and keeps focus.
    h.frame(vec![Event::Key {
        key: Key::Space,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    }]);
    h.settle();
    assert!(h.state.completion.is_some());
    assert!(
        h.has("No suggestions"),
        "nothing else matches the finished word"
    );
    h.key(Key::Escape);
    assert!(h.state.completion.is_none());
    h.frame(vec![Event::Text("x".into())]);
    assert!(
        h.state
            .active_tab()
            .unwrap()
            .buffer
            .rope()
            .to_string()
            .contains(&format!("{chosen}x"))
    );
    let _ = std::fs::remove_dir_all(dir);
}
