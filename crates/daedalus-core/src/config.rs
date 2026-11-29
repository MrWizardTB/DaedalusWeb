//! User settings, persisted as TOML in the user config directory.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const CONFIG_FILE: &str = "config.toml";
const MAX_RECENT: usize = 20;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub appearance: AppearanceConfig,
    pub editor: EditorConfig,
    pub build: BuildConfig,
    pub labyrinth: LabyrinthConfig,
    pub vcs: VcsConfig,
    pub tools: ToolsConfig,
    pub plugins: crate::plugins::PluginsConfig,
    pub recent_projects: Vec<RecentProject>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceConfig {
    /// UI zoom in percent.
    pub zoom_percent: u32,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self { zoom_percent: 100 }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EditorConfig {
    pub tab_size: u32,
    pub insert_spaces: bool,
    pub show_minimap: bool,
    pub highlight_current_line: bool,
    /// Completion pops up while typing (Ctrl+Space always works).
    pub auto_completion: bool,
    /// Edition builds: offer every language in New Project / New File,
    /// not just the edition's own.
    pub show_all_languages: bool,
}

impl Default for EditorConfig {
    fn default() -> Self {
        Self {
            tab_size: 4,
            insert_spaces: true,
            show_minimap: true,
            highlight_current_line: true,
            auto_completion: true,
            show_all_languages: false,
        }
    }
}

impl EditorConfig {
    /// Text inserted by the Tab key.
    pub fn indent_unit(&self) -> String {
        if self.insert_spaces {
            " ".repeat(self.tab_size.clamp(1, 16) as usize)
        } else {
            "\t".into()
        }
    }

    /// Status-bar label ("4 spaces" / "Tab").
    pub fn indent_label(&self) -> String {
        if self.insert_spaces {
            format!("{} spaces", self.tab_size)
        } else {
            "Tab".into()
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuildTool {
    #[default]
    Gradle,
    Maven,
    DaedalusNative,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BuildConfig {
    pub tool: BuildTool,
    pub gradle_use_wrapper: bool,
    pub gradle_offline: bool,
    /// Extra arguments for `cargo build` / `cargo run`.
    pub cargo_args: String,
}

impl Default for BuildConfig {
    fn default() -> Self {
        Self {
            tool: BuildTool::Gradle,
            gradle_use_wrapper: true,
            gradle_offline: false,
            cargo_args: String::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MazeEngine {
    #[default]
    ThreadSolver,
    Prim,
    Kruskal,
}

/// The "Daedalus Labyrinth" page from the Settings artboard. Runs get
/// these as `DAEDALUS_*` environment variables ([`LabyrinthConfig::env`]);
/// "Re-run on save" re-runs the last run configuration when a file is saved.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LabyrinthConfig {
    pub engine: MazeEngine,
    pub grid_width: u32,
    pub grid_height: u32,
    pub rerun_on_save: bool,
    pub show_dead_ends: bool,
    pub highlight_shortest_path: bool,
}

impl MazeEngine {
    /// Value of `DAEDALUS_MAZE_ENGINE`.
    pub fn env_value(self) -> &'static str {
        match self {
            Self::ThreadSolver => "thread-solver",
            Self::Prim => "prim",
            Self::Kruskal => "kruskal",
        }
    }
}

impl LabyrinthConfig {
    /// Environment every run gets, so maze programs can read the settings:
    /// `DAEDALUS_MAZE_ENGINE`, `DAEDALUS_GRID_WIDTH`, `DAEDALUS_GRID_HEIGHT`,
    /// `DAEDALUS_SHOW_DEAD_ENDS` and `DAEDALUS_HIGHLIGHT_PATH` (`1` / `0`).
    pub fn env(&self) -> Vec<(String, String)> {
        let flag = |b: bool| if b { "1" } else { "0" }.to_owned();
        vec![
            (
                "DAEDALUS_MAZE_ENGINE".into(),
                self.engine.env_value().into(),
            ),
            ("DAEDALUS_GRID_WIDTH".into(), self.grid_width.to_string()),
            ("DAEDALUS_GRID_HEIGHT".into(), self.grid_height.to_string()),
            ("DAEDALUS_SHOW_DEAD_ENDS".into(), flag(self.show_dead_ends)),
            (
                "DAEDALUS_HIGHLIGHT_PATH".into(),
                flag(self.highlight_shortest_path),
            ),
        ]
    }
}

impl Default for LabyrinthConfig {
    fn default() -> Self {
        Self {
            engine: MazeEngine::ThreadSolver,
            grid_width: 64,
            grid_height: 48,
            rerun_on_save: true,
            show_dead_ends: false,
            highlight_shortest_path: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VcsConfig {
    pub sign_off: bool,
    pub run_pre_commit: bool,
}

impl Default for VcsConfig {
    fn default() -> Self {
        Self {
            sign_off: false,
            run_pre_commit: true,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolsConfig {
    /// Shell for the Terminal; empty means `$SHELL`, then zsh/bash.
    pub shell: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentProject {
    pub path: PathBuf,
    pub name: String,
    /// Seconds since the Unix epoch.
    pub opened_at: u64,
}

impl Config {
    pub fn from_toml(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }

    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).expect("config always serialises")
    }

    /// Load from `path`; a missing file gives defaults.
    pub fn load(path: &Path) -> io::Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::from_toml(&text).map_err(io::Error::other),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    /// Save atomically, creating the directory if needed.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, self.to_toml())?;
        std::fs::rename(tmp, path)
    }

    /// Move `path` to the front of the recent-projects list.
    pub fn touch_recent(&mut self, path: &Path, name: &str, now: u64) {
        self.recent_projects.retain(|p| p.path != path);
        self.recent_projects.insert(
            0,
            RecentProject {
                path: path.to_path_buf(),
                name: name.to_owned(),
                opened_at: now,
            },
        );
        self.recent_projects.truncate(MAX_RECENT);
    }
}

/// Per-user config directory, hand-rolled (no extra dependency):
/// `$DAEDALUS_CONFIG_DIR`, else XDG / `~/Library/Application Support` /
/// `%APPDATA%`, with an `daedalusIDEA` subdirectory.
/// This edition's settings folder (`DAEDALUS_CONFIG_DIR` wins); see
/// [`crate::edition::Dirs`].
pub fn config_dir() -> Option<PathBuf> {
    crate::edition::Dirs::current().map(|d| d.config)
}

pub fn config_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join(CONFIG_FILE))
}

pub fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toml_round_trip() {
        let mut c = Config::default();
        c.editor.tab_size = 2;
        c.editor.insert_spaces = false;
        c.build.tool = BuildTool::Maven;
        c.build.cargo_args = "--features fast".into();
        c.labyrinth.grid_width = 80;
        c.tools.shell = "/bin/zsh".into();
        c.touch_recent(Path::new("/tmp/a"), "a", 10);
        c.touch_recent(Path::new("/tmp/b"), "b", 20);
        let text = c.to_toml();
        assert_eq!(Config::from_toml(&text).unwrap(), c);
    }

    #[test]
    fn missing_keys_fall_back_to_defaults() {
        let c = Config::from_toml("[editor]\ntab_size = 8\n").unwrap();
        assert_eq!(c.editor.tab_size, 8);
        assert!(c.editor.insert_spaces);
        assert_eq!(c.labyrinth, LabyrinthConfig::default());
        assert_eq!(Config::from_toml("").unwrap(), Config::default());
    }

    #[test]
    fn save_and_load_from_disk() {
        let dir = std::env::temp_dir().join(format!("daedalus-cfg-{}", std::process::id()));
        let path = dir.join("nested").join(CONFIG_FILE);
        assert_eq!(Config::load(&path).unwrap(), Config::default());
        let mut c = Config::default();
        c.vcs.sign_off = true;
        c.save(&path).unwrap();
        assert_eq!(Config::load(&path).unwrap(), c);
        std::fs::write(&path, "editor = 3").unwrap();
        assert!(Config::load(&path).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn recent_projects_dedupe_and_cap() {
        let mut c = Config::default();
        for i in 0..30 {
            c.touch_recent(Path::new(&format!("/p/{i}")), "x", i);
        }
        c.touch_recent(Path::new("/p/5"), "x", 99);
        assert_eq!(c.recent_projects.len(), MAX_RECENT);
        assert_eq!(c.recent_projects[0].path, Path::new("/p/5"));
        assert_eq!(
            c.recent_projects
                .iter()
                .filter(|p| p.path == Path::new("/p/5"))
                .count(),
            1
        );
    }

    #[test]
    fn indent_unit() {
        let mut e = EditorConfig::default();
        assert_eq!(e.indent_unit(), "    ");
        e.insert_spaces = false;
        assert_eq!(e.indent_unit(), "\t");
        assert_eq!(e.indent_label(), "Tab");
    }
}
