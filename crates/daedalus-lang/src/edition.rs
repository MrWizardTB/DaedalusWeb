//! Which IDE edition this binary is, and where it keeps its data.
//!
//! One `edition-<slug>` Cargo feature picks an edition at compile time (see
//! `build.rs` and `packaging/editions.tsv`); no feature is the all-languages
//! development build.
//!
//! Isolation, per edition:
//! 1. Config + UI state: `<os config>/daedalus-<slug>/` (`DAEDALUS_CONFIG_DIR` wins).
//!    The old `daedalusIDEA-<slug>` folders are moved there on first start.
//! 2. Data + toolchains: `<os data>/daedalus-<slug>/{servers,toolchains}/`
//!    (`DAEDALUS_SERVERS_DIR` / `DAEDALUS_TOOLCHAINS_DIR` win).
//! 3. Child processes (Run, Terminal, LSP, DAP, profiler): [`child_vars`] —
//!    vault bin folders first on `PATH`, tool homes pointed into the vault
//!    when that toolchain is installed there, package caches per edition.
//! 4. Project files: `.daedalus/<slug>/…`, reading the shared `.daedalus/…`
//!    until the edition first saves its own.
//! 5. IPC: the IDE has no single-instance lock or socket; each launch is its
//!    own process, so editions cannot take over each other's windows.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// One row of `packaging/editions.tsv`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditionInfo {
    pub id: u8,
    pub slug: &'static str,
    pub product: &'static str,
    pub app_id: &'static str,
    pub accent_hex: &'static str,
    /// Language display names offered (New Project / New File); empty = all.
    pub languages: &'static [&'static str],
    /// Optional tool windows: `gradle`, `maven`, `database`.
    pub tool_windows: &'static [&'static str],
    pub summary: &'static str,
}

impl EditionInfo {
    /// Folder name under the OS config / data / cache directories.
    pub fn dir_name(&self) -> String {
        format!("daedalus-{}", self.slug)
    }
}

include!(concat!(env!("OUT_DIR"), "/edition_gen.rs"));

/// This binary's edition; `None` for the all-languages build.
pub fn current() -> Option<&'static EditionInfo> {
    EDITIONS
        .iter()
        .find(|e| e.id == EDITION_ID && EDITION_ID != 0)
}

/// Window title prefix and launcher name.
pub fn product_name() -> &'static str {
    PRODUCT_NAME
}

// ---- 1 + 2: folders ------------------------------------------------------------

/// Where an edition keeps its data on this machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dirs {
    pub config: PathBuf,
    pub data: PathBuf,
    pub cache: PathBuf,
    pub servers: PathBuf,
    pub toolchains: PathBuf,
}

