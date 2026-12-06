//! Build › Build Project, Rebuild Project and Clean Project: the project's
//! own build tool, picked from its build files, run in the Run console.
//!
//! | Tool   | Build                       | Clean            |
//! |--------|-----------------------------|------------------|
//! | Cargo  | `cargo build` (+ build args) | `cargo clean`    |
//! | Gradle | `gradle assemble`           | `gradle clean`   |
//! | Maven  | `mvn -B compile`            | `mvn -B clean`   |
//! | Go     | `go build ./...`            | `go clean ./...` |
//! | npm    | `npm run build`             | `npm run clean`  |
//! | uv     | `uv build` (or `uv sync`)   | (none)           |
//!
//! Rebuild is Clean then Build. Gradle and Maven use the project's wrapper
//! like run configurations do.

use std::path::Path;

use crate::config::Config;
use crate::run::{Launch, RunInput, RunKind, wrapper_or};

/// What the Build menu asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BuildAction {
    Build,
    Rebuild,
    Clean,
}

impl BuildAction {
    pub fn title(self) -> &'static str {
        match self {
            Self::Build => "Build Project",
            Self::Rebuild => "Rebuild Project",
            Self::Clean => "Clean Project",
        }
    }
}

/// Build files, in the order they are looked for.
const BUILD_FILES: &[(&str, RunKind)] = &[
    ("Cargo.toml", RunKind::Cargo),
    ("build.gradle.kts", RunKind::Gradle),
    ("build.gradle", RunKind::Gradle),
    ("settings.gradle.kts", RunKind::Gradle),
    ("settings.gradle", RunKind::Gradle),
    ("pom.xml", RunKind::Maven),
    ("go.mod", RunKind::Go),
    ("package.json", RunKind::Npm),
    ("pyproject.toml", RunKind::Uv),
];

/// The project's build tool: the first build file found at its root whose
/// tool belongs to this edition.
pub fn detect(root: &Path) -> Option<RunKind> {
    BUILD_FILES
        .iter()
        .find(|(file, kind)| kind.in_edition() && root.join(file).is_file())
        .map(|(_, kind)| *kind)
}

