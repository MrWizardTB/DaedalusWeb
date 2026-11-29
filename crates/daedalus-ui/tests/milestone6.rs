//! Headless checks for the milestone 6 windows: Welcome, the New Project
//! wizard, Run/Debug Configurations and Project Structure, driven by clicks.

use std::path::PathBuf;

use daedalus_core::{AppState, Command, CommandBus, WindowId};
use egui::{Event, PointerButton, Pos2, RawInput, Rect, pos2, vec2};

struct Harness {
    ctx: egui::Context,
    state: AppState,
    width: f32,
    texts: Vec<(Rect, String)>,
}

impl Harness {
    fn new(state: AppState, width: f32) -> Self {
        let ctx = egui::Context::default();
        daedalus_ui::theme::install(&ctx);
        let mut h = Self {
            ctx,
            state,
            width,
            texts: Vec::new(),
        };
        h.settle();
        h
    }

    fn frame(&mut self, events: Vec<Event>) -> Vec<Command> {
        let mut bus = CommandBus::new();
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(self.width, 900.0))),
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
        for c in cmds.clone() {
            for fx in self.state.apply(c) {
                // Run the one effect these tests need synchronously.
                if let Command::CreateProject(spec) = fx {
                    let r = daedalus_core::new_project::create(&spec, |_| {});
                    self.state.apply(Command::CreateFinished(r));
                }
            }
        }
        cmds
    }

    fn has(&self, s: &str) -> bool {
        self.texts.iter().any(|(_, t)| t.contains(s))
    }

    fn find(&self, s: &str) -> Pos2 {
        self.texts
            .iter()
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

    fn click(&mut self, label: &str) -> Vec<Command> {
        let p = self.find(label);
        self.frame(vec![Event::PointerMoved(p)]);
        self.frame(vec![Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        }]);
        let cmds = self.frame(vec![Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }]);
        self.settle();
        cmds
    }

    /// New modals take a sizing pass and fade in; give them a few frames.
    fn settle(&mut self) {
        for _ in 0..4 {
            self.frame(vec![]);
        }
    }
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("daedalus-ui-m6-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn cargo_project(name: &str) -> PathBuf {
    let d = tmp(name);
    std::fs::write(
        d.join("Cargo.toml"),
        "[package]\nname = \"ariadne\"\nedition = \"2021\"\n\n[dependencies]\nropey = \"1.6\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(d.join("src")).unwrap();
    std::fs::write(d.join("src/main.rs"), "fn main() {}\n").unwrap();
    d
}

#[test]
fn welcome_lists_recents_and_wizard_creates_a_project() {
    let recent = cargo_project("recent");
    let parent = tmp("parent");
    let mut state = AppState::default();
    state.config.touch_recent(&recent, "ariadne", 1);
    state
        .config
        .touch_recent(&parent.join("gone"), "minotaur", 2);
    state.apply(Command::ShowWindow(WindowId::Welcome));
    for width in [1440.0, 1280.0] {
        let h = Harness::new(state_clone(&state), width);
        for s in [
            "daedalusIDEA",
            "Recent projects",
            "ariadne",
            "Rust · Cargo",
            "Folder not found",
            "Tip: Search Everywhere",
        ] {
            assert!(h.has(s), "{s:?} missing at {width}px");
        }
    }

    let mut h = Harness::new(state, 1440.0);
    h.click("New Project");
    assert_eq!(h.state.dialog, Some(WindowId::NewProject));
    assert!(h.has("Language & template") && h.has("Maze Solver") && h.has("C++ CMake"));
    // The wizard proposes the parent of the most recent existing project.
    h.state
        .apply(Command::Wizard(daedalus_core::WizardAction::SetParent(
            parent.clone(),
        )));
    h.click("Rust CLI");
    h.click("Next");
    assert!(h.has("Project name") && h.has("Location") && h.has("Build system"));
    h.click("Next");
    assert!(h.has("Ready to create untitled"), "{:?}", h.texts);
    assert!(h.has("Cargo") && h.has("Initialise repository"));
    h.click("Create");
    assert!(h.state.dialog.is_none(), "wizard closes after creating");
    assert_eq!(
        h.state.project.root.as_deref(),
        Some(parent.join("untitled").as_path())
    );
    assert!(parent.join("untitled/src/main.rs").is_file());
    let _ = std::fs::remove_dir_all(recent);
    let _ = std::fs::remove_dir_all(parent);
}

/// `AppState` is not `Clone` (editor buffers); rebuild the parts used here.
fn state_clone(s: &AppState) -> AppState {
    let mut n = AppState::default();
    n.config = s.config.clone();
    n.welcome = s.welcome;
    n.welcome_ui = s.welcome_ui.clone();
    n
}

#[test]
fn run_configurations_and_project_structure_render_real_data() {
    let dir = cargo_project("dialogs");
    let mut state = AppState::default();
    state.apply(Command::OpenProject(dir.clone()));
    state.apply(Command::ShowWindow(WindowId::RunConfigurations));
    let mut h = Harness::new(state, 1280.0);
    assert!(h.has("Run/Debug Configurations") && h.has("cargo test"));
    assert!(h.has("cargo run --color never"), "command-line preview");
    h.click("cargo test");
    assert!(h.has("cargo test --color never"));
    h.click("Cancel");
    assert_eq!(h.state.dialog, None);

    h.state
        .apply(Command::ShowWindow(WindowId::ProjectStructure));
    h.settle();
    assert!(h.has("Rust edition") && h.has("Compiler output"));
    h.click("Libraries");
    assert!(h.has("ropey") && h.has("1.6"));
    h.click("Artifacts");
    assert!(h.has("binary"));
    h.state
        .apply(Command::SdksProbed(vec![daedalus_core::structure::Sdk {
            name: "Cargo",
            path: Some("/usr/bin/cargo".into()),
            version: "cargo 1.99.0".into(),
        }]));
    h.click("SDKs");
    assert!(h.has("cargo 1.99.0"));
    let _ = std::fs::remove_dir_all(dir);
}
