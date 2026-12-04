//! `cargo test --test edition_isolation`: the 10 editions (and the
//! all-languages build) never share a folder, a child-process environment
//! entry, a project file or a settings file — also when used at the same time.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use daedalus_core::config::Config;
use daedalus_core::edition::{self, Dirs, EDITIONS, EditionInfo};

/// Every edition's folder name, plus the all-languages build.
fn dir_names() -> Vec<String> {
    let mut v: Vec<String> = EDITIONS.iter().map(EditionInfo::dir_name).collect();
    v.push("daedalus".into());
    v
}

fn fake_env(home: &Path) -> impl Fn(&str) -> Option<OsString> {
    let mut m: HashMap<&str, OsString> = HashMap::new();
    m.insert("HOME", home.into());
    m.insert("USERPROFILE", home.into());
    m.insert("APPDATA", home.join("AppData/Roaming").into());
    m.insert("LOCALAPPDATA", home.join("AppData/Local").into());
    move |k| m.get(k).cloned()
}

fn all_dirs(d: &Dirs) -> [&PathBuf; 5] {
    [&d.config, &d.data, &d.cache, &d.servers, &d.toolchains]
}

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("dd-iso-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn folders_never_overlap() {
    let env = fake_env(Path::new("/home/u"));
    let resolved: Vec<(String, Dirs)> = dir_names()
        .into_iter()
        .map(|n| {
            let d = Dirs::resolve(&n, &env).expect("dirs");
            (n, d)
        })
        .collect();
    for (i, (a, da)) in resolved.iter().enumerate() {
        for x in all_dirs(da) {
            assert!(
                x.to_string_lossy().contains(a.as_str()),
                "{a}: {} not named after the edition",
                x.display()
            );
        }
        for (b, db) in &resolved[i + 1..] {
            for x in all_dirs(da) {
                for y in all_dirs(db) {
                    assert!(
                        !x.starts_with(y) && !y.starts_with(x),
                        "{a} {} overlaps {b} {}",
                        x.display(),
                        y.display()
                    );
                }
            }
        }
    }
}

#[test]
fn env_overrides_still_win() {
    let base = fake_env(Path::new("/home/u"));
    let env = |k: &str| match k {
        "DAEDALUS_CONFIG_DIR" => Some(OsString::from("/x/cfg")),
        "DAEDALUS_SERVERS_DIR" => Some(OsString::from("/x/srv")),
        "DAEDALUS_TOOLCHAINS_DIR" => Some(OsString::from("/x/tc")),
        _ => base(k),
    };
    let d = Dirs::resolve("daedalus-rust", &env).unwrap();
    assert_eq!(d.config, Path::new("/x/cfg"));
    assert_eq!(d.servers, Path::new("/x/srv"));
    assert_eq!(d.toolchains, Path::new("/x/tc"));
}

/// Child env of `e` with every vault toolchain installed.
fn env_of(e: &EditionInfo, home: &Path) -> (Dirs, Vec<(String, OsString)>, Vec<PathBuf>) {
    let d = Dirs::resolve(&e.dir_name(), &fake_env(home)).unwrap();
    let (vars, bins) = edition::child_env(Some(e), &d, &|_| true);
    (d, vars, bins)
}

