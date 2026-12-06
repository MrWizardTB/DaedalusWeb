//! The action table: one list that drives the menu bar, the keymap and
//! (from milestone 3) the "Actions" category of Search Everywhere.

use daedalus_core::build::BuildAction;
use daedalus_core::text_ops::{FindAction, LineOp};
use daedalus_core::{
    BookmarkAction, Command, DebugAction, EditorAction, FileAction, InsightAction, ProfilerAction,
    VcsAction, WindowId,
};
use egui::{Key, KeyboardShortcut, Modifiers};

#[derive(Clone, Debug)]
pub struct Action {
    pub label: &'static str,
    pub command: Command,
    pub shortcut: Option<KeyboardShortcut>,
    /// Free-form text shown instead of a key chord (e.g. "Shift Shift").
    pub shortcut_hint: Option<&'static str>,
}

#[derive(Clone, Debug)]
pub enum MenuEntry {
    Action(Action),
    Separator,
    Submenu(&'static str, Vec<MenuEntry>),
}

const CTRL: Modifiers = Modifiers::COMMAND;
const SHIFT: Modifiers = Modifiers::SHIFT;
const ALT: Modifiers = Modifiers::ALT;

const fn ks(modifiers: Modifiers, key: Key) -> Option<KeyboardShortcut> {
    Some(KeyboardShortcut::new(modifiers, key))
}

const fn or(a: Modifiers, b: Modifiers) -> Modifiers {
    Modifiers {
        alt: a.alt | b.alt,
        ctrl: a.ctrl | b.ctrl,
        shift: a.shift | b.shift,
        mac_cmd: a.mac_cmd | b.mac_cmd,
        command: a.command | b.command,
    }
}

fn act(label: &'static str, command: Command, shortcut: Option<KeyboardShortcut>) -> MenuEntry {
    MenuEntry::Action(Action {
        label,
        command,
        shortcut,
        shortcut_hint: None,
    })
}

/// A menu entry whose keys only work in one place (shown, not bound).
fn hinted(label: &'static str, command: Command, hint: &'static str) -> MenuEntry {
    MenuEntry::Action(Action {
        label,
        command,
        shortcut: None,
        shortcut_hint: Some(hint),
    })
}

fn window(label: &'static str, w: WindowId, shortcut: Option<KeyboardShortcut>) -> MenuEntry {
    act(label, Command::ShowWindow(w), shortcut)
}

/// Find Usages: Alt+F7, except on Linux, where desktops (Xfce, GNOME,
/// KDE) take Alt+F7 to move windows: Alt+Shift+7 there, as JetBrains'
/// XWin keymap does. The editor also matches the physical 7 key, so it
/// works on layouts where Shift+7 types `/` or `&`.
pub fn find_usages_key() -> Option<KeyboardShortcut> {
    if cfg!(target_os = "linux") {
        ks(or(ALT, SHIFT), Key::Num7)
    } else {
        ks(ALT, Key::F7)
    }
}

/// Edit › Line Operations (also the editor's Lines menu in Daedalus Pad).
pub fn line_ops() -> Vec<MenuEntry> {
    use LineOp::*;
    let key = |op| match op {
        Duplicate => ks(or(CTRL, SHIFT), Key::D),
        Delete => ks(CTRL, Key::Y),
        MoveUp => ks(or(ALT, SHIFT), Key::ArrowUp),
        MoveDown => ks(or(ALT, SHIFT), Key::ArrowDown),
        UpperCase => ks(or(CTRL, SHIFT), Key::U),
        _ => None,
    };
    let mut out = Vec::new();
    for (i, op) in [
        Duplicate,
        Delete,
        MoveUp,
        MoveDown,
        SortAscending,
        SortDescending,
        RemoveDuplicates,
        TrimTrailing,
        UpperCase,
        LowerCase,
        EndingsLf,
        EndingsCrLf,
    ]
    .into_iter()
    .enumerate()
    {
        if matches!(i, 4 | 8 | 10) {
            out.push(MenuEntry::Separator);
        }
        out.push(act(op.label(), Command::Lines(op), key(op)));
    }
    out
}

/// Default shortcut for opening a window.
pub fn window_shortcut(w: WindowId) -> Option<KeyboardShortcut> {
    use WindowId::*;
    match w {
        Project => ks(ALT, Key::Num1),
        Bookmarks => ks(ALT, Key::Num2),
        Run => ks(ALT, Key::Num4),
        Debugger => ks(ALT, Key::Num5),
        Problems => ks(ALT, Key::Num6),
        Structure => ks(ALT, Key::Num7),
        Profiler => ks(ALT, Key::Num8),
        VersionControl => ks(ALT, Key::Num9),
        Terminal => ks(ALT, Key::F12),
        Gradle => ks(or(CTRL, ALT), Key::G),
        Maven => ks(or(CTRL, ALT), Key::M),
        Database => ks(or(CTRL, ALT), Key::D),
        Website => ks(or(CTRL, ALT), Key::W),
        Settings => ks(or(CTRL, ALT), Key::S),
        ProjectStructure => ks(or(or(CTRL, ALT), SHIFT), Key::S),
        RunConfigurations => ks(or(ALT, SHIFT), Key::F10),
        Plugins => ks(or(or(CTRL, ALT), SHIFT), Key::P),
        Diff => ks(CTRL, Key::D),
        NewProject => ks(or(CTRL, ALT), Key::N),
        Welcome | Usages => None,
        SearchEverywhere => ks(or(CTRL, SHIFT), Key::A),
    }
}

/// The menu bar, top to bottom. Every window is reachable from here.
/// The menus, without tool windows this edition does not mount.
pub fn menu_bar() -> Vec<(&'static str, Vec<MenuEntry>)> {
    let overrides = overrides();
    all_menus()
        .into_iter()
        .map(|(name, entries)| (name, with_overrides(for_edition(entries), &overrides)))
        .collect()
}

static LIVE_EDIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Live Edit is a built-in plugin in every edition; its menu items and
/// buttons show while it is enabled in Plugins.
pub fn live_edit_available() -> bool {
    LIVE_EDIT.load(std::sync::atomic::Ordering::Relaxed)
}

/// Follow the Live Edit plugin's switch (once per frame), so turning it off
/// in Plugins hides it at once, in the cached menus too.
pub fn sync_live_edit(state: &daedalus_core::AppState) {
    let on = state
        .config
        .plugins
        .is_enabled(daedalus_core::plugins::LIVE_EDIT);
    LIVE_EDIT.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Drop `ShowWindow` entries for absent tool windows, then tidy separators.
fn for_edition(entries: Vec<MenuEntry>) -> Vec<MenuEntry> {
    let mut out: Vec<MenuEntry> = Vec::new();
    for e in entries {
        match e {
            MenuEntry::Action(a)
                if matches!(a.command, Command::ShowWindow(w)
                    if !w.in_edition()) => {}
            MenuEntry::Submenu(name, v) => out.push(MenuEntry::Submenu(name, for_edition(v))),
            MenuEntry::Separator
                if out.is_empty() || matches!(out.last(), Some(MenuEntry::Separator)) => {}
            other => out.push(other),
        }
    }
    if matches!(out.last(), Some(MenuEntry::Separator)) {
        out.pop();
    }
    out
}

/// File › New › Scratch File: the languages this edition runs; the first
/// gets Ctrl+Shift+N.
fn scratch_entries() -> Vec<MenuEntry> {
    use daedalus_core::scratch::SCRATCH_LANGS;
    let mut first = true;
    SCRATCH_LANGS
        .iter()
        .enumerate()
        .filter(|(_, l)| l.runs_here())
        .map(|(i, l)| {
            let key = if std::mem::take(&mut first) {
                ks(or(CTRL, SHIFT), Key::N)
            } else {
                None
            };
            act(l.label, Command::NewScratch(i), key)
        })
        .collect()
}

fn all_menus() -> Vec<(&'static str, Vec<MenuEntry>)> {
    use WindowId::*;
    let sc = window_shortcut;
    let tool_windows = vec![
        window("Project", Project, sc(Project)),
        window("Structure", Structure, sc(Structure)),
        window("Bookmarks", Bookmarks, sc(Bookmarks)),
        MenuEntry::Separator,
        window("Run", Run, sc(Run)),
        window("Terminal", Terminal, sc(Terminal)),
        window("Problems", Problems, sc(Problems)),
        window("Usages", Usages, sc(Usages)),
        window("Debug", Debugger, sc(Debugger)),
        window("Git", VersionControl, sc(VersionControl)),
        window("Profiler", Profiler, sc(Profiler)),
        MenuEntry::Separator,
        window("Gradle", Gradle, sc(Gradle)),
        window("Maven", Maven, sc(Maven)),
        window("Database", Database, sc(Database)),
        window("Website", Website, sc(Website)),
    ];
    vec![
        (
            "File",
            vec![
                MenuEntry::Submenu(
                    "New",
                    vec![
                        window("Project…", NewProject, sc(NewProject)),
                        MenuEntry::Separator,
                        hinted(
                            "File…",
                            Command::Files(FileAction::NewFile),
                            "Alt+Insert in Project",
                        ),
                        act("Directory…", Command::Files(FileAction::NewDirectory), None),
                        MenuEntry::Submenu("Scratch File", scratch_entries()),
                    ],
                ),
                window("New Project…", NewProject, sc(NewProject)),
                act("Open…", Command::OpenProjectDialog, ks(CTRL, Key::O)),
                act("Close Project", Command::CloseProject, None),
                MenuEntry::Separator,
                act("Save", Command::Save, ks(CTRL, Key::S)),
                act("Save All", Command::SaveAll, ks(or(CTRL, SHIFT), Key::S)),
                act("Close Tab", Command::CloseActiveTab, ks(CTRL, Key::W)),
                MenuEntry::Separator,
                hinted(
                    "Rename File…",
                    Command::Files(FileAction::Rename),
                    "Shift+F6 in Project",
                ),
                hinted(
                    "Delete File…",
                    Command::Files(FileAction::Delete),
                    "Delete in Project",
                ),
                act("Reload from Disk", Command::Files(FileAction::Reload), None),
                MenuEntry::Separator,
                window("Settings…", Settings, sc(Settings)),
                window("Project Structure…", ProjectStructure, sc(ProjectStructure)),
                MenuEntry::Separator,
                act("Exit", Command::Quit, ks(CTRL, Key::Q)),
            ],
        ),
        (
            "Edit",
            vec![
                act("Undo", Command::Edit(EditorAction::Undo), ks(CTRL, Key::Z)),
                act(
                    "Redo",
                    Command::Edit(EditorAction::Redo),
                    ks(or(CTRL, SHIFT), Key::Z),
                ),
                MenuEntry::Separator,
                act("Cut", Command::Cut, None),
                act("Copy", Command::Copy, None),
                act("Paste", Command::PasteFromClipboard, None),
                MenuEntry::Separator,
                act(
                    "Select All",
                    Command::Edit(EditorAction::SelectAll),
                    ks(CTRL, Key::A),
                ),
                MenuEntry::Separator,
                act(
                    "Find…",
                    Command::Find(FindAction::Open { replace: false }),
                    ks(CTRL, Key::F),
                ),
                act(
                    "Replace…",
                    Command::Find(FindAction::Open { replace: true }),
                    ks(CTRL, Key::H),
                ),
                act(
                    "Find Next",
                    Command::Find(FindAction::Next),
                    ks(Modifiers::NONE, Key::F3),
                ),
                act(
                    "Find Previous",
                    Command::Find(FindAction::Prev),
                    ks(SHIFT, Key::F3),
                ),
                act(
                    "Go to Line…",
                    Command::Find(FindAction::GoToLine),
                    ks(CTRL, Key::G),
                ),
                MenuEntry::Submenu("Line Operations", line_ops()),
            ],
        ),
        (
            "View",
            vec![
                MenuEntry::Submenu("Tool Windows", tool_windows),
                MenuEntry::Separator,
                act("Show Minimap", Command::ToggleMinimap, None),
                act(
                    "Maximize Tool Window",
                    Command::ToggleMaximizeBottom,
                    ks(or(CTRL, SHIFT), Key::Quote),
                ),
                act(
                    "Hide All Tool Windows",
                    Command::HideActiveToolWindows,
                    ks(SHIFT, Key::Escape),
                ),
            ],
        ),
        (
            "Navigate",
            vec![
                MenuEntry::Action(Action {
                    label: "Search Everywhere",
                    command: Command::ShowWindow(SearchEverywhere),
                    shortcut: None,
                    shortcut_hint: Some("Shift Shift"),
                }),
                window("Find Action…", SearchEverywhere, sc(SearchEverywhere)),
                MenuEntry::Separator,
                act("Next Tab", Command::NextTab, ks(ALT, Key::ArrowRight)),
                act("Previous Tab", Command::PrevTab, ks(ALT, Key::ArrowLeft)),
                MenuEntry::Separator,
                MenuEntry::Submenu(
                    "Bookmarks",
                    vec![
                        act(
                            "Toggle Bookmark",
                            Command::Bookmark(BookmarkAction::Toggle),
                            ks(Modifiers::NONE, Key::F11),
                        ),
                        MenuEntry::Action(Action {
                            label: "Toggle Numbered Bookmark",
                            command: Command::Bookmark(BookmarkAction::ToggleNumbered(1)),
                            shortcut: None,
                            shortcut_hint: Some("Ctrl+Shift+0…9"),
                        }),
                        MenuEntry::Action(Action {
                            label: "Go to Numbered Bookmark",
                            command: Command::Bookmark(BookmarkAction::Jump(1)),
                            shortcut: None,
                            shortcut_hint: Some("Ctrl+0…9"),
                        }),
                        MenuEntry::Separator,
                        window("Show Bookmarks", Bookmarks, None),
                    ],
                ),
            ],
        ),
        (
            "Code",
            vec![
                hinted(
                    "Code Completion",
                    Command::Insight(InsightAction::Complete),
                    "Ctrl+Space",
                ),
                hinted(
                    "Parameter Info",
                    Command::Insight(InsightAction::ParameterInfo),
                    "Ctrl+P",
                ),
                hinted(
                    "Go to Declaration",
                    Command::Insight(InsightAction::GotoDefinition(None)),
                    "Ctrl+B · Ctrl+Click",
                ),
                act(
                    "Find Usages",
                    Command::Insight(InsightAction::FindUsages),
                    find_usages_key(),
                ),
                hinted(
                    "Rename Symbol…",
                    Command::Insight(InsightAction::RenameSymbol),
                    "Shift+F6 in the editor",
                ),
                MenuEntry::Separator,
                act(
                    "Comment with Line Comment",
                    Command::Edit(EditorAction::ToggleLineComment),
                    ks(CTRL, Key::Slash),
                ),
                act(
                    "Comment with Block Comment",
                    Command::Edit(EditorAction::ToggleBlockComment),
                    ks(or(CTRL, SHIFT), Key::Slash),
                ),
                MenuEntry::Separator,
                act(
                    "Reformat File",
                    Command::ReformatFile,
                    ks(or(CTRL, ALT), Key::L),
                ),
                act("Lint Project", Command::LintProject, None),
                MenuEntry::Separator,
                window("File Structure", Structure, None),
                window("Inspect Code (Problems)", Problems, None),
            ],
        ),
        (
            "Build",
            vec![
                act(
                    "Build Project",
                    Command::Build(BuildAction::Build),
                    ks(CTRL, Key::F9),
                ),
                act(
                    "Rebuild Project",
                    Command::Build(BuildAction::Rebuild),
                    None,
                ),
                act("Clean Project", Command::Build(BuildAction::Clean), None),
                MenuEntry::Separator,
                act("Build and Run", Command::Run, ks(SHIFT, Key::F10)),
                act(
                    "Profile",
                    Command::Profiler(ProfilerAction::RunAndProfile),
                    None,
                ),
                window("Gradle", Gradle, None),
                window("Project Structure…", ProjectStructure, None),
            ],
        ),
        (
            "Run",
            vec![
                act("Run", Command::Run, ks(SHIFT, Key::F10)),
                act(
                    "Run Current File",
                    Command::RunCurrentFile,
                    ks(or(CTRL, SHIFT), Key::F10),
                ),
                act("Test Project", Command::TestProject, None),
                act(
                    "Live Edit in Browser",
                    Command::LiveEdit(None),
                    ks(or(CTRL, SHIFT), Key::L),
                ),
                act("Stop Live Edit", Command::StopLive, None),
                act(
                    "Debug",
                    Command::Debug(DebugAction::Start),
                    ks(SHIFT, Key::F9),
                ),
                MenuEntry::Separator,
                act(
                    "Resume",
                    Command::Debug(DebugAction::Continue),
                    ks(Modifiers::NONE, Key::F9),
                ),
                act("Pause", Command::Debug(DebugAction::Pause), None),
                act(
                    "Step Over",
                    Command::Debug(DebugAction::StepOver),
                    ks(Modifiers::NONE, Key::F8),
                ),
                act(
                    "Step Into",
                    Command::Debug(DebugAction::StepInto),
                    ks(Modifiers::NONE, Key::F7),
                ),
                act(
                    "Step Out",
                    Command::Debug(DebugAction::StepOut),
                    ks(SHIFT, Key::F8),
                ),
                act("Stop Debugging", Command::Debug(DebugAction::Stop), None),
                act(
                    "Toggle Breakpoint",
                    Command::Debug(DebugAction::ToggleAtCaret),
                    ks(CTRL, Key::F8),
                ),
                act("Stop", Command::Stop, ks(CTRL, Key::F2)),
                MenuEntry::Separator,
                window(
                    "Edit Configurations…",
                    RunConfigurations,
                    sc(RunConfigurations),
                ),
                window("Profile", Profiler, None),
            ],
        ),
        (
            "Git",
            vec![
                act(
                    "Commit…",
                    Command::ShowWindow(VersionControl),
                    ks(CTRL, Key::K),
                ),
                window("Compare with HEAD", Diff, sc(Diff)),
                MenuEntry::Separator,
                act("Pull", Command::Vcs(VcsAction::Pull), ks(CTRL, Key::T)),
                act(
                    "Push…",
                    Command::Vcs(VcsAction::Push),
                    ks(or(CTRL, SHIFT), Key::K),
                ),
                act("Fetch", Command::Vcs(VcsAction::Fetch), None),
                act("Clone…", Command::Vcs(VcsAction::CloneOpen), None),
                MenuEntry::Separator,
                act("Refresh Status", Command::Vcs(VcsAction::Refresh), None),
            ],
        ),
        (
            "Tools",
            vec![
                window("Terminal", Terminal, None),
                window("Database", Database, None),
                MenuEntry::Separator,
                window("Plugins…", Plugins, sc(Plugins)),
            ],
        ),
        (
            "Window",
            vec![
                window("Welcome Screen", Welcome, None),
                act("Next Tab", Command::NextTab, None),
                act("Previous Tab", Command::PrevTab, None),
            ],
        ),
        (
            "Help",
            vec![
                window("Find Action…", SearchEverywhere, None),
                MenuEntry::Separator,
                act(
                    "Check for Updates…",
                    Command::CheckForUpdates { manual: true },
                    None,
                ),
            ],
        ),
    ]
}

// ---- user keymap ---------------------------------------------------------------

static OVERRIDES: std::sync::RwLock<std::collections::BTreeMap<String, String>> =
    std::sync::RwLock::new(std::collections::BTreeMap::new());

/// Settings › Keymap: the user's shortcuts (see `KeymapConfig`). The app
/// sets them when the config changes; menus and [`keymap`] use them.
pub fn set_overrides(map: &std::collections::BTreeMap<String, String>) {
    *OVERRIDES.write().unwrap_or_else(|e| e.into_inner()) = map.clone();
}

fn overrides() -> std::collections::BTreeMap<String, String> {
    OVERRIDES.read().unwrap_or_else(|e| e.into_inner()).clone()
}

static RECORDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Settings › Keymap is waiting for a key chord; the app then leaves
/// shortcuts alone.
pub fn recording() -> bool {
    RECORDING.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_recording(on: bool) {
    RECORDING.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Stable id of an action for the keymap file (`ShowWindow(Settings)`).
pub fn action_id(command: &Command) -> String {
    format!("{command:?}")
}

/// The shortcut an action has with `overrides` applied.
pub fn effective_shortcut(
    a: &Action,
    overrides: &std::collections::BTreeMap<String, String>,
) -> Option<KeyboardShortcut> {
    match overrides.get(&action_id(&a.command)) {
        Some(chord) => parse_chord(chord),
        None => a.shortcut,
    }
}

fn with_overrides(
    entries: Vec<MenuEntry>,
    overrides: &std::collections::BTreeMap<String, String>,
) -> Vec<MenuEntry> {
    if overrides.is_empty() {
        return entries;
    }
    entries
        .into_iter()
        .map(|e| match e {
            MenuEntry::Action(mut a) => {
                if overrides.contains_key(&action_id(&a.command)) {
                    a.shortcut = effective_shortcut(&a, overrides);
                    a.shortcut_hint = None;
                }
                MenuEntry::Action(a)
            }
            MenuEntry::Submenu(n, inner) => MenuEntry::Submenu(n, with_overrides(inner, overrides)),
            MenuEntry::Separator => MenuEntry::Separator,
        })
        .collect()
}

/// `Ctrl+Shift+K` (also `Cmd`, `Alt`/`Option`, `Shift`; key names as egui
/// spells them: `K`, `F10`, `Enter`, `Slash`, …).
pub fn parse_chord(s: &str) -> Option<KeyboardShortcut> {
    let mut m = Modifiers::NONE;
    let mut key = None;
    for part in s.split('+').map(str::trim) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "cmd" | "command" | "⌘" => m = or(m, CTRL),
            "alt" | "option" | "⌥" => m = or(m, ALT),
            "shift" | "⇧" => m = or(m, SHIFT),
            "" => return None,
            _ if key.is_none() => key = Some(Key::from_name(part)?),
            _ => return None,
        }
    }
    Some(KeyboardShortcut::new(m, key?))
}

/// The text [`parse_chord`] reads back.
pub fn format_chord(k: &KeyboardShortcut) -> String {
    let m = k.modifiers;
    let mut out = String::new();
    if m.command || m.ctrl || m.mac_cmd {
        out.push_str("Ctrl+");
    }
    if m.alt {
        out.push_str("Alt+");
    }
    if m.shift {
        out.push_str("Shift+");
    }
    out.push_str(k.logical_key.name());
    out
}

/// Every action reachable from the menu, flattened (used by the keymap and
/// Search Everywhere).
pub fn all_actions() -> Vec<Action> {
    fn walk(entries: Vec<MenuEntry>, out: &mut Vec<Action>) {
        for e in entries {
            match e {
                MenuEntry::Action(a) => out.push(a),
                MenuEntry::Submenu(_, inner) => walk(inner, out),
                MenuEntry::Separator => {}
            }
        }
    }
    let mut out = Vec::new();
    for (_, entries) in menu_bar() {
        walk(entries, &mut out);
    }
    out
}

/// Global shortcuts, deduplicated, most specific (most modifiers) first so
/// e.g. Ctrl+Shift+S wins over Ctrl+S.
pub fn keymap() -> Vec<(KeyboardShortcut, Command)> {
    let mut out: Vec<(KeyboardShortcut, Command)> = Vec::new();
    for a in all_actions() {
        if let Some(s) = a.shortcut
            && !out.iter().any(|(k, _)| *k == s)
        {
            out.push((s, a.command));
        }
    }
    // Numbered bookmarks: Ctrl+Shift+digit sets, Ctrl+digit jumps.
    const DIGITS: [Key; 10] = [
        Key::Num0,
        Key::Num1,
        Key::Num2,
        Key::Num3,
        Key::Num4,
        Key::Num5,
        Key::Num6,
        Key::Num7,
        Key::Num8,
        Key::Num9,
    ];
    for (d, key) in DIGITS.into_iter().enumerate() {
        let d = d as u8;
        out.push((
            KeyboardShortcut::new(or(CTRL, SHIFT), key),
            Command::Bookmark(BookmarkAction::ToggleNumbered(d)),
        ));
        out.push((
            KeyboardShortcut::new(CTRL, key),
            Command::Bookmark(BookmarkAction::Jump(d)),
        ));
    }
    // F5 also runs the current file (the menu shows Ctrl+Shift+F10).
    if let Some(f5) = ks(Modifiers::NONE, Key::F5)
        && !out.iter().any(|(k, _)| *k == f5)
    {
        out.push((f5, Command::RunCurrentFile));
    }
    // Windows that only have a shortcut (no menu entry carrying it).
    let user = overrides();
    for w in WindowId::ALL {
        if let Some(s) = window_shortcut(w)
            && !user.contains_key(&action_id(&Command::ShowWindow(w)))
            && !out.iter().any(|(k, _)| *k == s)
        {
            out.push((s, Command::ShowWindow(w)));
        }
    }
    // Shift+/ arrives as `?` on US-style layouts.
    out.push((
        KeyboardShortcut::new(or(CTRL, SHIFT), Key::Questionmark),
        Command::Edit(EditorAction::ToggleBlockComment),
    ));
    let weight = |m: Modifiers| m.alt as u8 + m.shift as u8 + (m.command || m.ctrl) as u8;
    out.sort_by_key(|(k, _)| std::cmp::Reverse(weight(k.modifiers)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_window_is_in_the_menu() {
        let actions = all_actions();
        // Windows an edition does not mount are left out of its menus.
        for w in WindowId::ALL.into_iter().filter(|w| w.in_edition()) {
            assert!(
                actions.iter().any(|a| a.command == Command::ShowWindow(w)),
                "{w:?} missing from the menu bar"
            );
        }
    }

    #[test]
    fn chords_round_trip() {
        for c in [
            "Ctrl+Shift+K",
            "Alt+F12",
            "Ctrl+Alt+Shift+P",
            "F5",
            "Ctrl+Slash",
        ] {
            let k = parse_chord(c).unwrap_or_else(|| panic!("{c}"));
            assert_eq!(format_chord(&k), c);
        }
        assert_eq!(parse_chord("Ctrl+"), None);
        assert_eq!(parse_chord("Ctrl+K+L"), None);
        assert_eq!(parse_chord("Hyper+K"), None);
    }

    #[test]
    fn keymap_has_no_duplicate_chords() {
        let map = keymap();
        for (i, (a, _)) in map.iter().enumerate() {
            assert!(map[i + 1..].iter().all(|(b, _)| a != b));
        }
        assert!(
            map.iter()
                .any(|(_, c)| *c == Command::ShowWindow(WindowId::Settings))
        );
        // Ctrl+Shift+/ is checked before Ctrl+/ (egui ignores extra Shift).
        let pos = |c: &Command| map.iter().position(|(_, x)| x == c).unwrap();
        assert!(
            pos(&Command::Edit(EditorAction::ToggleBlockComment))
                < pos(&Command::Edit(EditorAction::ToggleLineComment))
        );
    }
}