impl Dirs {
    /// Folders for the edition stored as `dir_name`, given an environment
    /// lookup (`std::env::var_os` in the app, a map in tests). `None` when
    /// the OS base folders are unknown (no HOME / APPDATA).
    pub fn resolve(dir_name: &str, env: &dyn Fn(&str) -> Option<OsString>) -> Option<Dirs> {
        let var = |k: &str| env(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        let home = var("HOME").or_else(|| var("USERPROFILE"));
        let (config_base, data_base, cache_base) = if cfg!(target_os = "windows") {
            let local = var("LOCALAPPDATA");
            (
                var("APPDATA"),
                local.clone(),
                local.map(|l| l.join(dir_name)),
            )
        } else if cfg!(target_os = "macos") {
            let support = home.as_ref().map(|h| h.join("Library/Application Support"));
            (
                support.clone(),
                support,
                home.as_ref().map(|h| h.join("Library/Caches")),
            )
        } else {
            (
                var("XDG_CONFIG_HOME").or_else(|| home.as_ref().map(|h| h.join(".config"))),
                var("XDG_DATA_HOME").or_else(|| home.as_ref().map(|h| h.join(".local/share"))),
                var("XDG_CACHE_HOME").or_else(|| home.as_ref().map(|h| h.join(".cache"))),
            )
        };
        // Windows keeps the cache inside the edition's LocalAppData folder.
        let cache_leaf = if cfg!(target_os = "windows") {
            "cache"
        } else {
            dir_name
        };
        // Any set DAEDALUS_CONFIG_DIR wins (as before editions existed).
        let config = env("DAEDALUS_CONFIG_DIR")
            .map(PathBuf::from)
            .or_else(|| config_base.map(|b| b.join(dir_name)))?;
        let data = var("DAEDALUS_DATA_DIR").or_else(|| data_base.map(|b| b.join(dir_name)))?;
        let cache = var("DAEDALUS_CACHE_DIR").or_else(|| cache_base.map(|b| b.join(cache_leaf)))?;
        Some(Dirs {
            servers: var("DAEDALUS_SERVERS_DIR").unwrap_or_else(|| data.join("servers")),
            toolchains: var("DAEDALUS_TOOLCHAINS_DIR").unwrap_or_else(|| data.join("toolchains")),
            config,
            data,
            cache,
        })
    }

    /// This binary's folders, from the real environment.
    pub fn current() -> Option<Dirs> {
        Self::resolve(DEFAULT_CONFIG_DIR, &|k| std::env::var_os(k))
    }

    /// Create the config, data and cache folders, private to the user (0700
    /// on Unix; Windows per-user AppData is already private). Folders moved
    /// with a `DAEDALUS_*_DIR` variable are created but keep their mode, so
    /// pointing one at a shared folder never locks others out of it.
    pub fn make_private(
        &self,
        dir_name: &str,
        env: &dyn Fn(&str) -> Option<OsString>,
    ) -> std::io::Result<()> {
        let defaults = Self::resolve(dir_name, &|k| {
            if k.starts_with("DAEDALUS_") {
                None
            } else {
                env(k)
            }
        });
        for (dir, default) in [
            (&self.config, defaults.as_ref().map(|d| &d.config)),
            (&self.data, defaults.as_ref().map(|d| &d.data)),
            (&self.cache, defaults.as_ref().map(|d| &d.cache)),
        ] {
            std::fs::create_dir_all(dir)?;
            #[cfg(unix)]
            if default == Some(dir) {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
            }
            #[cfg(not(unix))]
            let _ = default;
        }
        Ok(())
    }

    /// [`Dirs::make_private`] for this binary's folders, after moving the
    /// folders of the old name there once.
    pub fn make_current_private() -> std::io::Result<()> {
        let env = |k: &str| std::env::var_os(k);
        match Self::current() {
            Some(d) => {
                if let Some(old) = Self::resolve(LEGACY_DIR, &env) {
                    d.adopt(&old);
                }
                d.make_private(DEFAULT_CONFIG_DIR, &env)
            }
            None => Ok(()),
        }
    }

    /// Move each of `old`'s folders here when this one does not exist yet
    /// (the rename from `daedalusIDEA-<slug>`). Folders already in place,
    /// missing old ones and failed moves are left as they are.
    pub fn adopt(&self, old: &Dirs) {
        for (from, to) in [
            (&old.config, &self.config),
            (&old.data, &self.data),
            (&old.cache, &self.cache),
        ] {
            if from != to && from.is_dir() && !to.exists() {
                if let Some(parent) = to.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = std::fs::rename(from, to);
            }
        }
    }
}

// ---- 3: child-process environment ----------------------------------------------

/// Tool homes that move into the vault when `toolchains/<dir>` exists.
/// (variable, folder under `toolchains/`, its bin folder or "" for none)
pub const VAULT_HOMES: &[(&str, &str, &str)] = &[
    ("CARGO_HOME", "cargo", "bin"),
    ("RUSTUP_HOME", "rustup", ""),
    ("JAVA_HOME", "jdk", "bin"),
    (
        "VIRTUAL_ENV",
        "venv",
        if cfg!(windows) { "Scripts" } else { "bin" },
    ),
    ("GOPATH", "go", "bin"),
    ("GEM_HOME", "gems", "bin"),
    ("DOTNET_ROOT", "dotnet", "."),
    ("LUAROCKS_TREE", "luarocks", "bin"),
    ("OPAMROOT", "opam", ""),
    ("npm_config_prefix", "npm-global", "bin"),
];

/// Pure caches: always per edition in an edition build (re-downloading is
/// the only cost). Gradle/Maven/Cargo homes are left alone unless vaulted,
/// because they also hold the user's credentials and settings.
const CACHE_VARS: &[(&str, &str)] = &[
    ("npm_config_cache", "npm"),
    ("PIP_CACHE_DIR", "pip"),
    ("UV_CACHE_DIR", "uv"),
    ("GOCACHE", "go-build"),
    ("GOMODCACHE", "go-mod"),
    // Everything else that caches under XDG (TypeScript typings, clangd,
    // pre-commit, …) instead of the shared ~/.cache. Linux/BSD only.
    ("XDG_CACHE_HOME", "xdg"),
];

/// Variables for child processes, and vault folders to put first on `PATH`.
pub type ChildEnv = (Vec<(String, OsString)>, Vec<PathBuf>);

/// Extra variables for every child process of an edition build, and the
/// vault folders to put first on `PATH`. Empty for the all-languages build.
/// `exists` says whether a folder exists (injectable for tests).
pub fn child_env(
    edition: Option<&EditionInfo>,
    dirs: &Dirs,
    exists: &dyn Fn(&Path) -> bool,
) -> ChildEnv {
    let Some(e) = edition else {
        return (Vec::new(), Vec::new());
    };
    let mut vars = vec![("DAEDALUS_EDITION".to_string(), OsString::from(e.slug))];
    let mut bins = vec![dirs.toolchains.join("bin"), dirs.servers.join("bin")];
    for (var, sub, bin) in VAULT_HOMES {
        let home = dirs.toolchains.join(sub);
        if exists(&home) {
            vars.push((var.to_string(), home.clone().into_os_string()));
            if !bin.is_empty() {
                bins.push(if *bin == "." { home } else { home.join(bin) });
            }
        }
    }
    for (var, sub) in CACHE_VARS {
        vars.push((var.to_string(), dirs.cache.join(sub).into_os_string()));
    }
    bins.retain(|b| exists(b));
    (vars, bins)
}

static CHILD_ENV: std::sync::RwLock<Option<&'static ChildEnv>> = std::sync::RwLock::new(None);

/// [`child_env`] for this binary, computed once (again after
/// [`refresh_child_env`]).
pub fn current_child_env() -> &'static ChildEnv {
    if let Some(env) = *CHILD_ENV.read().unwrap_or_else(|e| e.into_inner()) {
        return env;
    }
    let env: &'static ChildEnv = Box::leak(Box::new(match Dirs::current() {
        Some(d) => child_env(current(), &d, &|p| p.is_dir()),
        None => (Vec::new(), Vec::new()),
    }));
    *CHILD_ENV.write().unwrap_or_else(|e| e.into_inner()) = Some(env);
    env
}

