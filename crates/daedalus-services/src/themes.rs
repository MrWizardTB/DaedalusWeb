//! User themes and fonts for Settings › Appearance.
//!
//! Themes are small TOML files in `<config>/themes/`:
//!
//! ```toml
//! name = "My Theme"
//! base = "Daedalus Dark"      # built-in theme the colours start from
//! [colors]
//! bg_editor = "#101418"
//! syntax_keyword = "#FF9E64"
//! ```
//!
//! Fonts are `.ttf` / `.otf` files from `<config>/fonts/` and the system
//! font folders. Only files the user picks are read, never anything from
//! the opened project.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Bigger theme files are ignored.
const MAX_THEME_BYTES: u64 = 64 * 1024;
const MAX_THEMES: usize = 200;
/// Bigger font files are refused (CJK fonts are ~20 MB).
pub const MAX_FONT_BYTES: u64 = 40 * 1024 * 1024;
const MAX_FONTS: usize = 3000;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeFile {
    pub name: String,
    pub base: String,
    /// Palette key (`bg_editor`, `syntax_keyword`, `ansi3`, …) → `#RRGGBB`.
    pub colors: BTreeMap<String, String>,
    #[serde(skip)]
    pub path: PathBuf,
}

/// A font file the user can pick.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FontFile {
    /// File stem ("FiraCode-Regular").
    pub name: String,
    pub path: PathBuf,
}

/// What Settings › Appearance offers besides the built-ins.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppearanceScan {
    pub themes: Vec<ThemeFile>,
    pub fonts: Vec<FontFile>,
    /// Files that could not be read, with the reason.
    pub problems: Vec<String>,
}

pub fn themes_dir() -> Option<PathBuf> {
    crate::config::config_dir().map(|d| d.join("themes"))
}

pub fn fonts_dir() -> Option<PathBuf> {
    crate::config::config_dir().map(|d| d.join("fonts"))
}

/// Parse one theme file; the name defaults to the file stem.
pub fn parse_theme(text: &str, path: &Path) -> Result<ThemeFile, String> {
    let mut t: ThemeFile = toml::from_str(text).map_err(|e| e.message().to_owned())?;
    if t.name.trim().is_empty() {
        t.name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
    }
    t.name = t.name.trim().to_owned();
    t.path = path.to_path_buf();
    Ok(t)
}

/// Every `*.toml` theme in `dir`, sorted by name.
pub fn scan_themes(dir: &Path, problems: &mut Vec<String>) -> Vec<ThemeFile> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return out;
    };
    for e in rd.flatten().take(MAX_THEMES) {
        let path = e.path();
        if path.extension().and_then(|x| x.to_str()) != Some("toml") {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        if !meta.is_file() || meta.len() > MAX_THEME_BYTES {
            problems.push(format!("{}: not a small regular file", path.display()));
            continue;
        }
        match std::fs::read_to_string(&path).map_err(|e| e.to_string()) {
            Ok(text) => match parse_theme(&text, &path) {
                Ok(t) if !t.name.is_empty() => out.push(t),
                Ok(_) => {}
                Err(e) => problems.push(format!("{}: {e}", path.display())),
            },
            Err(e) => problems.push(format!("{}: {e}", path.display())),
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out.dedup_by(|a, b| a.name == b.name);
    out
}

/// System and user font folders for this OS, the IDE's own folder first.
pub fn font_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = fonts_dir().into_iter().collect();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        if let Some(h) = &home {
            dirs.push(h.join("Library/Fonts"));
        }
        dirs.push("/Library/Fonts".into());
        dirs.push("/System/Library/Fonts".into());
    } else if cfg!(windows) {
        if let Some(w) = std::env::var_os("WINDIR") {
            dirs.push(PathBuf::from(w).join("Fonts"));
        }
        if let Some(l) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(l).join("Microsoft/Windows/Fonts"));
        }
    } else {
        if let Some(h) = &home {
            dirs.push(h.join(".local/share/fonts"));
            dirs.push(h.join(".fonts"));
        }
        dirs.push("/usr/share/fonts".into());
        dirs.push("/usr/local/share/fonts".into());
    }
    dirs
}

/// `.ttf` / `.otf` files under `dirs` (a few levels deep), by name.
pub fn scan_fonts(dirs: &[PathBuf]) -> Vec<FontFile> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<FontFile>) {
        if depth > 4 || out.len() >= MAX_FONTS {
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let path = e.path();
            if ft.is_dir() {
                walk(&path, depth + 1, out);
            } else if ft.is_file() && is_font_name(&path) {
                let name = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                out.push(FontFile { name, path });
            }
            if out.len() >= MAX_FONTS {
                return;
            }
        }
    }
    let mut out = Vec::new();
    for d in dirs {
        walk(d, 0, &mut out);
    }
    out.sort();
    out.dedup_by(|a, b| a.name == b.name);
    out
}

