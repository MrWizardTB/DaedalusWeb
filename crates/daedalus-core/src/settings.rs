//! Settings registry: every editable setting with its page, label and kind.
//! The Settings dialog renders from it and Search Everywhere searches it.

use crate::config::{BuildTool, Config, MazeEngine};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SettingsPage {
    #[default]
    Appearance,
    Keymap,
    Editor,
    Build,
    Compiler,
    Gradle,
    Labyrinth,
    Plugins,
    VersionControl,
    Tools,
}

impl SettingsPage {
    /// Navigation order (children follow their parent).
    pub const ALL: [Self; 10] = [
        Self::Appearance,
        Self::Keymap,
        Self::Editor,
        Self::Build,
        Self::Compiler,
        Self::Gradle,
        Self::Labyrinth,
        Self::Plugins,
        Self::VersionControl,
        Self::Tools,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance & Behavior",
            Self::Keymap => "Keymap",
            Self::Editor => "Editor",
            Self::Build => "Build, Execution, Deployment",
            Self::Compiler => "Compiler",
            Self::Gradle => "Gradle",
            Self::Labyrinth => "Daedalus Labyrinth",
            Self::Plugins => "Plugins",
            Self::VersionControl => "Version Control",
            Self::Tools => "Tools",
        }
    }

    pub fn parent(self) -> Option<Self> {
        match self {
            Self::Compiler | Self::Gradle | Self::Labyrinth => Some(Self::Build),
            _ => None,
        }
    }

    /// "Build, Execution, Deployment › Gradle" style trail (artboard shows the
    /// Labyrinth page under Gradle).
    pub fn breadcrumb(self) -> String {
        match self {
            Self::Labyrinth => "Build, Execution, Deployment › Gradle".into(),
            p => match p.parent() {
                Some(parent) => parent.title().into(),
                None => String::new(),
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingKind {
    Bool,
    Int {
        min: i64,
        max: i64,
    },
    /// One of several labelled options.
    Choice(&'static [&'static str]),
    Text,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingValue {
    Bool(bool),
    Int(i64),
    Choice(usize),
    Text(String),
}

#[derive(Clone, Copy, Debug)]
pub struct SettingDef {
    pub id: &'static str,
    pub page: SettingsPage,
    /// Heading the setting is grouped under on its page.
    pub group: &'static str,
    pub label: &'static str,
    pub kind: SettingKind,
}

const BUILD_TOOLS: &[&str] = &["Gradle", "Maven", "Daedalus Native"];
const ENGINES: &[&str] = &["Thread solver", "Prim", "Kruskal"];

macro_rules! def {
    ($id:literal, $page:ident, $group:literal, $label:literal, $kind:expr) => {
        SettingDef {
            id: $id,
            page: SettingsPage::$page,
            group: $group,
            label: $label,
            kind: $kind,
        }
    };
}

use SettingKind::*;

pub static DEFS: &[SettingDef] = &[
    def!(
        "appearance.zoom",
        Appearance,
        "Zoom",
        "UI zoom (%)",
        Int { min: 50, max: 250 }
    ),
    def!(
        "editor.tab_size",
        Editor,
        "Indentation",
        "Tab size",
        Int { min: 1, max: 16 }
    ),
    def!(
        "editor.insert_spaces",
        Editor,
        "Indentation",
        "Insert spaces instead of tabs",
        Bool
    ),
    def!("editor.minimap", Editor, "Appearance", "Show minimap", Bool),
    def!(
        "editor.current_line",
        Editor,
        "Appearance",
        "Highlight current line",
        Bool
    ),
    def!(
        "editor.auto_completion",
        Editor,
        "Code Completion",
        "Show suggestions as you type",
        Bool
    ),
    def!(
        "editor.show_all_languages",
        Editor,
        "Languages",
        "Show all languages in New Project and New File",
        Bool
    ),
    def!(
        "build.tool",
        Labyrinth,
        "Build tool",
        "Build tool",
        Choice(BUILD_TOOLS)
    ),
    def!(
        "build.cargo_args",
        Compiler,
        "Cargo",
        "Extra cargo arguments",
        Text
    ),
    def!(
        "gradle.wrapper",
        Gradle,
        "Gradle",
        "Use the Gradle wrapper (gradlew)",
        Bool
    ),
    def!("gradle.offline", Gradle, "Gradle", "Offline mode", Bool),
    def!(
        "labyrinth.engine",
        Labyrinth,
        "Maze engine",
        "Maze engine",
        Choice(ENGINES)
    ),
    def!(
        "labyrinth.grid_width",
        Labyrinth,
        "Default grid size",
        "Grid width",
        Int { min: 2, max: 4096 }
    ),
    def!(
        "labyrinth.grid_height",
        Labyrinth,
        "Default grid size",
        "Grid height",
        Int { min: 2, max: 4096 }
    ),
    def!(
        "labyrinth.rerun",
        Labyrinth,
        "Options",
        "Re-run solver on every save",
        Bool
    ),
    def!(
        "labyrinth.dead_ends",
        Labyrinth,
        "Options",
        "Show dead ends in renderer",
        Bool
    ),
    def!(
        "labyrinth.shortest",
        Labyrinth,
        "Options",
        "Highlight shortest thread path",
        Bool
    ),
    def!(
        "vcs.sign_off",
        VersionControl,
        "Commit",
        "Sign-off commits by default",
        Bool
    ),
    def!(
        "vcs.pre_commit",
        VersionControl,
        "Commit",
        "Run pre-commit hooks",
        Bool
    ),
    def!(
        "tools.shell",
        Tools,
        "Terminal",
        "Shell path (empty: $SHELL)",
        Text
    ),
];

pub fn def(id: &str) -> Option<&'static SettingDef> {
    DEFS.iter().find(|d| d.id == id)
}

pub fn page_defs(page: SettingsPage) -> impl Iterator<Item = &'static SettingDef> {
    DEFS.iter().filter(move |d| d.page == page)
}

fn tool_index(t: BuildTool) -> usize {
    match t {
        BuildTool::Gradle => 0,
        BuildTool::Maven => 1,
        BuildTool::DaedalusNative => 2,
    }
}

fn engine_index(e: MazeEngine) -> usize {
    match e {
        MazeEngine::ThreadSolver => 0,
        MazeEngine::Prim => 1,
        MazeEngine::Kruskal => 2,
    }
}

impl Config {
    pub fn get(&self, id: &str) -> Option<SettingValue> {
        use SettingValue as V;
        Some(match id {
            "appearance.zoom" => V::Int(self.appearance.zoom_percent.into()),
            "editor.tab_size" => V::Int(self.editor.tab_size.into()),
            "editor.insert_spaces" => V::Bool(self.editor.insert_spaces),
            "editor.minimap" => V::Bool(self.editor.show_minimap),
            "editor.current_line" => V::Bool(self.editor.highlight_current_line),
            "editor.auto_completion" => V::Bool(self.editor.auto_completion),
            "editor.show_all_languages" => V::Bool(self.editor.show_all_languages),
            "build.tool" => V::Choice(tool_index(self.build.tool)),
            "build.cargo_args" => V::Text(self.build.cargo_args.clone()),
            "gradle.wrapper" => V::Bool(self.build.gradle_use_wrapper),
            "gradle.offline" => V::Bool(self.build.gradle_offline),
            "labyrinth.engine" => V::Choice(engine_index(self.labyrinth.engine)),
            "labyrinth.grid_width" => V::Int(self.labyrinth.grid_width.into()),
            "labyrinth.grid_height" => V::Int(self.labyrinth.grid_height.into()),
            "labyrinth.rerun" => V::Bool(self.labyrinth.rerun_on_save),
            "labyrinth.dead_ends" => V::Bool(self.labyrinth.show_dead_ends),
            "labyrinth.shortest" => V::Bool(self.labyrinth.highlight_shortest_path),
            "vcs.sign_off" => V::Bool(self.vcs.sign_off),
            "vcs.pre_commit" => V::Bool(self.vcs.run_pre_commit),
            "tools.shell" => V::Text(self.tools.shell.clone()),
            _ => return None,
        })
    }

    /// Set a value; ints are clamped to the setting's range. Returns false for
    /// an unknown id or a value of the wrong kind.
    pub fn set(&mut self, id: &str, value: SettingValue) -> bool {
        use SettingValue as V;
        let Some(d) = def(id) else {
            return false;
        };
        let value = match (d.kind, value) {
            (SettingKind::Int { min, max }, V::Int(n)) => V::Int(n.clamp(min, max)),
            (SettingKind::Choice(opts), V::Choice(i)) if i < opts.len() => V::Choice(i),
            (SettingKind::Bool, v @ V::Bool(_)) | (SettingKind::Text, v @ V::Text(_)) => v,
            _ => return false,
        };
        let int = |v: &V| match v {
            V::Int(n) => *n as u32,
            _ => 0,
        };
        let flag = |v: &V| matches!(v, V::Bool(true));
        let text = |v: &V| match v {
            V::Text(t) => t.clone(),
            _ => String::new(),
        };
        let choice = |v: &V| match v {
            V::Choice(i) => *i,
            _ => 0,
        };
        match id {
            "appearance.zoom" => self.appearance.zoom_percent = int(&value),
            "editor.tab_size" => self.editor.tab_size = int(&value),
            "editor.insert_spaces" => self.editor.insert_spaces = flag(&value),
            "editor.minimap" => self.editor.show_minimap = flag(&value),
            "editor.current_line" => self.editor.highlight_current_line = flag(&value),
            "editor.auto_completion" => self.editor.auto_completion = flag(&value),
            "editor.show_all_languages" => self.editor.show_all_languages = flag(&value),
            "build.tool" => {
                self.build.tool = [
                    BuildTool::Gradle,
                    BuildTool::Maven,
                    BuildTool::DaedalusNative,
                ][choice(&value)]
            }
            "build.cargo_args" => self.build.cargo_args = text(&value),
            "gradle.wrapper" => self.build.gradle_use_wrapper = flag(&value),
            "gradle.offline" => self.build.gradle_offline = flag(&value),
            "labyrinth.engine" => {
                self.labyrinth.engine = [
                    MazeEngine::ThreadSolver,
                    MazeEngine::Prim,
                    MazeEngine::Kruskal,
                ][choice(&value)]
            }
            "labyrinth.grid_width" => self.labyrinth.grid_width = int(&value),
            "labyrinth.grid_height" => self.labyrinth.grid_height = int(&value),
            "labyrinth.rerun" => self.labyrinth.rerun_on_save = flag(&value),
            "labyrinth.dead_ends" => self.labyrinth.show_dead_ends = flag(&value),
            "labyrinth.shortest" => self.labyrinth.highlight_shortest_path = flag(&value),
            "vcs.sign_off" => self.vcs.sign_off = flag(&value),
            "vcs.pre_commit" => self.vcs.run_pre_commit = flag(&value),
            "tools.shell" => self.tools.shell = text(&value),
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_def_round_trips_through_get_and_set() {
        let mut c = Config::default();
        for d in DEFS {
            let v = c
                .get(d.id)
                .unwrap_or_else(|| panic!("no getter for {}", d.id));
            let changed = match (&d.kind, v) {
                (SettingKind::Bool, SettingValue::Bool(b)) => SettingValue::Bool(!b),
                (SettingKind::Int { min, .. }, SettingValue::Int(_)) => SettingValue::Int(*min + 1),
                (SettingKind::Choice(o), SettingValue::Choice(i)) => {
                    SettingValue::Choice((i + 1) % o.len())
                }
                (SettingKind::Text, SettingValue::Text(t)) => SettingValue::Text(t + "x"),
                (k, v) => panic!("{} kind {k:?} but value {v:?}", d.id),
            };
            assert!(c.set(d.id, changed.clone()), "{}", d.id);
            assert_eq!(c.get(d.id), Some(changed), "{}", d.id);
        }
    }

    #[test]
    fn set_validates_kind_and_range() {
        let mut c = Config::default();
        assert!(!c.set("editor.tab_size", SettingValue::Bool(true)));
        assert!(!c.set("nope", SettingValue::Bool(true)));
        assert!(c.set("editor.tab_size", SettingValue::Int(999)));
        assert_eq!(c.editor.tab_size, 16);
        assert!(!c.set("build.tool", SettingValue::Choice(7)));
    }

    #[test]
    fn pages_have_titles_and_breadcrumbs() {
        assert_eq!(
            SettingsPage::Labyrinth.breadcrumb(),
            "Build, Execution, Deployment › Gradle"
        );
        assert_eq!(SettingsPage::Editor.breadcrumb(), "");
        assert!(page_defs(SettingsPage::Labyrinth).count() >= 6);
    }
}
