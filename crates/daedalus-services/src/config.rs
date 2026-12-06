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
    pub vcs: VcsConfig,
    pub tools: ToolsConfig,
    pub plugins: PluginsConfig,
    pub lsp: LspConfig,
    pub file_templates: crate::file_templates::FileTemplatesConfig,
    pub new_project: NewProjectConfig,
    pub database: DatabaseConfig,
    pub keymap: KeymapConfig,
    pub updates: UpdatesConfig,
    pub recent_projects: Vec<RecentProject>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceConfig {
    /// UI zoom in percent.
    pub zoom_percent: u32,
    /// Theme name: a built-in ("Daedalus Dark") or a user theme file's name.
    pub theme: String,
    /// Font files for the UI and the editor; empty = bundled Inter /
    /// JetBrains Mono.
    pub ui_font: String,
    pub editor_font: String,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            zoom_percent: 100,
            theme: DEFAULT_THEME.into(),
            ui_font: String::new(),
            editor_font: String::new(),
        }
    }
}

pub const DEFAULT_THEME: &str = "Daedalus Dark";

/// When edited files are saved without Ctrl+S.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutoSave {
    #[default]
    Off,
    /// One second after the last edit.
    AfterDelay,
    /// When the IDE window loses focus.
    OnFocusLoss,
}

/// Settings › Keymap: shortcuts the user changed. Key: the action id
/// (`actions::action_id`); value: a chord like `Ctrl+Shift+K`, or empty to
/// remove the shortcut.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeymapConfig {
    pub overrides: std::collections::BTreeMap<String, String>,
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
    /// Editor text size in px (line height follows).
    pub font_size: u32,
    /// On save: strip trailing whitespace / end with a line break.
    pub trim_trailing_whitespace: bool,
    pub ensure_final_newline: bool,
    /// Line height in percent of the font size.
    pub line_spacing: u32,
    /// Draw dots for spaces and arrows for tabs.
    pub show_whitespace: bool,
    pub autosave: AutoSave,
}

