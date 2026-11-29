//! File-system actions of the Project tool window: New File / Directory,
//! Rename and Delete, plus the starter text for new source files.

use std::io;
use std::path::{Path, PathBuf};

/// Check a name typed into New File / New Directory / Rename. `nested`
/// allows `a/b/c.rs` (new items create their parent directories).
pub fn validate_name(name: &str, nested: bool) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Enter a name".into());
    }
    if name.contains('\0') {
        return Err("Name contains an invalid character".into());
    }
    if !nested && (name.contains('/') || name.contains('\\')) {
        return Err("Name cannot contain / or \\".into());
    }
    // Split by hand: `Path::components` silently drops `.` segments.
    for seg in name.split(['/', '\\']) {
        if seg == "." || seg == ".." {
            return Err("Name cannot contain . or .. segments".into());
        }
    }
    if Path::new(name).has_root() || name.starts_with(['/', '\\']) {
        return Err("Use a name relative to the selected folder".into());
    }
    if name.split(['/', '\\']).any(str::is_empty) && !name.ends_with(['/', '\\']) {
        return Err("Name cannot contain empty segments".into());
    }
    if name.ends_with('/') || name.ends_with('\\') {
        return Err("Name cannot end with a separator".into());
    }
    Ok(())
}

fn exists_error(path: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!(
            "'{}' already exists",
            path.file_name().unwrap_or_default().to_string_lossy()
        ),
    )
}

/// Create `dir/name` (parents included) with `contents`; never overwrites.
pub fn create_file(dir: &Path, name: &str, contents: &str) -> io::Result<PathBuf> {
    validate_name(name, true).map_err(io::Error::other)?;
    let path = dir.join(name.trim());
    if path.exists() {
        return Err(exists_error(&path));
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    f.write_all(contents.as_bytes())?;
    Ok(path)
}

/// Create `dir/name` and any missing parents; fails if it already exists.
pub fn create_dir(dir: &Path, name: &str) -> io::Result<PathBuf> {
    validate_name(name, true).map_err(io::Error::other)?;
    let path = dir.join(name.trim());
    if path.exists() {
        return Err(exists_error(&path));
    }
    std::fs::create_dir_all(&path)?;
    Ok(path)
}

/// Rename `path` within its directory; fails if the new name is taken
/// (a change of letter case alone is allowed).
pub fn rename(path: &Path, new_name: &str) -> io::Result<PathBuf> {
    validate_name(new_name, false).map_err(io::Error::other)?;
    let parent = path.parent().ok_or_else(|| io::Error::other("no parent"))?;
    let to = parent.join(new_name.trim());
    if to == path {
        return Ok(to);
    }
    // A case-only rename (foo → Foo) may "exist" on a case-insensitive file
    // system, where it is the same file. On Linux `Foo` can be a different
    // file, and renaming over it would destroy it.
    if to.exists() && !same_file(path, &to) {
        return Err(exists_error(&to));
    }
    std::fs::rename(path, &to)?;
    Ok(to)
}

/// Whether `a` and `b` name the same file (same device and inode on Unix).
fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::symlink_metadata(a), std::fs::symlink_metadata(b)) {
        #[cfg(unix)]
        (Ok(x), Ok(y)) => {
            use std::os::unix::fs::MetadataExt;
            (x.dev(), x.ino()) == (y.dev(), y.ino())
        }
        #[cfg(not(unix))]
        (Ok(_), Ok(_)) => std::fs::canonicalize(a)
            .ok()
            .is_some_and(|c| Some(c) == std::fs::canonicalize(b).ok()),
        _ => false,
    }
}

/// Delete a file, or a directory with everything in it.
pub fn delete(path: &Path) -> io::Result<()> {
    let meta = std::fs::symlink_metadata(path)?;
    if meta.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

/// `path` with the `from` prefix replaced by `to` (for renamed folders).
pub fn rebase(path: &Path, from: &Path, to: &Path) -> Option<PathBuf> {
    path.strip_prefix(from).ok().map(|rest| {
        if rest.as_os_str().is_empty() {
            to.to_path_buf()
        } else {
            to.join(rest)
        }
    })
}

/// JVM package for a file under `src/<set>/java|kotlin/…`, e.g.
/// `src/main/kotlin/dev/maze/Cell.kt` → `dev.maze`.
pub fn jvm_package(path: &Path) -> Option<String> {
    let parts: Vec<String> = path
        .parent()?
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    let at = parts
        .windows(3)
        .rposition(|w| w[0] == "src" && matches!(w[2].as_str(), "java" | "kotlin"))?;
    let pkg = &parts[at + 3..];
    if pkg.is_empty() || pkg.iter().any(|p| p.contains('.') || p.contains('-')) {
        return None;
    }
    Some(pkg.join("."))
}

/// Typed entries of the tree's New submenu. The prompt asks for a bare
/// name and adds the extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NewKind {
    RustFile,
    KotlinClass,
    KotlinFile,
    JavaClass,
    PythonFile,
    TypeScriptFile,
    JavaScriptFile,
    GoFile,
    CSource,
    CppSource,
    CppHeader,
    ShellScript,
    Markdown,
    Json,
    Toml,
    /// Any other language the IDE knows (HTML, Vue, Zig, Ruby, …).
    Other(crate::Language),
}