/// Recompute [`current_child_env`] on next use, after a toolchain was
/// installed into the vault (a few hundred bytes leak per call; rare).
pub fn refresh_child_env() {
    *CHILD_ENV.write().unwrap_or_else(|e| e.into_inner()) = None;
}

// ---- 4: project files ----------------------------------------------------------

/// The project folder this edition writes to: `.daedalus/<slug>` (or
/// `.daedalus` in the all-languages build).
pub fn project_dir_for(root: &Path, slug: &str) -> PathBuf {
    let base = root.join(".daedalus");
    if slug.is_empty() {
        base
    } else {
        base.join(slug)
    }
}

pub fn project_dir(root: &Path) -> PathBuf {
    project_dir_for(root, EDITION_SLUG)
}

/// (read, write) paths of project file `name` for edition `slug`: read the
/// edition's own copy, else the shared `.daedalus/<name>` (written by
/// templates and the all-languages build); always write the edition's own.
pub fn project_file_for(root: &Path, slug: &str, name: &str) -> (PathBuf, PathBuf) {
    let own = project_dir_for(root, slug).join(name);
    let shared = root.join(".daedalus").join(name);
    let read = if own.exists() || !shared.exists() {
        own.clone()
    } else {
        shared
    };
    (read, own)
}

pub fn project_file(root: &Path, name: &str) -> (PathBuf, PathBuf) {
    project_file_for(root, EDITION_SLUG, name)
}