impl Default for EditorConfig {
    fn default() -> Self {
        Self {
            tab_size: 4,
            insert_spaces: true,
            show_minimap: true,
            highlight_current_line: true,
            auto_completion: true,
            font_size: 13,
            trim_trailing_whitespace: false,
            ensure_final_newline: false,
            line_spacing: 150,
            show_whitespace: false,
            autosave: AutoSave::Off,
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
    /// Re-run the last run configuration after a file is saved.
    pub rerun_on_save: bool,
    /// Build › Build Project after a file is saved (when nothing re-runs).
    pub build_on_save: bool,
}

impl Default for BuildConfig {
    fn default() -> Self {
        Self {
            tool: BuildTool::Gradle,
            gradle_use_wrapper: true,
            gradle_offline: false,
            cargo_args: String::new(),
            rerun_on_save: true,
            build_on_save: false,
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

/// Settings › Tools › Updates; `last_check` and `skipped` are remembered
/// by the update window.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdatesConfig {
    /// Read the update feed once a day when the IDE starts.
    pub check_on_start: bool,
    /// Unix time of the last automatic check.
    pub last_check: u64,
    /// A version the user chose to skip: not offered again automatically.
    pub skipped: String,
}

impl Default for UpdatesConfig {
    fn default() -> Self {
        Self {
            check_on_start: true,
            last_check: 0,
            skipped: String::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolsConfig {
    /// Shell for the Terminal; empty means `$SHELL`, then zsh/bash.
    pub shell: String,
}

/// Settings › Language Servers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LspConfig {
    /// Language (display name) → server program tried first:
    /// `"Python" = "pylsp"`. Missing languages use the built-in order.
    pub preferred: std::collections::BTreeMap<String, String>,
}

impl LspConfig {
    pub fn preferred_for(&self, lang: crate::Language) -> Option<&str> {
        self.preferred
            .get(lang.server_family().display_name())
            .map(String::as_str)
    }
}

/// Database window: MySQL / MariaDB connections added by hand (passwords
/// are never saved).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DatabaseConfig {
    pub mysql: Vec<crate::mysql::MySqlConn>,
}

/// File › New Project choices remembered for next time.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NewProjectConfig {
    /// Parent folders projects were created in, newest first.
    pub recent_parents: Vec<PathBuf>,
    /// Language of the "New Project" entry ("Java").
    pub language: String,
    /// Build system label ("Gradle (Kotlin DSL)").
    pub build: String,
    pub jdk: String,
    pub open_in_new_window: bool,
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

    /// Like `from_toml`, but a setting that does not parse (a wrong type, a
    /// value an older or newer version wrote) falls back to its default on
    /// its own instead of taking every other setting, the theme included,
    /// with it. Returns the settings and the names of those reset
    /// (`editor.tab_size`). `Err` only when the text is not TOML at all.
    pub fn from_toml_lenient(text: &str) -> Result<(Self, Vec<String>), toml::de::Error> {
        if let Ok(c) = Self::from_toml(text) {
            return Ok((c, Vec::new()));
        }
        let table: toml::Table = text.parse()?;
        let parses = |v: toml::Table| toml::Value::Table(v).try_into::<Self>().is_ok();
        let mut good = toml::Table::new();
        let mut reset = Vec::new();
        for (key, value) in table {
            let alone = toml::Table::from_iter([(key.clone(), value.clone())]);
            if parses(alone) {
                good.insert(key, value);
                continue;
            }
            // A section: keep its good settings, reset only the bad ones.
            let toml::Value::Table(section) = value else {
                reset.push(key);
                continue;
            };
            let mut kept = toml::Table::new();
            for (k, v) in section {
                let one = toml::Table::from_iter([(
                    key.clone(),
                    toml::Value::Table(toml::Table::from_iter([(k.clone(), v.clone())])),
                )]);
                if parses(one) {
                    kept.insert(k, v);
                } else {
                    reset.push(format!("{key}.{k}"));
                }
            }
            good.insert(key, toml::Value::Table(kept));
        }
        // Settings that pass alone but not together: defaults for all.
        let c = toml::Value::Table(good)
            .try_into::<Self>()
            .unwrap_or_default();
        Ok((c, reset))
    }

    /// `load` with `from_toml_lenient`: the settings and those reset.
    pub fn load_lenient(path: &Path) -> io::Result<(Self, Vec<String>)> {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::from_toml_lenient(&text).map_err(io::Error::other),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok((Self::default(), Vec::new())),
            Err(e) => Err(e),
        }
    }

    /// Three-way merge for two windows sharing one settings file: starting
    /// from `base` (the file as this window last read or wrote it), keep
    /// every setting this window changed (`self`) and take every other one
    /// from `theirs` (the file now), so neither window undoes the other.
    pub fn merged(&self, base: &Self, theirs: &Self) -> Self {
        let table =
            |c: &Self| toml::Value::try_from(c).unwrap_or(toml::Value::Table(Default::default()));
        let merged = merge_value(Some(&table(base)), &table(self), Some(&table(theirs)));
        merged.try_into().unwrap_or_else(|_| self.clone())
    }

    /// Save atomically, creating the directory if needed: through a
    /// temporary file of this process only, synced before it replaces the
    /// settings, so a crash or a second window never leaves a cut-off file.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        use std::io::Write;
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(0);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = path.with_extension(format!("toml.{}.{n}.tmp", std::process::id()));
        let written = (|| {
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(self.to_toml().as_bytes())?;
            f.sync_all()
        })();
        if let Err(e) = written {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        std::fs::rename(&tmp, path).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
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
/// `%APPDATA%`, with an `Daedalus` subdirectory.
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

/// Persisted plugin switches.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PluginsConfig {
    /// Ids of switched-off plugins.
    #[serde(deserialize_with = "renamed_plugin_ids")]
    pub disabled: Vec<String>,
}

/// Plugin ids that were renamed: (old, new). Settings written by an older
/// version keep their switch under the new id.
const RENAMED_PLUGINS: &[(&str, &str)] = &[("live-view", "live-edit")];

fn renamed_plugin_ids<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let mut ids = Vec::<String>::deserialize(d)?;
    for id in &mut ids {
        if let Some((_, new)) = RENAMED_PLUGINS.iter().find(|(old, _)| id == old) {
            *id = (*new).to_owned();
        }
    }
    ids.sort_unstable();
    ids.dedup();
    Ok(ids)
}

impl PluginsConfig {
    pub fn is_enabled(&self, id: &str) -> bool {
        !self.disabled.iter().any(|d| d == id)
    }
}

/// Per key: unchanged from `base` → `theirs`, else `mine`; tables merge key
/// by key, so changes to different settings of one section both survive.
fn merge_value(
    base: Option<&toml::Value>,
    mine: &toml::Value,
    theirs: Option<&toml::Value>,
) -> toml::Value {
    use toml::Value;
    if let (Value::Table(m), Some(Value::Table(t))) = (mine, theirs) {
        let b = match base {
            Some(Value::Table(b)) => Some(b),
            _ => None,
        };
        let mut out = t.clone();
        for (k, mv) in m {
            let merged = merge_value(b.and_then(|b| b.get(k)), mv, t.get(k));
            out.insert(k.clone(), merged);
        }
        return Value::Table(out);
    }
    match theirs {
        Some(t) if base == Some(mine) => t.clone(),
        _ => mine.clone(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_switched_off_live_view_stays_off_as_live_edit() {
        let c: super::PluginsConfig =
            toml::from_str(r#"disabled = ["live-view", "lsp-go"]"#).unwrap();
        assert!(!c.is_enabled("live-edit"));
        assert!(!c.is_enabled("lsp-go"));
        assert!(c.is_enabled("live-view"));
    }

    use super::*;

    #[test]
    fn one_bad_setting_resets_only_itself() {
        let text =
            "[appearance]\ntheme = \"Solar\"\nzoom_percent = \"big\"\n\n[editor]\ntab_size = 8\n";
        assert!(Config::from_toml(text).is_err());
        let (c, reset) = Config::from_toml_lenient(text).unwrap();
        assert_eq!(c.appearance.theme, "Solar");
        assert_eq!(c.appearance.zoom_percent, 100);
        assert_eq!(c.editor.tab_size, 8);
        assert_eq!(reset, vec!["appearance.zoom_percent".to_owned()]);
        // Not TOML at all: still an error.
        assert!(Config::from_toml_lenient("[[[").is_err());
    }

    #[test]
    fn two_windows_keep_each_others_changes() {
        let base = Config::default();
        let mut mine = base.clone();
        mine.appearance.theme = "Solar".into();
        let mut theirs = base.clone();
        theirs.editor.tab_size = 2;
        theirs.appearance.zoom_percent = 125;
        let m = mine.merged(&base, &theirs);
        assert_eq!(m.appearance.theme, "Solar");
        assert_eq!(m.appearance.zoom_percent, 125);
        assert_eq!(m.editor.tab_size, 2);
        // Nothing changed elsewhere: mine as it is.
        assert_eq!(mine.merged(&base, &base), mine);
    }

    #[test]
    fn save_leaves_no_temporary_file() {
        let dir = std::env::temp_dir().join(format!("daedalus-cfg-tmp-{}", std::process::id()));
        let path = dir.join(CONFIG_FILE);
        Config::default().save(&path).unwrap();
        Config::default().save(&path).unwrap();
        let names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(
            names,
            vec![std::ffi::OsString::from(CONFIG_FILE)],
            "{names:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn toml_round_trip() {
        let mut c = Config::default();
        c.editor.tab_size = 2;
        c.editor.insert_spaces = false;
        c.build.tool = BuildTool::Maven;
        c.build.cargo_args = "--features fast".into();
        c.build.rerun_on_save = false;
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
        assert!(c.build.rerun_on_save);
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