impl NewKind {
    /// Every entry of this edition: the fixed ones above, then one per
    /// remaining language (no C++ header in the Java edition).
    pub fn all() -> Vec<NewKind> {
        let mut out: Vec<NewKind> = Self::ALL
            .into_iter()
            .filter(|k| crate::edition::allows(k.language()))
            .collect();
        for l in crate::Language::offered() {
            if l != crate::Language::PlainText && !Self::ALL.iter().any(|k| k.language() == l) {
                out.push(Self::Other(l));
            }
        }
        out
    }

    pub const ALL: [NewKind; 15] = [
        Self::RustFile,
        Self::KotlinClass,
        Self::KotlinFile,
        Self::JavaClass,
        Self::PythonFile,
        Self::TypeScriptFile,
        Self::JavaScriptFile,
        Self::GoFile,
        Self::CSource,
        Self::CppSource,
        Self::CppHeader,
        Self::ShellScript,
        Self::Markdown,
        Self::Json,
        Self::Toml,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::RustFile => "Rust File",
            Self::KotlinClass => "Kotlin Class",
            Self::KotlinFile => "Kotlin File",
            Self::JavaClass => "Java Class",
            Self::PythonFile => "Python File",
            Self::TypeScriptFile => "TypeScript File",
            Self::JavaScriptFile => "JavaScript File",
            Self::GoFile => "Go File",
            Self::CSource => "C Source File",
            Self::CppSource => "C++ Source File",
            Self::CppHeader => "C/C++ Header",
            Self::ShellScript => "Shell Script",
            Self::Markdown => "Markdown File",
            Self::Json => "JSON File",
            Self::Toml => "TOML File",
            Self::Other(l) => other_label(l),
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::RustFile => "rs",
            Self::KotlinClass | Self::KotlinFile => "kt",
            Self::JavaClass => "java",
            Self::PythonFile => "py",
            Self::TypeScriptFile => "ts",
            Self::JavaScriptFile => "js",
            Self::GoFile => "go",
            Self::CSource => "c",
            Self::CppSource => "cpp",
            Self::CppHeader => "h",
            Self::ShellScript => "sh",
            Self::Markdown => "md",
            Self::Json => "json",
            Self::Toml => "toml",
            Self::Other(l) => l.primary_extension(),
        }
    }

    pub fn language(self) -> crate::Language {
        use crate::Language as L;
        match self {
            Self::RustFile => L::Rust,
            Self::KotlinClass | Self::KotlinFile => L::Kotlin,
            Self::JavaClass => L::Java,
            Self::PythonFile => L::Python,
            Self::TypeScriptFile => L::TypeScript,
            Self::JavaScriptFile => L::JavaScript,
            Self::GoFile => L::Go,
            Self::CSource => L::C,
            Self::CppSource | Self::CppHeader => L::Cpp,
            Self::ShellScript => L::Shell,
            Self::Markdown => L::Markdown,
            Self::Json => L::Json,
            Self::Toml => L::Toml,
            Self::Other(l) => l,
        }
    }

    /// `name` with this kind's extension, unless it already has one.
    pub fn file_name(self, name: &str) -> String {
        let name = name.trim();
        let last = name.rsplit(['/', '\\']).next().unwrap_or(name);
        if last.contains('.') {
            name.to_owned()
        } else {
            format!("{name}.{}", self.extension())
        }
    }

    /// Entries worth offering for a project using `langs`: its languages
    /// first, then the always-useful ones (Markdown, JSON, TOML, shell).
    pub fn for_project(langs: &[crate::Language]) -> Vec<NewKind> {
        let mut out: Vec<NewKind> = Self::all()
            .into_iter()
            .filter(|k| {
                let l = k.language();
                langs.iter().any(|p| p.server_family() == l.server_family())
            })
            .collect();
        for k in [Self::Markdown, Self::Json, Self::Toml, Self::ShellScript] {
            if !out.contains(&k) && crate::edition::allows(k.language()) {
                out.push(k);
            }
        }
        out
    }
}