#[test]
fn child_environments_stay_in_their_vault() {
    let home = Path::new("/home/u");
    let all: Vec<_> = EDITIONS.iter().map(|e| (e, env_of(e, home))).collect();
    for (e, (d, vars, bins)) in &all {
        assert!(
            vars.iter()
                .any(|(k, v)| k == "DAEDALUS_EDITION" && v == e.slug)
        );
        for want in [
            "CARGO_HOME",
            "RUSTUP_HOME",
            "JAVA_HOME",
            "VIRTUAL_ENV",
            "GOPATH",
            "GEM_HOME",
            "DOTNET_ROOT",
            "LUAROCKS_TREE",
            "OPAMROOT",
        ] {
            assert!(
                vars.iter().any(|(k, _)| k == want),
                "{}: {want} not scoped",
                e.slug
            );
        }
        let inside = |p: &Path| all_dirs(d).iter().any(|r| p.starts_with(r));
        for (k, v) in vars.iter().filter(|(k, _)| k != "DAEDALUS_EDITION") {
            assert!(
                inside(Path::new(v)),
                "{}: {k}={v:?} outside its folders",
                e.slug
            );
        }
        assert!(!bins.is_empty());
        for b in bins {
            assert!(
                inside(b),
                "{}: PATH entry {} outside its folders",
                e.slug,
                b.display()
            );
        }
    }
    // No value is shared between two editions.
    for (i, (a, (_, va, ba))) in all.iter().enumerate() {
        for (b, (_, vb, bb)) in &all[i + 1..] {
            for (k, v) in va {
                assert!(
                    !vb.iter().any(|(_, w)| w == v),
                    "{}/{}: {k} shared",
                    a.slug,
                    b.slug
                );
            }
            assert!(
                !ba.iter().any(|p| bb.contains(p)),
                "{}/{}: PATH shared",
                a.slug,
                b.slug
            );
        }
    }
    // The all-languages build adds nothing.
    let d = Dirs::resolve("daedalus", &fake_env(home)).unwrap();
    let (vars, bins) = edition::child_env(None, &d, &|_| true);
    assert!(vars.is_empty() && bins.is_empty());
}

#[test]
fn tool_homes_only_move_when_vaulted() {
    let e = &EDITIONS[0];
    let d = Dirs::resolve(&e.dir_name(), &fake_env(Path::new("/home/u"))).unwrap();
    let jdk = d.toolchains.join("jdk");
    let (vars, _) = edition::child_env(Some(e), &d, &|p| p == jdk || p == jdk.join("bin"));
    assert!(
        vars.iter()
            .any(|(k, v)| k == "JAVA_HOME" && Path::new(v) == jdk)
    );
    // Not installed in the vault: the system's own toolchain stays in use.
    assert!(
        !vars
            .iter()
            .any(|(k, _)| k == "CARGO_HOME" || k == "RUSTUP_HOME")
    );
}