fn is_font_name(p: &Path) -> bool {
    matches!(
        p.extension()
            .and_then(|x| x.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("ttf" | "otf")
    )
}

/// Read a font the user picked: a regular `.ttf`/`.otf` file under the size
/// cap that starts like an OpenType font.
pub fn read_font(path: &Path) -> io::Result<Vec<u8>> {
    let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, m.to_owned());
    if !is_font_name(path) {
        return Err(bad("not a .ttf or .otf file"));
    }
    let meta = std::fs::metadata(path)?;
    if !meta.is_file() || meta.len() > MAX_FONT_BYTES {
        return Err(bad("not a regular file under 40 MB"));
    }
    let bytes = std::fs::read(path)?;
    let magic = bytes.get(..4).unwrap_or_default();
    if !matches!(magic, [0, 1, 0, 0] | b"OTTO" | b"true") {
        return Err(bad("not an OpenType/TrueType font"));
    }
    Ok(bytes)
}

/// Everything Settings › Appearance lists.
pub fn scan() -> AppearanceScan {
    let mut problems = Vec::new();
    let themes = themes_dir()
        .map(|d| scan_themes(&d, &mut problems))
        .unwrap_or_default();
    AppearanceScan {
        themes,
        fonts: scan_fonts(&font_dirs()),
        problems,
    }
}

/// A file-system-safe stem for a theme name ("My Theme!" → "my-theme").
pub fn file_stem_for(name: &str) -> String {
    let mut s: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    while s.contains("--") {
        s = s.replace("--", "-");
    }
    let s = s.trim_matches('-');
    if s.is_empty() {
        "theme".into()
    } else {
        s.chars().take(60).collect()
    }
}

/// Write `theme` to `<dir>/<stem>.toml` (never over an existing file:
/// `-2`, `-3`, … are tried). Returns the path.
pub fn save_theme(dir: &Path, theme: &ThemeFile) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let stem = file_stem_for(&theme.name);
    let text = toml::to_string_pretty(theme).map_err(io::Error::other)?;
    for i in 1..1000 {
        let path = if i == 1 {
            dir.join(format!("{stem}.toml"))
        } else {
            dir.join(format!("{stem}-{i}.toml"))
        };
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut f) => {
                use std::io::Write;
                f.write_all(text.as_bytes())?;
                return Ok(path);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other("too many theme files with this name"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("daedalus-themes-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn themes_round_trip_and_bad_files_are_reported() {
        let d = tmp("rt");
        let t = ThemeFile {
            name: "My Theme".into(),
            base: "Daedalus Light".into(),
            colors: [("text".to_owned(), "#112233".to_owned())].into(),
            path: PathBuf::new(),
        };
        let p1 = save_theme(&d, &t).unwrap();
        let p2 = save_theme(&d, &t).unwrap();
        assert_eq!(p1.file_name().unwrap(), "my-theme.toml");
        assert_eq!(p2.file_name().unwrap(), "my-theme-2.toml");
        std::fs::write(d.join("broken.toml"), "name = [").unwrap();
        std::fs::write(d.join("nameless.toml"), "base = \"Midnight\"").unwrap();
        let mut problems = Vec::new();
        let themes = scan_themes(&d, &mut problems);
        let names: Vec<_> = themes.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["My Theme", "nameless"]);
        assert_eq!(themes[0].colors["text"], "#112233");
        assert_eq!(problems.len(), 1);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn only_real_font_files_are_read() {
        let d = tmp("fonts");
        std::fs::create_dir_all(d.join("sub")).unwrap();
        std::fs::write(d.join("sub/Good.ttf"), [0, 1, 0, 0, 9, 9]).unwrap();
        std::fs::write(d.join("Fake.otf"), b"<html>").unwrap();
        std::fs::write(d.join("notes.txt"), b"x").unwrap();
        let fonts = scan_fonts(std::slice::from_ref(&d));
        let names: Vec<_> = fonts.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Fake", "Good"]);
        assert!(read_font(&d.join("sub/Good.ttf")).is_ok());
        assert!(read_font(&d.join("Fake.otf")).is_err());
        assert!(read_font(&d.join("notes.txt")).is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn theme_file_stems_are_safe() {
        assert_eq!(file_stem_for("My Theme!"), "my-theme");
        assert_eq!(file_stem_for("../../etc"), "etc");
        assert_eq!(file_stem_for("   "), "theme");
    }
}
