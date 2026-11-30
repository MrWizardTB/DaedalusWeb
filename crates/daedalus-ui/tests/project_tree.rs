//! Headless click-through of the Project tree's file actions: right-click
//! menu → New → File, typing a name, Enter, and Delete from the keyboard.

use std::path::PathBuf;

use daedalus_core::{AppState, Command, CommandBus};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, pos2, vec2};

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

    /// Last match: menus and modals paint above the panels.
    fn find(&self, s: &str) -> Pos2 {
        self.texts
            .iter()
            .rev()
            .find(|(_, t)| t == s)
            .unwrap_or_else(|| {
                panic!(
                    "no text {s:?} on screen: {:?}",
                    self.texts.iter().map(|t| &t.1).collect::<Vec<_>>()
                )
            })
            .0
            .center()
    }

    fn click_at(&mut self, p: Pos2) {
        self.frame(vec![Event::PointerMoved(p)]);
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton {
                pos: p,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.settle();
    }

    fn click_with(&mut self, label: &str, button: PointerButton) {
        let p = self.find(label);
        self.frame(vec![Event::PointerMoved(p)]);
        let ev = |pressed| Event::PointerButton {
            pos: p,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![ev(true)]);
        self.frame(vec![ev(false)]);
        self.settle();
    }

    /// Click the left-most match (the Project tree, not an editor tab).
    fn click_leftmost(&mut self, label: &str) {
        let p = self
            .texts
            .iter()
            .filter(|(_, t)| t == label)
            .min_by(|a, b| a.0.left().total_cmp(&b.0.left()))
            .expect("label on screen")
            .0
            .center();
        self.frame(vec![Event::PointerMoved(p)]);
        let ev = |pressed| Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![ev(true)]);
        self.frame(vec![ev(false)]);
        self.settle();
    }

    fn click(&mut self, label: &str) {
        self.click_with(label, PointerButton::Primary);
    }

    fn exact(&self, s: &str) -> bool {
        self.texts.iter().any(|(_, t)| t == s)
    }

    fn hover(&mut self, label: &str) {
        let p = self.find(label);
        for _ in 0..3 {
            self.frame(vec![Event::PointerMoved(p)]);
        }
        self.settle();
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

fn project(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("daedalus-ui-tree-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("src")).unwrap();
    std::fs::write(d.join("Cargo.toml"), "[package]\nname = \"maze\"\n").unwrap();
    std::fs::write(d.join("src/main.rs"), "fn main() {}\n").unwrap();
    d
}

#[test]
fn context_menu_creates_a_file_and_delete_key_removes_it() {
    let dir = project("ctx");
    let mut state = AppState::default();
    state.apply(Command::OpenProject(dir.clone()));
    let root = state.project.root.clone().unwrap();
    let mut h = Harness::new(state);

    h.click_with("src", PointerButton::Secondary);
    assert!(
        h.has("Rename…") && h.has("Copy Path"),
        "context menu: {:?}",
        h.texts
    );
    h.hover("New");
    h.click("File");
    assert!(h.state.file_prompt.is_some(), "New File prompt opens");
    assert!(h.has("New File") && h.has("In "));
    h.frame(vec![Event::Text("solver.rs".into())]);
    h.settle();
    assert_eq!(h.state.file_prompt.as_ref().unwrap().value, "solver.rs");
    h.key(Key::Enter);
    let solver = root.join("src/solver.rs");
    assert!(solver.is_file(), "Enter creates the file");
    assert!(h.state.file_prompt.is_none());
    assert_eq!(h.state.active_tab().unwrap().title, "solver.rs");
    assert!(h.has("solver.rs"), "tree shows the new file");

    // Select it in the tree, then Delete → confirm.
    h.click_leftmost("solver.rs");
    let tree = daedalus_ui::windows::main_window::tree_focus_id();
    assert!(
        h.ctx.memory(|m| m.has_focus(tree)),
        "tree focused; focused = {:?}",
        h.ctx.memory(|m| m.focused())
    );
    h.key(Key::Delete);
    assert_eq!(h.state.pending_delete.as_deref(), Some(solver.as_path()));
    assert!(h.has("Delete 'solver.rs'?"));
    h.click("Delete");
    assert!(!solver.exists());
    assert!(h.state.editors.iter().all(|t| t.title != "solver.rs"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn new_submenu_offers_the_project_languages() {
    let dir = project("kinds");
    let mut state = AppState::default();
    state.apply(Command::OpenProject(dir.clone()));
    let root = state.project.root.clone().unwrap();
    let mut h = Harness::new(state);
    h.click_with("src", PointerButton::Secondary);
    assert!(
        h.has("Cut") && h.has("Paste") && h.has("Open In"),
        "{:?}",
        h.texts
    );
    h.hover("New");
    if !daedalus_core::edition::allows(daedalus_core::Language::Rust) {
        assert!(!h.has("Rust File") && !h.has("Java Class"));
        let _ = std::fs::remove_dir_all(dir);
        return;
    }
    assert!(h.has("Rust File") && h.has("Markdown File"));
    assert!(!h.has("Java Class"), "only languages the project uses");
    h.click("Rust File");
    assert!(h.has(".rs is added"));
    h.frame(vec![Event::Text("grid".into())]);
    h.key(Key::Enter);
    assert!(root.join("src/grid.rs").is_file());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn new_from_template_fills_in_the_variables() {
    use daedalus_core::file_templates::{self, FileTemplatesConfig, Vars};
    let dir = project("tpl");
    let mut state = AppState::default();
    state.apply(Command::OpenProject(dir.clone()));
    let root = state.project.root.clone().unwrap();
    let first = file_templates::all(&FileTemplatesConfig::default())
        .into_iter()
        .next()
        .expect("every edition has templates");
    let mut h = Harness::new(state);
    h.click_with("src", PointerButton::Secondary);
    h.hover("New");
    h.hover("From Template");
    assert!(h.has("Edit File Templates…"), "{:?}", h.texts);
    // Only this edition's templates are offered (long lists scroll, so
    // only absence is checked).
    assert!(h.exact(&first.name));
    for (name, lang) in [
        ("C++ Class", daedalus_core::Language::Cpp),
        ("Java Record", daedalus_core::Language::Java),
        ("Rust Struct", daedalus_core::Language::Rust),
    ] {
        if !daedalus_core::edition::allows(lang) {
            assert!(
                !h.exact(name),
                "{name} in {}",
                daedalus_core::edition::PRODUCT_NAME
            );
        }
    }
    h.click(&first.name);
    assert_eq!(
        h.state.file_prompt.as_ref().map(|p| p.title().into_owned()),
        Some(first.name.clone())
    );
    h.frame(vec![Event::Text("Grid".into())]);
    h.key(Key::Enter);
    let path = root.join("src").join(first.file_name("Grid"));
    let want = file_templates::render(&first.body, &Vars::for_file(&path, Some(&root)));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), want);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn settings_pages_for_servers_and_templates() {
    use daedalus_core::settings::SettingsPage;
    let mut state = AppState::default();
    state.welcome = false;
    state.apply(Command::ShowSettingsPage(SettingsPage::LanguageServers));
    let mut h = Harness::new(state);
    assert!(
        h.has("Language Servers") && h.has("langserver.org"),
        "{:?}",
        h.texts
    );
    assert!(h.has("Daedalus Basic"));
    for (server, lang) in [
        ("eclipse.jdt.ls", daedalus_core::Language::Java),
        ("clangd", daedalus_core::Language::Cpp),
        ("rust-analyzer", daedalus_core::Language::Rust),
        ("gopls", daedalus_core::Language::Go),
    ] {
        if !daedalus_core::edition::allows(lang) {
            assert!(!h.exact(server), "{server}");
        }
    }
    // Choose the bundled server for the first language, then OK. The
    // first match: later cards may be scrolled out of the dialog.
    let first = h
        .texts
        .iter()
        .find(|(_, t)| t == "Daedalus Basic")
        .map(|(r, _)| r.center())
        .expect("a Daedalus Basic option");
    h.click_at(first);
    let draft = h.state.settings.draft.as_ref().unwrap();
    assert!(draft.lsp.preferred.values().any(|v| v == "daedalus-ls"));
    h.click("OK");
    assert!(
        h.state
            .config
            .lsp
            .preferred
            .values()
            .any(|v| v == "daedalus-ls")
    );

    // File and Code Templates: add one, see its preview, delete it.
    h.state
        .apply(Command::ShowSettingsPage(SettingsPage::FileTemplates));
    h.settle();
    assert!(
        h.has("File and Code Templates") && h.has("Preview"),
        "{:?}",
        h.texts
    );
    if !daedalus_core::edition::allows(daedalus_core::Language::Cpp) {
        assert!(!h.exact("C++ Class"));
    }
    h.click("+ New");
    let custom = &h
        .state
        .settings
        .draft
        .as_ref()
        .unwrap()
        .file_templates
        .custom;
    assert_eq!(custom.len(), 1);
    assert_eq!(custom[0].name, "Unnamed");
    assert!(h.exact("Unnamed"), "the new template scrolls into view");
    h.state.apply(Command::SaveFileTemplate {
        old_name: "Unnamed".into(),
        template: daedalus_core::file_templates::UserTemplate {
            name: "Unnamed".into(),
            extension: "md".into(),
            body: "# ${NAME} by ${USER}\n".into(),
        },
    });
    h.settle();
    assert!(h.has("# Example by you"), "preview: {:?}", h.texts);
    h.click("Delete");
    assert!(
        h.state
            .settings
            .draft
            .as_ref()
            .unwrap()
            .file_templates
            .custom
            .is_empty()
    );
}
