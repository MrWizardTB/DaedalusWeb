//! Integration: open a sample project, list its tree, edit and save a file.

use std::path::{Path, PathBuf};

use daedalus_core::syntax::Highlight;
use daedalus_core::{AppState, Command, EditorAction, NodeKind};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sample-project")
}

/// Visible rows as indented names, directories with a trailing slash.
fn listing(state: &AppState) -> Vec<String> {
    state
        .tree
        .visible_rows()
        .iter()
        .map(|r| {
            let n = state.tree.node(r.id);
            let slash = if n.kind == NodeKind::File { "" } else { "/" };
            format!("{}{}{slash}", "  ".repeat(r.depth), n.name)
        })
        .collect()
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dest = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), dest).unwrap();
        }
    }
}

/// A scratch copy of the fixture (tests that write must not touch the original).
fn temp_copy(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("daedalus-it-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    copy_dir(&fixture(), &dir.join("sample-project"));
    dir.join("sample-project")
}

#[test]
fn opens_sample_project_and_lists_its_tree() {
    let mut state = AppState::default();
    let effects = state.apply(Command::OpenProject(fixture()));
    assert!(!state.status.error, "{}", state.status.activity);
    // Opening records a recent project and asks for an index build.
    assert!(effects.contains(&Command::SaveConfig));
    assert!(matches!(effects.last(), Some(Command::IndexProject(_))));
    assert_eq!(state.config.recent_projects[0].name, "sample-project");
    assert_eq!(state.project.name, "sample-project");
    assert_eq!(
        listing(&state),
        ["sample-project/", "  src/", "  Cargo.toml", "  README.md"]
    );

    // Expanding loads children lazily; directories sort before files.
    let src = state.tree.visible_rows()[1].id;
    state.apply(Command::ToggleNode(src));
    assert_eq!(
        listing(&state),
        [
            "sample-project/",
            "  src/",
            "    maze/",
            "    main.rs",
            "  Cargo.toml",
            "  README.md"
        ]
    );
}

#[test]
fn opening_a_file_reveals_it_and_highlights_it() {
    let mut state = AppState::default();
    state.apply(Command::OpenProject(fixture()));
    let file = fixture().join("src/maze/mod.rs").canonicalize().unwrap();
    state.apply(Command::OpenFile(file.clone()));
    let tab = state.active_tab().expect("tab opened");
    assert_eq!(tab.title, "mod.rs");
    assert_eq!(tab.buffer.len_lines(), 5);
    // The tree expanded down to the file and selected it.
    let sel = state.selected_node.expect("selected");
    assert_eq!(state.tree.node(sel).path.as_deref(), Some(file.as_path()));
    if daedalus_core::edition::allows(daedalus_core::Language::Rust) {
        // Rust highlighting is live: line 2 starts with `pub fn`.
        let hl = tab
            .syntax
            .as_ref()
            .unwrap()
            .highlight_lines(&tab.buffer, 1..2);
        assert_eq!(hl[0][0], Highlight::Keyword);
    } else {
        // Another edition's file opens as plain text: no grammar, no server.
        assert_eq!(tab.language, daedalus_core::Language::PlainText);
        assert!(tab.syntax.is_none());
    }
    // Opening it again just re-activates the tab.
    state.apply(Command::OpenFile(file));
    assert_eq!(state.editors.len(), 1);
}

/// Double-click or Enter on a tree row (OpenNode) opens the file in
/// AppState itself; nothing is left for the app layer to handle.
#[test]
fn opening_a_tree_node_opens_the_file() {
    let mut state = AppState::default();
    state.apply(Command::OpenProject(fixture()));
    let readme = state
        .tree
        .visible_rows()
        .iter()
        .map(|r| r.id)
        .find(|&id| state.tree.node(id).name == "README.md")
        .unwrap();
    let effects = state.apply(Command::OpenNode(readme));
    assert!(
        !effects.iter().any(|e| matches!(e, Command::OpenFile(_))),
        "{effects:?}"
    );
    assert_eq!(
        state.active_tab().map(|t| t.title.as_str()),
        Some("README.md")
    );
}

#[test]
fn edit_save_and_close_prompts() {
    let root = temp_copy("save");
    std::fs::create_dir_all(root.join("target/debug")).unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join(".git/HEAD"), "ref: refs/heads/feature/thread\n").unwrap();

    let mut state = AppState::default();
    state.apply(Command::OpenProject(root.clone()));
    assert_eq!(state.status.branch, "feature/thread");
    assert!(
        !listing(&state)
            .iter()
            .any(|r| r.contains("target") || r.contains(".git")),
        "build output and VCS dirs are hidden"
    );

    let path = root.join("README.md").canonicalize().unwrap();
    state.apply(Command::OpenFile(path.clone()));
    state.apply(Command::Edit(EditorAction::Insert("> ".into())));
    assert!(state.has_unsaved());

    // Closing a dirty tab asks first; cancelling keeps it.
    state.apply(Command::CloseActiveTab);
    assert_eq!(state.pending_close, Some(0));
    state.apply(Command::CancelPendingClose);
    assert_eq!(state.editors.len(), 1);

    // Quit asks too; saving through the prompt writes the file and exits.
    assert!(state.apply(Command::Quit).is_empty());
    assert!(state.pending_quit);
    assert_eq!(
        state.apply(Command::ConfirmQuit { save: true }),
        vec![Command::ForceQuit]
    );
    let on_disk = std::fs::read_to_string(&path).unwrap();
    assert!(on_disk.starts_with("> # sample-project"));
    assert!(!state.has_unsaved());

    // Discarding closes without writing.
    state.apply(Command::Edit(EditorAction::Insert("x".into())));
    state.apply(Command::CloseActiveTab);
    state.apply(Command::ConfirmCloseTab { save: false });
    assert!(state.editors.is_empty());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), on_disk);

    let _ = std::fs::remove_dir_all(root.parent().unwrap());
}

#[test]
fn binary_and_missing_files_report_errors() {
    let root = temp_copy("binary");
    std::fs::write(root.join("blob.bin"), [0u8, 1, 2, 3]).unwrap();
    let mut state = AppState::default();
    state.apply(Command::OpenProject(root.clone()));
    state.apply(Command::OpenFile(root.join("blob.bin")));
    assert!(state.status.error);
    assert!(state.status.activity.contains("binary"));
    state.apply(Command::OpenFile(root.join("nope.rs")));
    assert!(state.status.error);
    assert!(state.editors.is_empty());
    let _ = std::fs::remove_dir_all(root.parent().unwrap());
}
