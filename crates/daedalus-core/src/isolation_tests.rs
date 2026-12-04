//! Edition isolation: every gate, checked as each of the ten editions.
//!
//! A language outside an edition must not be offered, detected, highlighted,
//! served, installed, run or debugged there (no clangd or gdb in Java, no
//! Cargo in C++). The gates all go through [`crate::edition::allows`].

use std::path::Path;

use crate::Language;
use crate::edition::{EDITIONS, allows, as_edition};
use crate::file_ops::NewKind;
use crate::new_project::{Template, WizardState};
use crate::plugins::{Probe, catalog, find};
use crate::run::{RunConfig, RunKind, file_launch};

/// A sample file per built-in language, for the detection checks.
const SAMPLES: &[(&str, Language)] = &[
    ("main.rs", Language::Rust),
    ("Main.kt", Language::Kotlin),
    ("Main.java", Language::Java),
    ("main.py", Language::Python),
    ("app.ts", Language::TypeScript),
    ("app.js", Language::JavaScript),
    ("main.go", Language::Go),
    ("maze.c", Language::C),
    ("maze.cpp", Language::Cpp),
    ("run.sh", Language::Shell),
    ("data.json", Language::Json),
    ("Cargo.toml", Language::Toml),
    ("index.html", Language::Html),
    ("site.css", Language::Css),
];

#[test]
fn java_has_no_c_or_cpp_and_cpp_has_no_jvm() {
    as_edition("java", || {
        for id in [
            "lsp-cpp",
            "dap-gdb",
            "dap-lldb",
            "build-cargo",
            "build-go",
            "dap-debugpy",
        ] {
            assert!(find(id).is_none(), "java lists {id}");
        }
        for id in [
            "build-gradle",
            "build-maven",
            "prof-jvm",
            "vcs-git",
            "prof-sampler",
        ] {
            assert!(find(id).is_some(), "java lacks {id}");
        }
        assert_eq!(
            Language::from_path(Path::new("maze.cpp")),
            Language::PlainText
        );
        assert_eq!(
            Language::from_path(Path::new("maze.h")),
            Language::PlainText
        );
        assert!(crate::lsp::candidates(Language::Cpp).is_empty());
        let err = file_launch(Path::new("/p/maze.c"), "").unwrap_err();
        assert!(err.contains("not part of"), "{err}");
        assert!(
            file_launch(Path::new("/p/start.s"), "").is_err(),
            "assembly is C/C++'s"
        );
    });
    as_edition("cpp", || {
        assert!(find("dap-gdb").is_some() && find("build-gradle").is_none());
        assert!(find("lsp-java").is_none() && find("build-maven").is_none());
        assert_eq!(
            Language::from_path(Path::new("Main.java")),
            Language::PlainText
        );
        assert!(!RunKind::Gradle.in_edition() && !RunKind::Cargo.in_edition());
    });
}

#[test]
fn every_gate_follows_the_edition_list() {
    for e in EDITIONS {
        as_edition(e.slug, || {
            let mut buf = crate::TextBuffer::from_text("x");
            for &(file, lang) in SAMPLES {
                // An empty list (Daedalus Lite) means every language.
                let ok = e.languages.is_empty() || e.languages.contains(&lang.display_name());
                assert_eq!(allows(lang), ok, "{} / {file}", e.slug);
                // Detection, grammar and server all agree with the list.
                let seen = Language::from_path(Path::new(file));
                assert_eq!(seen == lang, ok, "{} detects {file}", e.slug);
                if !ok {
                    assert!(
                        crate::syntax::Syntax::new(lang, &mut buf).is_none(),
                        "{} grammar {file}",
                        e.slug
                    );
                    // Its server only if a listed language shares it
                    // (clangd serves C and C++).
                    let shared = Language::offered().any(|x| {
                        x != Language::PlainText && x.server_family() == lang.server_family()
                    });
                    assert_eq!(
                        crate::lsp::family_in_edition(lang),
                        shared,
                        "{} server {file}",
                        e.slug
                    );
                    if !shared {
                        assert!(
                            crate::lsp::candidates(lang).is_empty(),
                            "{} server {file}",
                            e.slug
                        );
                    }
                }
            }
            // Plugins: every language server listed serves this edition.
            for p in catalog() {
                if let Probe::Lsp(l) = p.probe {
                    assert!(
                        crate::lsp::family_in_edition(l),
                        "{} lists {}",
                        e.slug,
                        p.id
                    );
                }
            }
            // New File and New Project offer nothing from another edition.
            for k in NewKind::all() {
                assert!(allows(k.language()), "{} New File {:?}", e.slug, k);
            }
            let w = WizardState::new(std::env::temp_dir());
            for t in w.visible_templates() {
                assert!(
                    t == Template::Empty || crate::edition::offers_language(t.language()),
                    "{} template {}",
                    e.slug,
                    t.title()
                );
            }
            let t = w.spec.template;
            assert!(
                t == Template::Empty || crate::edition::offers_language(t.language()),
                "{} default template {}",
                e.slug,
                t.title()
            );
            // Run configurations of another edition's kind refuse to launch.
            for kind in RunKind::ALL {
                let r = RunConfig::new("x", kind).launch(Path::new("/p"), &Default::default());
                if !kind.in_edition() {
                    assert!(
                        r.unwrap_err().contains("not part of"),
                        "{} {kind:?}",
                        e.slug
                    );
                }
            }
        });
    }
}