// ---- curation ------------------------------------------------------------------

/// Whether this edition offers `language` (a display name). The edition's
/// list is a hard boundary: nothing outside it is offered, detected, run,
/// debugged or served. Everything is offered in the all-languages build.
pub fn offers_language_in(e: Option<&EditionInfo>, language: &str) -> bool {
    e.is_none_or(|e| e.languages.is_empty() || e.languages.contains(&language))
}

pub fn offers_language(language: &str) -> bool {
    offers_language_in(language_edition(), language)
}

/// The edition whose languages apply: the binary's own, unless a unit
/// test overrode it on its thread ([`as_edition`], [`all_languages`]).
/// This crate's own unit tests start with every language.
pub fn language_edition() -> Option<&'static EditionInfo> {
    if let Some(o) = OVERRIDE.with(std::cell::Cell::get) {
        return o;
    }
    #[cfg(test)]
    return None;
    #[cfg(not(test))]
    current()
}

thread_local! {
    /// `Some(x)`: this thread acts as edition `x` (`None` = all languages).
    static OVERRIDE: std::cell::Cell<Option<Option<&'static EditionInfo>>> =
        const { std::cell::Cell::new(None) };
}

/// Restores the previous override when dropped.
#[doc(hidden)]
pub struct OverrideGuard(Option<Option<&'static EditionInfo>>);

impl Drop for OverrideGuard {
    fn drop(&mut self) {
        OVERRIDE.with(|c| c.set(self.0));
    }
}

/// Tests only: every language is offered on this thread until the guard
/// drops (shared code exercised beyond this edition's languages).
#[doc(hidden)]
pub fn all_languages() -> OverrideGuard {
    OverrideGuard(OVERRIDE.with(|c| c.replace(Some(None))))
}

/// Tests only: run `f` as if this binary were edition `slug`.
#[doc(hidden)]
pub fn as_edition<R>(slug: &str, f: impl FnOnce() -> R) -> R {
    let e = EDITIONS.iter().find(|e| e.slug == slug).expect("edition");
    let _g = OverrideGuard(OVERRIDE.with(|c| c.replace(Some(Some(e)))));
    f()
}

/// Whether a language list applies at all (false in the all-languages build).
pub fn is_curated() -> bool {
    language_edition().is_some_and(|e| !e.languages.is_empty())
}

/// The edition id the language gate uses (0 = all languages), for caches.
pub fn language_edition_id() -> u8 {
    language_edition().map_or(0, |e| e.id)
}

/// Whether `lang` belongs to edition `e`. Plain text belongs to every one.
pub fn allows_in(e: Option<&EditionInfo>, lang: crate::Language) -> bool {
    lang == crate::Language::PlainText || offers_language_in(e, lang.display_name())
}

/// Whether `lang` belongs to this edition; see [`offers_language_in`].
pub fn allows(lang: crate::Language) -> bool {
    allows_in(language_edition(), lang)
}

/// Whether any of `langs` belongs to this edition (tools shared by several
/// languages, such as gdb or Gradle).
pub fn allows_any(langs: &[crate::Language]) -> bool {
    langs.iter().any(|&l| allows(l))
}

/// Whether the optional tool window `key` (`gradle`, `maven`,
/// `database`) is mounted in this edition.
pub fn tool_window_mounted(key: &str) -> bool {
    TOOL_WINDOWS.contains(&key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_complete_and_unique() {
        // One entry per row of the table (scripts/make-edition adds rows).
        let rows = include_str!("../../../packaging/editions.tsv")
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .count();
        assert_eq!(EDITIONS.len(), rows);
        assert!(EDITIONS.len() >= 11);
        for (i, a) in EDITIONS.iter().enumerate() {
            assert_eq!(a.id as usize, i + 1);
            for b in &EDITIONS[i + 1..] {
                assert_ne!(a.slug, b.slug);
                assert_ne!(a.app_id, b.app_id);
                assert_ne!(a.product, b.product);
            }
            // Every listed language exists, so filters never hide everything.
            for l in a.languages {
                assert!(
                    crate::Language::every().any(|x| x.display_name() == *l),
                    "{}: {l}",
                    a.slug
                );
            }
        }
    }

    #[test]
    fn folder_names_and_the_legacy_move() {
        if EDITION_ID == 0 {
            assert_eq!(DEFAULT_CONFIG_DIR, "daedalus");
            assert_eq!(LEGACY_DIR, "daedalusIDEA");
            assert!(current().is_none());
            assert_eq!(project_dir(Path::new("/p")), Path::new("/p/.daedalus"));
            assert!(offers_language("Zig"));
        }
    }

    #[test]
    fn old_folders_are_moved_once() {
        let root = std::env::temp_dir().join(format!("dd-adopt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let home = root.clone().into_os_string();
        let env = |k: &str| (k == "HOME").then(|| home.clone());
        let old = Dirs::resolve("daedalusIDEA-x", &env).unwrap();
        let new = Dirs::resolve("daedalus-x", &env).unwrap();
        std::fs::create_dir_all(&old.config).unwrap();
        std::fs::write(old.config.join("config.toml"), "kept").unwrap();
        new.adopt(&old);
        assert_eq!(
            std::fs::read_to_string(new.config.join("config.toml")).unwrap(),
            "kept"
        );
        assert!(!old.config.exists());
        // Never over an existing folder.
        std::fs::create_dir_all(&old.config).unwrap();
        std::fs::write(old.config.join("config.toml"), "stale").unwrap();
        new.adopt(&old);
        assert_eq!(
            std::fs::read_to_string(new.config.join("config.toml")).unwrap(),
            "kept"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn project_file_falls_back_then_writes_own() {
        let root = std::env::temp_dir().join(format!("dd-ed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".daedalus")).unwrap();
        let (r, w) = project_file_for(&root, "rust", "run.toml");
        assert_eq!(r, w, "nothing shared yet: read own");
        std::fs::write(root.join(".daedalus/run.toml"), "x").unwrap();
        let (r, w) = project_file_for(&root, "rust", "run.toml");
        assert_eq!(r, root.join(".daedalus/run.toml"));
        assert_eq!(w, root.join(".daedalus/rust/run.toml"));
        std::fs::create_dir_all(w.parent().unwrap()).unwrap();
        std::fs::write(&w, "y").unwrap();
        assert_eq!(project_file_for(&root, "rust", "run.toml").0, w);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn edition_folders_are_private_but_overrides_keep_their_mode() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("dd-priv-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let shared = root.join("shared-cache");
        std::fs::create_dir_all(&shared).unwrap();
        std::fs::set_permissions(&shared, std::fs::Permissions::from_mode(0o755)).unwrap();
        let home = root.join("home");
        let env = |k: &str| match k {
            "HOME" => Some(home.clone().into_os_string()),
            "DAEDALUS_CACHE_DIR" => Some(shared.clone().into_os_string()),
            _ => None,
        };
        let dirs = Dirs::resolve("daedalus-rust", &env).unwrap();
        dirs.make_private("daedalus-rust", &env).unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dirs.config), 0o700);
        assert_eq!(mode(&dirs.data), 0o700);
        assert_eq!(dirs.cache, shared);
        assert_eq!(mode(&shared), 0o755, "an override folder keeps its mode");
        let _ = std::fs::remove_dir_all(&root);
    }
}