/// "Zig File", "HTML File"; "Dockerfile" stays as it is. Built once.
fn other_label(l: crate::Language) -> &'static str {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static LABELS: OnceLock<Mutex<HashMap<crate::Language, &'static str>>> = OnceLock::new();
    let mut map = LABELS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    map.entry(l).or_insert_with(|| {
        let name = l.display_name();
        let label = if name.ends_with("file") {
            name.to_owned()
        } else {
            format!("{name} File")
        };
        Box::leak(label.into_boxed_str())
    })
}

/// Starter text for a file created from a typed New entry.
pub fn template_for(path: &Path, kind: Option<NewKind>) -> String {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    match kind {
        Some(NewKind::KotlinClass) => {
            let pkg = jvm_package(path)
                .map(|p| format!("package {p}\n\n"))
                .unwrap_or_default();
            format!("{pkg}class {stem} {{\n}}\n")
        }
        Some(NewKind::CppHeader) => "#pragma once\n\n".into(),
        _ => template(path),
    }
}

/// `name` → `name_copy`, `name_copy2`, … until free in `dir`.
fn free_name(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    (1..)
        .map(|n| {
            let suffix = if n == 1 {
                "_copy".to_owned()
            } else {
                format!("_copy{n}")
            };
            dir.join(format!("{stem}{suffix}{ext}"))
        })
        .find(|p| !p.exists())
        .expect("some free name")
}