#[test]
fn one_monorepo_three_editions_no_overwrites() {
    let root = tmp("monorepo");
    std::fs::create_dir_all(root.join(".daedalus")).unwrap();
    std::fs::write(root.join(".daedalus/run.toml"), "shared").unwrap();
    let slugs = ["web", "rust", "devops"];
    // All three save their run.toml and bookmarks at the same time.
    std::thread::scope(|s| {
        for slug in slugs {
            let root = root.clone();
            s.spawn(move || {
                for name in ["run.toml", "bookmarks.toml"] {
                    let (read, write) = edition::project_file_for(&root, slug, name);
                    if name == "run.toml" {
                        assert_eq!(
                            read,
                            root.join(".daedalus/run.toml"),
                            "falls back to shared"
                        );
                    }
                    std::fs::create_dir_all(write.parent().unwrap()).unwrap();
                    for _ in 0..50 {
                        std::fs::write(&write, format!("{slug}:{name}")).unwrap();
                    }
                }
            });
        }
    });
    for slug in slugs {
        for name in ["run.toml", "bookmarks.toml"] {
            let (read, write) = edition::project_file_for(&root, slug, name);
            assert_eq!(read, write, "{slug} now reads its own copy");
            assert_eq!(
                std::fs::read_to_string(&write).unwrap(),
                format!("{slug}:{name}")
            );
        }
    }
    assert_eq!(
        std::fs::read_to_string(root.join(".daedalus/run.toml")).unwrap(),
        "shared"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn concurrent_settings_saves_stay_apart() {
    let home = tmp("home");
    let rust = EDITIONS.iter().find(|e| e.slug == "rust").unwrap();
    let editions = [&EDITIONS[0], rust]; // web, rust
    std::thread::scope(|s| {
        for (n, e) in editions.iter().enumerate() {
            let home = home.clone();
            s.spawn(move || {
                let d = Dirs::resolve(&e.dir_name(), &fake_env(&home)).unwrap();
                let mut c = Config::default();
                c.editor.tab_size = 2 + n as u32 * 6; // web 2, rust 8
                c.touch_recent(Path::new("/proj"), e.slug, 1);
                for _ in 0..20 {
                    c.save(&d.config.join("config.toml")).unwrap();
                }
            });
        }
    });
    for (n, e) in editions.iter().enumerate() {
        let d = Dirs::resolve(&e.dir_name(), &fake_env(&home)).unwrap();
        let c = Config::load(&d.config.join("config.toml")).unwrap();
        assert_eq!(c.editor.tab_size, 2 + n as u32 * 6, "{}", e.slug);
        assert_eq!(c.recent_projects.len(), 1);
        assert_eq!(c.recent_projects[0].name, e.slug);
    }
    let _ = std::fs::remove_dir_all(&home);
}

/// Two editions' child processes started side by side see only their own
/// vault on PATH and in their tool variables.
#[cfg(unix)]
#[test]
fn concurrent_child_processes_are_isolated() {
    let home = tmp("procs");
    let picks = [&EDITIONS[7], &EDITIONS[4]]; // python, cpp
    let children: Vec<_> = picks
        .iter()
        .map(|e| {
            let (d, vars, bins) = env_of(e, &home);
            let path = std::env::join_paths(bins.iter().cloned().chain(std::env::split_paths(
                &std::env::var_os("PATH").unwrap_or_default(),
            )))
            .unwrap();
            let child = std::process::Command::new("env")
                .env("PATH", path)
                .envs(vars.iter().map(|(k, v)| (k, v)))
                .stdout(std::process::Stdio::piped())
                .spawn()
                .expect("env");
            (e, d, child)
        })
        .collect();
    let outs: Vec<_> = children
        .into_iter()
        .map(|(e, d, c)| {
            (
                e,
                d,
                String::from_utf8(c.wait_with_output().unwrap().stdout).unwrap(),
            )
        })
        .collect();
    for (i, (e, d, out)) in outs.iter().enumerate() {
        let other = &outs[1 - i].1;
        let first_path = out
            .lines()
            .find_map(|l| l.strip_prefix("PATH="))
            .and_then(|p| p.split(':').next())
            .unwrap();
        assert!(
            Path::new(first_path).starts_with(&d.data),
            "{}: PATH starts {first_path}",
            e.slug
        );
        assert!(out.contains(&format!("DAEDALUS_EDITION={}", e.slug)));
        for line in out.lines().filter(|l| l.contains("daedalus-")) {
            assert!(
                !all_dirs(other)
                    .iter()
                    .any(|o| line.contains(&*o.to_string_lossy())),
                "{} sees another edition: {line}",
                e.slug
            );
        }
    }
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn curation_filters_by_edition() {
    use daedalus_core::Language;
    let by = |slug: &str| EDITIONS.iter().find(|e| e.slug == slug).unwrap();
    let (rust, java, cpp) = (by("rust"), by("java"), by("cpp"));
    assert!(edition::offers_language_in(Some(rust), "Rust"));
    assert!(!edition::offers_language_in(Some(rust), "Java"));
    assert!(
        edition::offers_language_in(None, "Java"),
        "all-languages build"
    );
    // No C or C++ in Java, no Java in C/C++; plain text everywhere.
    for l in [Language::C, Language::Cpp] {
        assert!(!edition::allows_in(Some(java), l) && edition::allows_in(Some(cpp), l));
    }
    assert!(!edition::allows_in(Some(cpp), Language::Java));
    for e in EDITIONS {
        assert!(
            edition::allows_in(Some(e), Language::PlainText),
            "{}",
            e.slug
        );
        // Each edition allows exactly the languages it lists.
        for l in Language::every().filter(|l| *l != Language::PlainText) {
            assert_eq!(
                edition::allows_in(Some(e), l),
                e.languages.is_empty() || e.languages.contains(&l.display_name()),
                "{} / {}",
                e.slug,
                l.display_name()
            );
        }
    }
    assert!(java.tool_windows.contains(&"maven") && !rust.tool_windows.contains(&"maven"));
}
