//! Which IDE edition this binary is, and where it keeps its data.
//!
//! One `edition-<slug>` Cargo feature picks an edition at compile time (see
//! `build.rs` and `packaging/editions.tsv`); no feature is the all-languages
//! daedalusIDEA build, whose folders and file names are unchanged.
//!
//! Isolation, per edition:
//! 1. Config + UI state: `<os config>/daedalusIDEA-<slug>/` (`DAEDALUS_CONFIG_DIR` wins).
//! 2. Servers + toolchains: `<os data>/daedalusIDEA-<slug>/{servers,toolchains}/`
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
        format!("daedalusIDEA-{}", self.slug)
    }
}

include!(concat!(env!("OUT_DIR"), "/edition_gen.rs"));

/// This binary's edition; `None` for the all-languages build.
pub fn current() -> Option<&'static EditionInfo> {
    EDITIONS.iter().find(|e| e.id == EDITION_ID && EDITION_ID != 0)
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
            (var("APPDATA"), local.clone(), local.map(|l| l.join(dir_name)))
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
        let cache_leaf = if cfg!(target_os = "windows") { "cache" } else { dir_name };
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
            if k.starts_with("DAEDALUS_") { None } else { env(k) }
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

    /// [`Dirs::make_private`] for this binary's folders.
    pub fn make_current_private() -> std::io::Result<()> {
        let env = |k: &str| std::env::var_os(k);
        match Self::current() {
            Some(d) => d.make_private(DEFAULT_CONFIG_DIR, &env),
            None => Ok(()),
        }
    }
}

// ---- 3: child-process environment ----------------------------------------------

/// Tool homes that move into the vault when `toolchains/<dir>` exists.
/// (variable, folder under `toolchains/`, its bin folder or "" for none)
const VAULT_HOMES: &[(&str, &str, &str)] = &[
    ("CARGO_HOME", "cargo", "bin"),
    ("RUSTUP_HOME", "rustup", ""),
    ("JAVA_HOME", "jdk", "bin"),
    ("VIRTUAL_ENV", "venv", if cfg!(windows) { "Scripts" } else { "bin" }),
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

/// [`child_env`] for this binary, computed once.
pub fn current_child_env() -> &'static ChildEnv {
    static ENV: std::sync::OnceLock<ChildEnv> = std::sync::OnceLock::new();
    ENV.get_or_init(|| match Dirs::current() {
        Some(d) => child_env(current(), &d, &|p| p.is_dir()),
        None => (Vec::new(), Vec::new()),
    })
}

// ---- 4: project files ----------------------------------------------------------

/// The project folder this edition writes to: `.daedalus/<slug>` (or
/// `.daedalus` in the all-languages build).
pub fn project_dir_for(root: &Path, slug: &str) -> PathBuf {
    let base = root.join(".daedalus");
    if slug.is_empty() { base } else { base.join(slug) }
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
    let read = if own.exists() || !shared.exists() { own.clone() } else { shared };
    (read, own)
}

pub fn project_file(root: &Path, name: &str) -> (PathBuf, PathBuf) {
    project_file_for(root, EDITION_SLUG, name)
}

// ---- curation ------------------------------------------------------------------

/// Whether the New Project / New File lists show `language` (a display
/// name). Everything shows in the all-languages build or with "Show all
/// languages" on.
pub fn offers_language_in(e: Option<&EditionInfo>, language: &str, show_all: bool) -> bool {
    show_all || e.is_none_or(|e| e.languages.is_empty() || e.languages.contains(&language))
}

pub fn offers_language(language: &str, show_all: bool) -> bool {
    offers_language_in(current(), language, show_all)
}

/// Whether an optional tool window is mounted in this edition.
pub fn has_tool_window(w: crate::WindowId) -> bool {
    let key = match w {
        crate::WindowId::Gradle => "gradle",
        crate::WindowId::Maven => "maven",
        // SQLite is only compiled in with the `database` feature.
        crate::WindowId::Database if !cfg!(feature = "database") => return false,
        crate::WindowId::Database => "database",
        _ => return true,
    };
    TOOL_WINDOWS.contains(&key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_complete_and_unique() {
        assert_eq!(EDITIONS.len(), 15);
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
    fn all_languages_build_keeps_old_names() {
        if EDITION_ID == 0 {
            assert_eq!(DEFAULT_CONFIG_DIR, "daedalusIDEA");
            assert!(current().is_none());
            assert_eq!(project_dir(Path::new("/p")), Path::new("/p/.daedalus"));
            assert!(offers_language("Zig", false));
        }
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
        let dirs = Dirs::resolve("daedalusIDEA-rust", &env).unwrap();
        dirs.make_private("daedalusIDEA-rust", &env).unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dirs.config), 0o700);
        assert_eq!(mode(&dirs.data), 0o700);
        assert_eq!(dirs.cache, shared);
        assert_eq!(mode(&shared), 0o755, "an override folder keeps its mode");
        let _ = std::fs::remove_dir_all(&root);
    }
}
