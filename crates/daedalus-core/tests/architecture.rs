//! The layering, checked on every test run:
//!
//! ```text
//! daedalus-app ──► daedalus-ui ──► daedalus-core ──► daedalus-services ──► daedalus-lang
//!      └──────────────────────────────►┘ (effects)
//! ```
//!
//! - `daedalus-lang` depends on no other Daedalus crate and starts no
//!   process.
//! - `daedalus-services` never sees the application state or the UI.
//! - `daedalus-core` holds no UI code.
//! - `daedalus-ui` talks to `daedalus-core` only and never touches the
//!   file system, processes or the network itself: it renders state and
//!   pushes commands.
//! - Every crate forbids `unsafe` through the workspace lints.

use std::path::{Path, PathBuf};

fn crates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn manifest(krate: &str) -> toml::Table {
    let text = std::fs::read_to_string(crates_dir().join(krate).join("Cargo.toml")).unwrap();
    text.parse().unwrap()
}

/// Normal (non-dev) dependency names of `krate`.
fn deps(krate: &str) -> Vec<String> {
    manifest(krate)
        .get("dependencies")
        .and_then(|d| d.as_table())
        .map(|t| t.keys().cloned().collect())
        .unwrap_or_default()
}

/// Source of `krate` with `#[cfg(test)]` modules cut off.
fn sources(krate: &str) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    let mut stack = vec![crates_dir().join(krate).join("src")];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let text = std::fs::read_to_string(&p).unwrap();
                let code = match text.find("#[cfg(test)]\nmod tests") {
                    Some(i) => text[..i].to_owned(),
                    None => text,
                };
                out.push((p, code));
            }
        }
    }
    out
}

fn assert_no_dep(krate: &str, banned: &[&str]) {
    for d in deps(krate) {
        assert!(
            !banned.contains(&d.as_str()),
            "{krate} must not depend on {d}"
        );
    }
}

fn assert_no_use(krate: &str, banned: &[&str]) {
    for (path, code) in sources(krate) {
        for (n, line) in code.lines().enumerate() {
            let line = line.trim_start();
            if line.starts_with("//") {
                continue;
            }
            for b in banned {
                assert!(
                    !line.contains(b),
                    "{}:{}: {krate} must not use `{b}`",
                    path.display(),
                    n + 1
                );
            }
        }
    }
}

const UI_LIBS: &[&str] = &["egui", "eframe", "resvg", "daedalus-ui", "daedalus-app"];

#[test]
fn language_layer_depends_on_nothing_above_it() {
    let mut banned = vec![
        "daedalus-services",
        "daedalus-core",
        "git2",
        "rusqlite",
        "lsp-types",
        "portable-pty",
    ];
    banned.extend(UI_LIBS);
    assert_no_dep("daedalus-lang", &banned);
    assert_no_use(
        "daedalus-lang",
        &[
            "std::process",
            "std::net",
            "daedalus_services",
            "daedalus_core",
        ],
    );
}

#[test]
fn service_layer_never_sees_state_or_ui() {
    let mut banned = vec!["daedalus-core"];
    banned.extend(UI_LIBS);
    assert_no_dep("daedalus-services", &banned);
    assert_no_use(
        "daedalus-services",
        &["daedalus_core", "AppState", "egui::"],
    );
}

#[test]
fn state_layer_holds_no_ui() {
    assert_no_dep("daedalus-core", UI_LIBS);
    assert_no_use("daedalus-core", &["egui::", "eframe::"]);
}

#[test]
fn ui_talks_to_core_only_and_has_no_side_effects() {
    let deps = deps("daedalus-ui");
    for lower in [
        "daedalus-lang",
        "daedalus-services",
        "git2",
        "rusqlite",
        "portable-pty",
    ] {
        assert!(
            !deps.iter().any(|d| d == lower),
            "daedalus-ui must not depend on {lower}"
        );
    }
    assert!(deps.iter().any(|d| d == "daedalus-core"));
    assert_no_use(
        "daedalus-ui",
        &[
            "std::fs",
            "std::process",
            "std::net",
            "File::create",
            "File::open",
            "daedalus_lang",
            "daedalus_services",
        ],
    );
}

#[test]
fn every_crate_forbids_unsafe() {
    let ws: toml::Table = std::fs::read_to_string(crates_dir().join("../Cargo.toml"))
        .unwrap()
        .parse()
        .unwrap();
    let forbid = ws["workspace"]["lints"]["rust"]["unsafe_code"].as_str();
    assert_eq!(forbid, Some("forbid"));
    for k in [
        "daedalus-lang",
        "daedalus-services",
        "daedalus-core",
        "daedalus-ui",
        "daedalus-app",
    ] {
        let m = manifest(k);
        assert_eq!(
            m.get("lints")
                .and_then(|l| l.get("workspace"))
                .and_then(|w| w.as_bool()),
            Some(true),
            "{k} must use the workspace lints"
        );
    }
}
