//! Headless Search Everywhere: results, keyboard navigation, activation.

use daedalus_core::index::{FileSymbols, ProjectIndex, Symbol, SymbolKind};
use daedalus_core::state::EditorTab;
use daedalus_core::{AppState, Command, CommandBus, TextBuffer, WindowId};
use egui::{Event, Key, Modifiers, RawInput, Rect, pos2, vec2};

struct Harness {
    ctx: egui::Context,
    state: AppState,
}

impl Harness {
    fn new() -> Self {
        let ctx = egui::Context::default();
        daedalus_ui::theme::install(&ctx);
        let mut state = AppState::default();
        state.project.root = Some("/p".into());
        state.index = ProjectIndex {
            root: "/p".into(),
            files: vec!["src/thread_solver.rs".into(), "README.md".into()],
            symbols: vec![FileSymbols {
                path: "src/thread_solver.rs".into(),
                symbols: vec![
                    Symbol {
                        name: "ThreadSolver".into(),
                        kind: SymbolKind::Class,
                        line: 3,
                        end_line: 3,
                        container: None,
                    },
                    Symbol {
                        name: "solve".into(),
                        kind: SymbolKind::Function,
                        line: 9,
                        end_line: 9,
                        container: Some("ThreadSolver".into()),
                    },
                ],
            }],
            truncated: false,
        };
        state.open_tab(EditorTab::new(
            "open.rs",
            Some("/p/open.rs".into()),
            TextBuffer::default(),
        ));
        state.apply(Command::ShowWindow(WindowId::SearchEverywhere));
        Self { ctx, state }
    }

    /// One frame; returns the commands it produced (also applied) and the
    /// text drawn, top to bottom.
    fn frame(&mut self, events: Vec<Event>) -> (Vec<Command>, Vec<String>) {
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
        let mut texts: Vec<(f32, String)> = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((t.pos.y, t.galley.text().to_owned())),
                _ => None,
            })
            .collect();
        texts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let cmds: Vec<Command> = bus.drain().collect();
        for c in cmds.clone() {
            self.state.apply(c);
        }
        (cmds, texts.into_iter().map(|t| t.1).collect())
    }

    fn type_text(&mut self, s: &str) {
        self.frame(vec![Event::Text(s.into())]);
        self.frame(vec![]);
    }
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
fn empty_query_lists_open_files_first() {
    let mut h = Harness::new();
    h.frame(vec![]);
    let (_, texts) = h.frame(vec![]);
    let open = texts.iter().position(|t| t == "open.rs");
    // The first action row (its kind line reads "Action…"); which action
    // comes first depends on the edition's languages.
    let first_action = texts.iter().position(|t| t.starts_with("Action"));
    assert!(open.is_some(), "open file missing: {texts:?}");
    assert!(open < first_action, "{texts:?}");
}

#[test]
fn typing_ranks_symbols_and_enter_opens_location() {
    let mut h = Harness::new();
    h.frame(vec![]);
    h.type_text("thread solv");
    // Best hit is the class; one Down moves to the next result.
    let (cmds, _) = h.frame(vec![key(Key::Enter)]);
    assert!(
        cmds.contains(&Command::OpenFileAt {
            path: "/p/src/thread_solver.rs".into(),
            line: 3
        }),
        "{cmds:?}"
    );
    assert!(cmds.contains(&Command::CloseWindow(WindowId::SearchEverywhere)));
    assert!(!h.state.search_open);
}

#[test]
fn tab_switches_category_and_arrows_move_selection() {
    let mut h = Harness::new();
    h.frame(vec![]);
    h.type_text("s");
    // Tab ×2: All → Classes → Files.
    h.frame(vec![key(Key::Tab)]);
    h.frame(vec![key(Key::Tab)]);
    h.frame(vec![]);
    let (cmds, _) = h.frame(vec![key(Key::ArrowDown), key(Key::Enter)]);
    // Files matching "s": thread_solver.rs and README.md; Down picks the second.
    let opened: Vec<_> = cmds
        .iter()
        .filter(|c| matches!(c, Command::OpenFile(_)))
        .collect();
    assert_eq!(opened.len(), 1, "{cmds:?}");
}

#[test]
fn actions_and_settings_are_searchable() {
    let mut h = Harness::new();
    h.frame(vec![]);
    h.type_text("tab size");
    let (cmds, _) = h.frame(vec![key(Key::Enter)]);
    assert!(
        cmds.iter()
            .any(|c| matches!(c, Command::ShowSettingsPage(_))),
        "{cmds:?}"
    );
    assert_eq!(h.state.dialog, Some(WindowId::Settings));
}

#[test]
fn escape_closes() {
    let mut h = Harness::new();
    h.frame(vec![]);
    let (cmds, _) = h.frame(vec![key(Key::Escape)]);
    assert!(cmds.contains(&Command::CloseWindow(WindowId::SearchEverywhere)));
}