/// The processes `action` runs, one after another (stop at the first
/// failure).
///
/// # Errors
///
/// When the project has no build file this edition knows, or its tool has
/// no such step (an npm project without a `build`/`clean` script, Clean
/// with uv).
pub fn steps(root: &Path, action: BuildAction, config: &Config) -> Result<Vec<Launch>, String> {
    let kind = detect(root).ok_or_else(|| {
        let files: Vec<&str> = BUILD_FILES
            .iter()
            .filter(|(_, k)| k.in_edition())
            .map(|(f, _)| *f)
            .collect();
        format!("No build file at the project root ({})", files.join(", "))
    })?;
    Ok(match action {
        BuildAction::Build => vec![step(root, kind, Phase::Build, config)?],
        BuildAction::Clean => vec![step(root, kind, Phase::Clean, config)?],
        BuildAction::Rebuild => vec![
            step(root, kind, Phase::Clean, config)?,
            step(root, kind, Phase::Build, config)?,
        ],
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Build,
    Clean,
}

fn step(root: &Path, kind: RunKind, phase: Phase, config: &Config) -> Result<Launch, String> {
    let clean = phase == Phase::Clean;
    let mut env: Vec<(String, String)> = Vec::new();
    let owned = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let (program, args) = match kind {
        RunKind::Cargo => {
            env.push(("CARGO_TERM_COLOR".into(), "never".into()));
            if clean {
                ("cargo".to_owned(), owned(&["clean"]))
            } else {
                let mut a = owned(&["build", "--color", "never"]);
                a.extend(
                    config
                        .build
                        .cargo_args
                        .split_whitespace()
                        .map(str::to_owned),
                );
                ("cargo".to_owned(), a)
            }
        }
        RunKind::Gradle => {
            let mut a = owned(&[if clean { "clean" } else { "assemble" }, "--console=plain"]);
            if config.build.gradle_offline {
                a.push("--offline".into());
            }
            let tool = wrapper_or(root, config.build.gradle_use_wrapper, "gradlew", "gradle");
            (tool, a)
        }
        RunKind::Maven => (
            wrapper_or(root, true, "mvnw", "mvn"),
            owned(&["-B", if clean { "clean" } else { "compile" }]),
        ),
        RunKind::Go => (
            "go".to_owned(),
            owned(&[if clean { "clean" } else { "build" }, "./..."]),
        ),
        RunKind::Npm => {
            let script = if clean { "clean" } else { "build" };
            if !npm_has_script(root, script) {
                return Err(format!("package.json has no \"{script}\" script"));
            }
            env.push(("FORCE_COLOR".into(), "0".into()));
            ("npm".to_owned(), owned(&["run", script]))
        }
        RunKind::Uv => {
            if clean {
                return Err("uv has no clean step: delete dist/ to start over".into());
            }
            env.push(("NO_COLOR".into(), "1".into()));
            // A package builds its distributions; a plain project only
            // needs its environment in sync.
            let sub = if has_build_system(root) {
                "build"
            } else {
                "sync"
            };
            ("uv".to_owned(), owned(&[sub]))
        }
        RunKind::Shell => return Err("Shell commands have no build step".into()),
    };
    let what = if clean { "Clean" } else { "Build" };
    Ok(Launch {
        name: format!("{what} ({})", kind.title()),
        program,
        args,
        cwd: root.to_path_buf(),
        env,
        input: RunInput::Pipes,
    })
}

fn npm_has_script(root: &Path, script: &str) -> bool {
    std::fs::read_to_string(root.join("package.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("scripts")?.get(script).map(|_| ()))
        .is_some()
}

fn has_build_system(root: &Path) -> bool {
    std::fs::read_to_string(root.join("pyproject.toml"))
        .ok()
        .and_then(|t| t.parse::<toml::Table>().ok())
        .is_some_and(|t| t.contains_key("build-system"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(files: &[(&str, &str)]) -> tempdir::Dir {
        let d = tempdir::Dir::new();
        for (name, text) in files {
            std::fs::write(d.path().join(name), text).unwrap();
        }
        d
    }

    /// A temporary folder removed on drop.
    mod tempdir {
        pub struct Dir(std::path::PathBuf);
        impl Dir {
            pub fn new() -> Self {
                use std::sync::atomic::{AtomicU32, Ordering};
                static N: AtomicU32 = AtomicU32::new(0);
                let p = std::env::temp_dir().join(format!(
                    "daedalus-build-{}-{}",
                    std::process::id(),
                    N.fetch_add(1, Ordering::Relaxed)
                ));
                let _ = std::fs::remove_dir_all(&p);
                std::fs::create_dir_all(&p).unwrap();
                Self(p)
            }
            pub fn path(&self) -> &std::path::Path {
                &self.0
            }
        }
        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    fn lines(steps: &[Launch]) -> Vec<String> {
        steps
            .iter()
            .map(|l| format!("{} {}", l.program, l.args.join(" ")))
            .collect()
    }

    #[test]
    fn rebuild_is_clean_then_build_with_the_build_args() {
        if !RunKind::Cargo.in_edition() {
            return;
        }
        let p = project(&[("Cargo.toml", "[package]")]);
        let mut config = Config::default();
        config.build.cargo_args = "--release".into();
        let steps = steps(p.path(), BuildAction::Rebuild, &config).unwrap();
        assert_eq!(
            lines(&steps),
            ["cargo clean", "cargo build --color never --release"]
        );
        assert_eq!(steps[1].cwd, p.path());
        assert_eq!(steps[1].name, "Build (Cargo)");
    }

    #[test]
    fn missing_build_files_and_scripts_are_explained() {
        let empty = project(&[]);
        let e = steps(empty.path(), BuildAction::Build, &Config::default()).unwrap_err();
        assert!(e.starts_with("No build file"), "{e}");
        if RunKind::Npm.in_edition() {
            let p = project(&[("package.json", r#"{"scripts":{"build":"vite build"}}"#)]);
            assert_eq!(
                lines(&steps(p.path(), BuildAction::Build, &Config::default()).unwrap()),
                ["npm run build"]
            );
            let e = steps(p.path(), BuildAction::Clean, &Config::default()).unwrap_err();
            assert!(e.contains("\"clean\""), "{e}");
        }
    }
}