fn copy_recursive(from: &Path, to: &Path) -> io::Result<()> {
    let meta = std::fs::symlink_metadata(from)?;
    #[cfg(unix)]
    if meta.file_type().is_symlink() {
        // Copy the link itself: following a link to a folder fails halfway
        // (and could copy far outside the project).
        return std::os::unix::fs::symlink(std::fs::read_link(from)?, to);
    }
    if meta.is_dir() {
        std::fs::create_dir(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            copy_recursive(&entry.path(), &to.join(entry.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(from, to).map(|_| ())
    }
}

/// Copy a file or folder into `dir`; a taken name becomes `x_copy`.
pub fn copy_into(src: &Path, dir: &Path) -> io::Result<PathBuf> {
    if dir.starts_with(src) {
        return Err(io::Error::other("Cannot copy a folder into itself"));
    }
    let name = src
        .file_name()
        .ok_or_else(|| io::Error::other("no file name"))?
        .to_string_lossy()
        .into_owned();
    let to = free_name(dir, &name);
    copy_recursive(src, &to)?;
    Ok(to)
}

/// Move a file or folder into `dir`; fails if the name is taken there.
pub fn move_into(src: &Path, dir: &Path) -> io::Result<PathBuf> {
    if dir.starts_with(src) {
        return Err(io::Error::other("Cannot move a folder into itself"));
    }
    let name = src
        .file_name()
        .ok_or_else(|| io::Error::other("no file name"))?;
    let to = dir.join(name);
    if to == src {
        return Ok(to);
    }
    if to.exists() {
        return Err(exists_error(&to));
    }
    if std::fs::rename(src, &to).is_err() {
        // Across file systems: copy, then remove the original.
        copy_recursive(src, &to)?;
        delete(src)?;
    }
    Ok(to)
}

/// Starter text for a new file, by extension: a class for Java, a package
/// line for Kotlin and Go, a shebang for shell scripts.
pub fn template(path: &Path) -> String {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let ident = !stem.is_empty()
        && stem.chars().all(|c| c.is_alphanumeric() || c == '_')
        && !stem.starts_with(|c: char| c.is_ascii_digit());
    let package = |kw_end: &str| {
        jvm_package(path)
            .map(|p| format!("package {p}{kw_end}\n\n"))
            .unwrap_or_default()
    };
    match ext {
        "java" if ident => format!("{}public class {stem} {{\n}}\n", package(";")),
        "kt" => package(""),
        "go" => {
            let pkg = path
                .parent()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().replace(['-', '.'], "_"))
                .filter(|_| stem != "main")
                .unwrap_or_else(|| "main".into());
            format!("package {pkg}\n")
        }
        "sh" | "bash" => "#!/usr/bin/env bash\nset -euo pipefail\n\n".into(),
        "py" if stem == "__main__" => "def main() -> None:\n    pass\n\n\nmain()\n".into(),
        "html" | "htm" => format!(
            "<!doctype html>\n<html lang=\"en\">\n  <head>\n    <meta charset=\"UTF-8\" />\n    <meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\" />\n    <title>{stem}</title>\n  </head>\n  <body>\n    \n  </body>\n</html>\n"
        ),
        "vue" => "<script setup lang=\"ts\">\n</script>\n\n<template>\n  <div></div>\n</template>\n\n<style scoped>\n</style>\n".into(),
        "svelte" => "<script>\n</script>\n\n<div></div>\n\n<style>\n</style>\n".into(),
        "cs" if ident => format!("public class {stem}\n{{\n}}\n"),
        "fs" if ident => format!("module {}\n\n", pascal(&stem)),
        "php" => "<?php\n\ndeclare(strict_types=1);\n\n".into(),
        "rb" => "# frozen_string_literal: true\n\n".into(),
        "pl" | "pm" => "#!/usr/bin/env perl\nuse strict;\nuse warnings;\n\n".into(),
        "ex" if ident => format!("defmodule {} do\nend\n", pascal(&stem)),
        "hs" if ident => format!("module {} where\n\n", pascal(&stem)),
        "erl" if ident => format!("-module({stem}).\n-export([]).\n\n"),
        "zig" => "const std = @import(\"std\");\n\n".into(),
        "swift" => "import Foundation\n\n".into(),
        "clj" | "cljs" | "cljc" => format!("(ns {})\n\n", stem.replace('_', "-")),
        "odin" => "package main\n\n".into(),
        "v" => "module main\n\n".into(),
        "d" if ident => format!("module {stem};\n\n"),
        "gleam" | "lua" | "jl" | "r" | "ml" | "dart" | "scala" | "nim" | "cr" => String::new(),
        "tex" => "\\documentclass{article}\n\n\\begin{document}\n\n\\end{document}\n".into(),
        "xml" => "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n".into(),
        "dockerfile" => "FROM alpine:3.20\n\nWORKDIR /app\nCOPY . .\n\nCMD [\"sh\"]\n".into(),
        "f90" | "f95" | "f03" | "f08" if ident => {
            format!("module {stem}\n  implicit none\ncontains\nend module {stem}\n")
        }
        _ => String::new(),
    }
}

/// `my_cell` → `MyCell`.
fn pascal(s: &str) -> String {
    s.split(['_', '-'])
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_a_new_file_entry() {
        let all = NewKind::all();
        for l in crate::Language::every().filter(|l| *l != crate::Language::PlainText) {
            // Exactly this edition's languages: nothing missing, nothing extra.
            let offered = all.iter().any(|k| k.language() == l);
            assert_eq!(offered, crate::edition::allows(l), "{l:?}");
        }
        let zig = NewKind::Other(crate::Language::named("Zig").unwrap());
        assert_eq!(zig.label(), "Zig File");
        assert_eq!(zig.file_name("build"), "build.zig");
        let docker = NewKind::Other(crate::Language::named("Dockerfile").unwrap());
        assert_eq!(docker.label(), "Dockerfile");
        let html = NewKind::Other(crate::Language::Html);
        assert!(template_for(Path::new("index.html"), Some(html)).contains("<title>index</title>"));
        assert_eq!(
            template_for(Path::new("lib/maze_cell.ex"), None),
            "defmodule MazeCell do\nend\n"
        );
        assert!(template(Path::new("a.php")).starts_with("<?php"));
        // Project languages first; others stay reachable through all().
        if crate::edition::allows(crate::Language::Vue) {
            let kinds = NewKind::for_project(&[crate::Language::Vue]);
            assert_eq!(kinds[0], NewKind::Other(crate::Language::Vue));
        }
    }

    fn tmp(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("daedalus-fileops-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn names_are_validated() {
        assert!(validate_name("main.rs", false).is_ok());
        assert!(validate_name("a/b.rs", true).is_ok());
        assert!(validate_name("a/b.rs", false).is_err());
        assert!(validate_name("", true).is_err());
        assert!(validate_name("  ", true).is_err());
        assert!(validate_name("../x", true).is_err());
        assert!(validate_name("/etc/x", true).is_err());
        assert!(validate_name("a/./b", true).is_err());
    }

    #[test]
    fn case_only_rename_never_overwrites_another_file() {
        let d = tmp("case");
        std::fs::write(d.join("foo"), "keep me").unwrap();
        std::fs::write(d.join("Foo"), "other").unwrap();
        if std::fs::read_to_string(d.join("foo")).unwrap() == "keep me"
            && std::fs::read_to_string(d.join("Foo")).unwrap() == "other"
        {
            // Case-sensitive file system: two files, so this must refuse.
            assert!(rename(&d.join("foo"), "Foo").is_err());
            assert_eq!(std::fs::read_to_string(d.join("Foo")).unwrap(), "other");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn create_rename_delete() {
        let d = tmp("crud");
        let f = create_file(&d, "src/deep/a.txt", "hi").unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "hi");
        assert!(
            create_file(&d, "src/deep/a.txt", "x").is_err(),
            "never overwrites"
        );
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "hi");
        let sub = create_dir(&d, "pkg/inner").unwrap();
        assert!(sub.is_dir());
        assert!(create_dir(&d, "pkg/inner").is_err());

        let g = rename(&f, "b.txt").unwrap();
        assert!(g.is_file() && !f.exists());
        create_file(&d, "src/deep/c.txt", "").unwrap();
        assert!(rename(&g, "c.txt").is_err(), "target taken");
        let renamed = rename(&d.join("src"), "source").unwrap();
        assert!(renamed.join("deep/b.txt").is_file());

        delete(&renamed).unwrap();
        assert!(!renamed.exists());
        delete(&sub).unwrap();
        assert!(!sub.exists() && d.join("pkg").is_dir());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn typed_new_entries_copy_and_move() {
        assert_eq!(NewKind::RustFile.file_name("maze"), "maze.rs");
        assert_eq!(NewKind::RustFile.file_name("solver/grid"), "solver/grid.rs");
        assert_eq!(NewKind::Markdown.file_name("NOTES.txt"), "NOTES.txt");
        assert_eq!(
            template_for(
                Path::new("/p/src/main/kotlin/dev/Cell.kt"),
                Some(NewKind::KotlinClass)
            ),
            "package dev\n\nclass Cell {\n}\n"
        );
        let kinds = NewKind::for_project(&[crate::Language::Rust]);
        assert_eq!(kinds[0], NewKind::RustFile);
        assert!(!kinds.contains(&NewKind::JavaClass));
        assert!(kinds.contains(&NewKind::Markdown));
        assert!(NewKind::for_project(&[crate::Language::Cpp]).contains(&NewKind::CSource));

        let d = tmp("copy");
        let f = create_file(&d, "a/x.rs", "1").unwrap();
        let b = create_dir(&d, "b").unwrap();
        assert_eq!(copy_into(&f, &b).unwrap(), b.join("x.rs"));
        assert_eq!(copy_into(&f, &b).unwrap(), b.join("x_copy.rs"));
        assert_eq!(copy_into(&f, &b).unwrap(), b.join("x_copy2.rs"));
        let a_copy = copy_into(&d.join("a"), &b).unwrap();
        assert!(a_copy.join("x.rs").is_file(), "folders copy recursively");
        assert!(copy_into(&d.join("a"), &d.join("a")).is_err());
        assert!(move_into(&f, &b).is_err(), "x.rs taken in b");
        let moved = move_into(&f, &d).unwrap();
        assert!(moved.is_file() && !f.exists());
        assert!(move_into(&b, &b.join("a")).is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn templates_and_packages() {
        let p = Path::new("/p/src/main/kotlin/dev/maze/Cell.kt");
        assert_eq!(jvm_package(p).as_deref(), Some("dev.maze"));
        assert_eq!(template(p), "package dev.maze\n\n");
        assert_eq!(
            template(Path::new("/p/src/test/java/a/b/MazeTest.java")),
            "package a.b;\n\npublic class MazeTest {\n}\n"
        );
        assert_eq!(
            template(Path::new("/p/src/main/java/Main.java")),
            "public class Main {\n}\n"
        );
        assert_eq!(
            template(Path::new("/p/cmd/maze-tool/util.go")),
            "package maze_tool\n"
        );
        assert_eq!(template(Path::new("/p/cmd/x/main.go")), "package main\n");
        assert!(template(Path::new("/p/run.sh")).starts_with("#!/usr/bin/env bash"));
        assert_eq!(template(Path::new("/p/notes.md")), "");
        assert_eq!(
            rebase(Path::new("/a/b/c.rs"), Path::new("/a/b"), Path::new("/a/z")),
            Some(PathBuf::from("/a/z/c.rs"))
        );
    }
}
