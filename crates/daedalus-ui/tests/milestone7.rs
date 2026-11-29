//! Headless checks for milestone 7: the Git tool window on a real
//! repository, and the Diff window opened from a changed file.

use std::path::PathBuf;

use daedalus_core::{AppState, Command, CommandBus, WindowId};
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
            // Run the repository read inline; other effects are not needed.
            for fx in self.state.apply(c) {
                if let Command::VcsRefresh(root) = fx {
                    let snap = daedalus_core::vcs::snapshot(&root, 100);
                    self.state.apply(Command::VcsLoaded(Box::new(snap)));
                }
            }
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

    fn click(&mut self, label: &str) {
        self.click_with(label, PointerButton::Primary);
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

fn repo() -> PathBuf {
    let d = std::env::temp_dir().join(format!("daedalus-ui-m7-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("src")).unwrap();
    let r = git2::Repository::init(&d).unwrap();
    let mut cfg = r.config().unwrap();
    cfg.set_str("user.name", "mira.l").unwrap();
    cfg.set_str("user.email", "mira@example.invalid").unwrap();
    std::fs::write(d.join("Cargo.toml"), "[package]\nname = \"maze\"\n").unwrap();
    std::fs::write(d.join("src/main.rs"), "fn carve() {\n    recurse();\n}\n").unwrap();
    daedalus_core::vcs::commit(
        &d,
        &daedalus_core::vcs::CommitRequest {
            message: "Initial maze generator".into(),
            paths: vec!["Cargo.toml".into(), "src/main.rs".into()],
            ..Default::default()
        },
    )
    .unwrap();
    std::fs::write(
        d.join("src/main.rs"),
        "fn carve() {\n    let rng = 7;\n    stack(rng);\n}\n",
    )
    .unwrap();
    std::fs::write(d.join("src/Backtracker.rs"), "// new\n").unwrap();
    d
}

#[test]
fn git_window_lists_log_and_changes_and_opens_a_diff() {
    let dir = repo();
    let mut state = AppState::default();
    state.apply(Command::OpenProject(dir.clone()));
    let mut h = Harness::new(state);
    for c in h.state.apply(Command::ShowWindow(WindowId::VersionControl)) {
        if let Command::VcsRefresh(root) = c {
            let snap = daedalus_core::vcs::snapshot(&root, 100);
            h.state.apply(Command::VcsLoaded(Box::new(snap)));
        }
    }
    h.settle();
    // Git sits in the left sidebar, in place of the Project tree.
    assert_eq!(h.state.layout.left, Some(WindowId::VersionControl));
    for s in [
        "Git",
        "Changes (2)",
        "Log",
        "COMMIT · 2 CHANGED FILES",
        "src/main.rs",
        "src/Backtracker.rs",
        "Amend",
        "Sign off",
        "Pre-commit checks",
        "Commit & Push…",
        "Pull",
        "Fetch",
    ] {
        assert!(h.has(s), "{s:?} missing: {:?}", h.texts);
    }
    // The tree shows the change letters.
    assert!(h.has("M") && h.has("U"));

    // Double-click the modified file → Diff window.
    let p = h.find("src/main.rs");
    for pressed in [true, false, true, false] {
        h.frame(vec![Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }]);
    }
    h.settle();
    assert_eq!(h.state.dialog, Some(WindowId::Diff));
    for s in [
        "HEAD (before)",
        "Working tree (after)",
        "+2 lines",
        "-1 line",
        "change 1 of 1",
    ] {
        assert!(h.has(s), "{s:?} missing in diff: {:?}", h.texts);
    }
    assert!(h.has("recurse();") && h.has("stack(rng);"));
    h.click("Revert this change");
    assert_eq!(
        std::fs::read_to_string(dir.join("src/main.rs")).unwrap(),
        "fn carve() {\n    recurse();\n}\n"
    );
    assert!(h.has("No differences"));
    h.key(Key::Escape);
    assert_eq!(h.state.dialog, None);
    // The Log tab lists the commits.
    h.click("Log");
    for s in ["LOG · ALL BRANCHES", "Initial maze generator", "mira.l"] {
        assert!(h.has(s), "{s:?} missing in log: {:?}", h.texts);
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn bookmarks_window_groups_numbered_and_unnumbered() {
    let dir = std::env::temp_dir().join(format!("daedalus-ui-bm-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"maze\"\n").unwrap();
    let src = "struct ThreadSolver;\nimpl ThreadSolver {\n    fn solve(&self) {\n        let depth = 1;\n    }\n}\n// notes\n";
    std::fs::write(dir.join("src/main.rs"), src).unwrap();
    let mut state = AppState::default();
    state.apply(Command::OpenProject(dir.clone()));
    let root = state.project.root.clone().unwrap();
    state.apply(Command::OpenFile(root.join("src/main.rs")));
    let go = |s: &mut AppState, line: usize| {
        let idx = s
            .active_tab()
            .unwrap()
            .buffer
            .char_idx(daedalus_core::LineCol { line, col: 0 });
        s.apply(Command::Edit(daedalus_core::EditorAction::SetCursor {
            char_idx: idx,
            extend: false,
        }));
    };
    go(&mut state, 3);
    state.apply(Command::Bookmark(
        daedalus_core::BookmarkAction::ToggleNumbered(1),
    ));
    go(&mut state, 6);
    state.apply(Command::Bookmark(daedalus_core::BookmarkAction::Toggle));
    state.apply(Command::ShowWindow(WindowId::Bookmarks));
    let mut h = Harness::new(state);
    if !daedalus_core::edition::allows(daedalus_core::Language::Rust) {
        // Bookmarks work everywhere; the member names need the Rust outline.
        assert!(h.has("2 bookmarks · 1 numbered") && !h.has("ThreadSolver.solve"));
        return;
    }
    for s in [
        "Bookmarks",
        "Numbered (Ctrl+Shift+0-9)",
        "ThreadSolver.solve",
        ":4",
        "Unnumbered",
        "main.rs · // notes",
        ":7",
        "2 bookmarks · 1 numbered",
        "★",
    ] {
        assert!(h.has(s), "{s:?} missing: {:?}", h.texts);
    }
    // Clicking a bookmark moves the caret to its line.
    go(&mut h.state, 0);
    h.click("ThreadSolver.solve");
    assert_eq!(
        h.state.active_tab().unwrap().buffer.cursor_line_col().line,
        3
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn git_window_stash_and_remotes_tabs() {
    let dir = std::env::temp_dir().join(format!("daedalus-ui-m7-stash-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let r = git2::Repository::init(&dir).unwrap();
    let mut cfg = r.config().unwrap();
    cfg.set_str("user.name", "mira.l").unwrap();
    cfg.set_str("user.email", "mira@example.invalid").unwrap();
    std::fs::write(dir.join("maze.txt"), "walls\n").unwrap();
    daedalus_core::vcs::commit(
        &dir,
        &daedalus_core::vcs::CommitRequest {
            message: "Initial".into(),
            paths: vec!["maze.txt".into()],
            ..Default::default()
        },
    )
    .unwrap();
    std::fs::write(dir.join("maze.txt"), "walls and doors\n").unwrap();

    let mut state = AppState::default();
    state.apply(Command::OpenProject(dir.clone()));
    let mut h = Harness::new(state);
    for c in h.state.apply(Command::ShowWindow(WindowId::VersionControl)) {
        if let Command::VcsRefresh(root) = c {
            let snap = daedalus_core::vcs::snapshot(&root, 100);
            h.state.apply(Command::VcsLoaded(Box::new(snap)));
        }
    }
    h.settle();

    // Stash tab: stash the change, then pop it back.
    h.click("Stash");
    assert!(
        h.has("STASHES · 0") && h.has("No stashes."),
        "{:?}",
        h.texts
    );
    h.state
        .apply(Command::Vcs(daedalus_core::VcsAction::StashMessage(
            "doors wip".into(),
        )));
    h.settle();
    let stash_btn = h
        .texts
        .iter()
        .filter(|(_, t)| t == "Stash")
        .map(|(r, _)| r.center())
        .max_by(|a, b| a.y.total_cmp(&b.y))
        .unwrap();
    for pressed in [true, false] {
        h.frame(vec![
            Event::PointerMoved(stash_btn),
            Event::PointerButton {
                pos: stash_btn,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]);
    }
    h.settle();
    assert_eq!(
        std::fs::read_to_string(dir.join("maze.txt")).unwrap(),
        "walls\n"
    );
    assert!(h.has("Stash (1)") && h.has("doors wip"), "{:?}", h.texts);
    // Drop asks first; Cancel keeps it.
    h.click("Drop");
    assert_eq!(h.state.vcs.pending_stash_drop, Some(0), "{:?}", h.texts);
    assert!(h.has("Delete stash@{0}"), "{:?}", h.texts);
    h.click("Cancel");
    assert!(h.has("doors wip"));
    h.click("Pop");
    assert_eq!(
        std::fs::read_to_string(dir.join("maze.txt")).unwrap(),
        "walls and doors\n"
    );
    assert!(h.has("STASHES · 0"));

    // Remotes tab: add one, edit its URL, remove it.
    h.click("Remotes");
    assert!(h.has("REMOTES · 0") && h.has("No remotes."));
    h.state
        .apply(Command::Vcs(daedalus_core::VcsAction::RemoteName(
            "origin".into(),
        )));
    h.state
        .apply(Command::Vcs(daedalus_core::VcsAction::RemoteUrl(
            "https://example.invalid/maze.git".into(),
        )));
    h.settle();
    h.click("Add");
    assert!(h.has("REMOTES · 1") && h.has("https://example.invalid/maze.git"));
    // "Edit" is also a menu; the remote row's button is the lower one.
    let edit = h
        .texts
        .iter()
        .filter(|(_, t)| t == "Edit")
        .map(|(r, _)| r.center())
        .max_by(|a, b| a.y.total_cmp(&b.y))
        .unwrap();
    for pressed in [true, false] {
        h.frame(vec![
            Event::PointerMoved(edit),
            Event::PointerButton {
                pos: edit,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            },
        ]);
    }
    h.settle();
    assert_eq!(h.state.vcs.remote_url, "https://example.invalid/maze.git");
    h.state
        .apply(Command::Vcs(daedalus_core::VcsAction::RemoteUrl(
            "/srv/maze.git".into(),
        )));
    h.settle();
    h.click("Save");
    assert!(h.has("/srv/maze.git"));
    h.click("Remove");
    assert!(h.has("REMOTES · 0"));
    let _ = std::fs::remove_dir_all(dir);
}
