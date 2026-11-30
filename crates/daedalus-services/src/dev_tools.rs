//! Formatters, linters and test runners per language: the "plugin for every
//! idea" catalog. Plugins lists them (with an install command), and three
//! actions use the first one installed:
//!
//! - Code › Reformat File pipes the editor text through a formatter's
//!   stdin and replaces the text with its stdout (one undo step);
//! - Code › Lint Project and Run › Test Project run a linter / test runner
//!   in the project root through the Run console.
//!
//! Nothing runs without one of those explicit actions. Tools are found on
//! PATH and in this edition's toolchain folders, never in the project.

use std::io::{Read, Write};
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToolKind {
    Formatter,
    Linter,
    TestRunner,
}

impl ToolKind {
    pub fn title(self) -> &'static str {
        match self {
            Self::Formatter => "Formatter",
            Self::Linter => "Linter",
            Self::TestRunner => "Test runner",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DevTool {
    /// Plugin id (`fmt-ruff`, `lint-clippy`, `test-pytest`).
    pub id: &'static str,
    pub name: &'static str,
    pub kind: ToolKind,
    /// Language display names it serves (as in `editions.tsv`).
    pub languages: &'static [&'static str],
    /// Executables that show it is installed (first found wins).
    pub exes: &'static [&'static str],
    pub description: &'static str,
    /// One-line install command typed into a Terminal tab; empty if none.
    pub install: &'static str,
    pub note: &'static str,
    /// Arguments to format stdin to stdout; `{file}` becomes the file name.
    /// Empty: not used by Reformat File.
    pub format: &'static [&'static str],
    /// Program and arguments for Lint Project.
    pub lint: Option<(&'static str, &'static [&'static str])>,
    /// Program and arguments for Test Project.
    pub test: Option<(&'static str, &'static [&'static str])>,
    /// `languages/` icon stem for the plugin badge.
    pub badge: &'static str,
}

const WEB: &[&str] = &[
    "JavaScript",
    "TypeScript",
    "HTML",
    "CSS",
    "SCSS",
    "Less",
    "JSON",
    "Vue",
    "Svelte",
];

macro_rules! tool {
    ($id:literal, $name:literal, $kind:ident, $langs:expr, $exes:expr, $desc:literal,
     install: $install:literal, note: $note:literal, format: $format:expr,
     lint: $lint:expr, test: $test:expr, badge: $badge:literal) => {
        DevTool {
            id: $id,
            name: $name,
            kind: ToolKind::$kind,
            languages: $langs,
            exes: $exes,
            description: $desc,
            install: $install,
            note: $note,
            format: $format,
            lint: $lint,
            test: $test,
            badge: $badge,
        }
    };
}

/// Every tool, formatters first. Order matters: the first installed tool
/// of a kind for a language is the one the actions use.
pub static TOOLS: &[DevTool] = &[
    // ---- formatters --------------------------------------------------------
    tool!("fmt-rustfmt", "rustfmt", Formatter, &["Rust"], &["rustfmt"],
        "The standard Rust formatter; reads rustfmt.toml.",
        install: "rustup component add rustfmt", note: "",
        format: &["--emit", "stdout", "--edition", "2024"], lint: None, test: None, badge: "rust"),
    tool!("fmt-gofmt", "gofmt", Formatter, &["Go"], &["gofmt"],
        "The standard Go formatter.",
        install: "", note: "Comes with Go (Settings › Build › Toolchains installs it).",
        format: &["-s"], lint: Some(("go", &["vet", "./..."])), test: None, badge: "go"),
    tool!("fmt-ruff", "Ruff", Formatter, &["Python"], &["ruff"],
        "Fast Python formatter and linter (Black-compatible style).",
        install: "uv tool install ruff", note: "",
        format: &["format", "--stdin-filename", "{file}", "-"],
        lint: Some(("ruff", &["check", "."])), test: None, badge: "python"),
    tool!("fmt-black", "Black", Formatter, &["Python"], &["black"],
        "The uncompromising Python formatter.",
        install: "uv tool install black", note: "",
        format: &["-q", "--stdin-filename", "{file}", "-"], lint: None, test: None, badge: "python"),
    tool!("fmt-prettier", "Prettier", Formatter, WEB, &["prettier"],
        "Formats JavaScript, TypeScript, HTML, CSS, JSON, Markdown, Vue and Svelte. Reads the project's Prettier config (which may run its JavaScript) when you reformat.",
        install: "npm i -g prettier", note: "",
        format: &["--stdin-filepath", "{file}"], lint: None, test: None, badge: "javascript"),
    tool!("fmt-biome", "Biome", Formatter, &["JavaScript", "TypeScript", "JSON", "CSS"], &["biome"],
        "Formatter and linter for JavaScript, TypeScript, JSON and CSS in one binary.",
        install: "npm i -g @biomejs/biome", note: "",
        format: &["format", "--stdin-file-path={file}"],
        lint: Some(("biome", &["lint", "."])), test: None, badge: "javascript"),
    tool!("fmt-clang-format", "clang-format", Formatter, &["C", "C++"], &["clang-format"],
        "Formats C and C++; reads .clang-format.",
        install: "sudo apt install clang-format", note: "",
        format: &["--assume-filename={file}"], lint: None, test: None, badge: "cpp"),
    tool!("fmt-shfmt", "shfmt", Formatter, &["Shell Script"], &["shfmt"],
        "Formats POSIX shell and Bash scripts.",
        install: "go install mvdan.cc/sh/v3/cmd/shfmt@latest", note: "",
        format: &["-"], lint: None, test: None, badge: "shell"),
    tool!("fmt-taplo", "Taplo", Formatter, &["TOML"], &["taplo"],
        "Formats TOML, including Cargo.toml and pyproject.toml.",
        install: "cargo install taplo-cli --locked", note: "",
        format: &["fmt", "-"], lint: None, test: None, badge: ""),
    tool!("fmt-stylua", "StyLua", Formatter, &["Lua", "Luau"], &["stylua"],
        "Opinionated Lua and Luau formatter.",
        install: "cargo install stylua --locked", note: "",
        format: &["--stdin-filepath", "{file}", "-"], lint: None, test: None, badge: "lua"),
    tool!("fmt-google-java-format", "google-java-format", Formatter, &["Java"], &["google-java-format"],
        "Formats Java source in Google style.",
        install: "", note: "Download google-java-format from its GitHub releases and put it on PATH.",
        format: &["-"], lint: None, test: None, badge: "java"),
    tool!("fmt-ktlint", "ktlint", Formatter, &["Kotlin"], &["ktlint"],
        "Kotlin linter with a built-in formatter.",
        install: "", note: "Download ktlint from its GitHub releases and put it on PATH.",
        format: &["--format", "--stdin", "--log-level=error"],
        lint: Some(("ktlint", &[])), test: None, badge: "kotlin"),
    tool!("fmt-dotnet-format", "dotnet format", Formatter, &["C#", "F#"], &["dotnet"],
        "Formatting and code-style checks for .NET solutions.",
        install: "", note: "Comes with the .NET SDK.",
        format: &[], lint: Some(("dotnet", &["format", "--verify-no-changes"])),
        test: Some(("dotnet", &["test"])), badge: "csharp"),
    tool!("fmt-php-cs-fixer", "PHP CS Fixer", Formatter, &["PHP"], &["php-cs-fixer"],
        "Fixes PHP code to follow PSR-12 and your rules.",
        install: "composer global require friendsofphp/php-cs-fixer", note: "",
        format: &[], lint: Some(("php-cs-fixer", &["fix", "--dry-run", "--diff"])), test: None, badge: "php"),
    tool!("fmt-swift-format", "swift-format", Formatter, &["Swift"], &["swift-format"],
        "The Swift project's formatter.",
        install: "", note: "Comes with Swift 6 toolchains.",
        format: &["format", "--assume-filename", "{file}"],
        lint: None, test: Some(("swift", &["test"])), badge: "swift"),
    tool!("fmt-dart", "dart format", Formatter, &["Dart"], &["dart"],
        "Dart formatter and analyzer from the Dart / Flutter SDK.",
        install: "", note: "Comes with the Dart and Flutter SDKs.",
        format: &[], lint: Some(("dart", &["analyze"])), test: Some(("dart", &["test"])), badge: "dart"),
    tool!("fmt-terraform", "terraform fmt", Formatter, &["Terraform"], &["terraform", "tofu"],
        "Canonical formatting for Terraform / OpenTofu files.",
        install: "", note: "Comes with Terraform and OpenTofu.",
        format: &["fmt", "-"], lint: Some(("terraform", &["validate"])), test: None, badge: "terraform"),
    tool!("fmt-sqlfluff", "SQLFluff", Formatter, &["SQL"], &["sqlfluff"],
        "SQL formatter and linter for many dialects.",
        install: "uv tool install sqlfluff", note: "",
        format: &["format", "-", "--dialect", "ansi"],
        lint: Some(("sqlfluff", &["lint", ".", "--dialect", "ansi"])), test: None, badge: "sql"),
    // ---- linters -----------------------------------------------------------
    tool!("lint-clippy", "Clippy", Linter, &["Rust"], &["cargo-clippy"],
        "Hundreds of Rust lints for correctness, style and speed.",
        install: "rustup component add clippy", note: "",
        format: &[], lint: Some(("cargo", &["clippy", "--color", "never"])), test: None, badge: "rust"),
    tool!("lint-golangci", "golangci-lint", Linter, &["Go"], &["golangci-lint"],
        "Runs dozens of Go linters at once.",
        install: "go install github.com/golangci/golangci-lint/v2/cmd/golangci-lint@latest", note: "",
        format: &[], lint: Some(("golangci-lint", &["run"])), test: None, badge: "go"),
    tool!("lint-mypy", "mypy", Linter, &["Python"], &["mypy"],
        "Static type checker for Python.",
        install: "uv tool install mypy", note: "",
        format: &[], lint: Some(("mypy", &["."])), test: None, badge: "python"),
    tool!("lint-eslint", "ESLint", Linter, WEB, &["eslint"],
        "The JavaScript / TypeScript linter. Loads the project's eslint config (JavaScript) when you lint.",
        install: "npm i -g eslint", note: "",
        format: &[], lint: Some(("eslint", &["."])), test: None, badge: "javascript"),
    tool!("lint-shellcheck", "ShellCheck", Linter, &["Shell Script"], &["shellcheck"],
        "Finds bugs in shell scripts.",
        install: "sudo apt install shellcheck", note: "",
        format: &[],
        lint: Some(("sh", &["-c", "find . -name '*.sh' -not -path './.git/*' -print0 | xargs -0 shellcheck"])),
        test: None, badge: "shell"),
    tool!("lint-cppcheck", "Cppcheck", Linter, &["C", "C++"], &["cppcheck"],
        "Static analysis for C and C++.",
        install: "sudo apt install cppcheck", note: "",
        format: &[], lint: Some(("cppcheck", &["--enable=warning,style", "--quiet", "."])), test: None, badge: "cpp"),
    tool!("lint-rubocop", "RuboCop", Linter, &["Ruby"], &["rubocop"],
        "Ruby linter and formatter.",
        install: "gem install --user-install rubocop", note: "",
        format: &[], lint: Some(("rubocop", &[])), test: None, badge: "ruby"),
    tool!("lint-luacheck", "luacheck", Linter, &["Lua"], &["luacheck"],
        "Static analyser for Lua.",
        install: "luarocks install --local luacheck", note: "",
        format: &[], lint: Some(("luacheck", &["."])), test: None, badge: "lua"),
    tool!("lint-yamllint", "yamllint", Linter, &["YAML"], &["yamllint"],
        "Checks YAML syntax and style.",
        install: "uv tool install yamllint", note: "",
        format: &[], lint: Some(("yamllint", &["."])), test: None, badge: "yaml"),
    tool!("lint-hadolint", "Hadolint", Linter, &["Dockerfile"], &["hadolint"],
        "Dockerfile linter with ShellCheck inside RUN lines.",
        install: "", note: "Download hadolint from its GitHub releases and put it on PATH.",
        format: &[], lint: Some(("hadolint", &["Dockerfile"])), test: None, badge: "docker"),
    tool!("lint-tflint", "TFLint", Linter, &["Terraform"], &["tflint"],
        "Terraform linter for provider-specific mistakes.",
        install: "", note: "Download tflint from its GitHub releases and put it on PATH.",
        format: &[], lint: Some(("tflint", &["--recursive"])), test: None, badge: "terraform"),
    tool!("lint-phpstan", "PHPStan", Linter, &["PHP"], &["phpstan"],
        "Finds bugs in PHP without running it (reads phpstan.neon).",
        install: "composer global require phpstan/phpstan", note: "",
        format: &[], lint: Some(("phpstan", &["analyse", "--no-progress"])), test: None, badge: "php"),
    tool!("lint-swiftlint", "SwiftLint", Linter, &["Swift"], &["swiftlint"],
        "Style and convention checks for Swift.",
        install: "", note: "Install SwiftLint with Homebrew (brew install swiftlint) or from its releases.",
        format: &[], lint: Some(("swiftlint", &[])), test: None, badge: "swift"),
    // ---- test runners ------------------------------------------------------
    tool!("test-cargo", "cargo test", TestRunner, &["Rust"], &["cargo"],
        "Runs the crate's unit, integration and doc tests.",
        install: "", note: "Comes with Rust (Settings › Build › Toolchains installs it).",
        format: &[], lint: None, test: Some(("cargo", &["test", "--color", "never"])), badge: "rust"),
    tool!("test-nextest", "cargo-nextest", TestRunner, &["Rust"], &["cargo-nextest"],
        "A faster test runner for Rust with per-test isolation.",
        install: "cargo install cargo-nextest --locked", note: "",
        format: &[], lint: None, test: Some(("cargo", &["nextest", "run"])), badge: "rust"),
    tool!("test-go", "go test", TestRunner, &["Go"], &["go"],
        "Runs every package's tests.",
        install: "", note: "Comes with Go.",
        format: &[], lint: None, test: Some(("go", &["test", "./..."])), badge: "go"),
    tool!("test-pytest", "pytest", TestRunner, &["Python"], &["pytest"],
        "The Python test runner. In a uv project, `uv run pytest` uses the project's environment.",
        install: "uv tool install pytest", note: "",
        format: &[], lint: None, test: Some(("pytest", &["-q"])), badge: "python"),
    tool!("test-npm", "npm test", TestRunner, WEB, &["npm"],
        "Runs the project's \"test\" script (Vitest, Jest, …).",
        install: "", note: "Comes with Node.js.",
        format: &[], lint: None, test: Some(("npm", &["test"])), badge: "javascript"),
    tool!("test-ctest", "CTest", TestRunner, &["C", "C++"], &["ctest"],
        "Runs CMake tests from the build folder.",
        install: "sudo apt install cmake", note: "",
        format: &[], lint: None,
        test: Some(("ctest", &["--test-dir", "build", "--output-on-failure"])), badge: "cpp"),
    tool!("test-bats", "Bats", TestRunner, &["Shell Script"], &["bats"],
        "Bash Automated Testing System.",
        install: "sudo apt install bats", note: "",
        format: &[], lint: None, test: Some(("bats", &["test"])), badge: "shell"),
    tool!("test-phpunit", "PHPUnit", TestRunner, &["PHP"], &["phpunit"],
        "The PHP test framework.",
        install: "composer global require phpunit/phpunit", note: "",
        format: &[], lint: None, test: Some(("phpunit", &[])), badge: "php"),
    tool!("test-rspec", "RSpec", TestRunner, &["Ruby"], &["rspec"],
        "Behaviour-driven testing for Ruby.",
        install: "gem install --user-install rspec", note: "",
        format: &[], lint: None, test: Some(("rspec", &[])), badge: "ruby"),
    tool!("test-busted", "busted", TestRunner, &["Lua", "Luau"], &["busted"],
        "Unit testing for Lua.",
        install: "luarocks install --local busted", note: "",
        format: &[], lint: None, test: Some(("busted", &[])), badge: "lua"),
    tool!("test-flutter", "flutter test", TestRunner, &["Dart"], &["flutter"],
        "Runs Flutter widget and unit tests.",
        install: "", note: "Comes with the Flutter SDK.",
        format: &[], lint: None, test: Some(("flutter", &["test"])), badge: "dart"),
];

pub fn find(id: &str) -> Option<&'static DevTool> {
    TOOLS.iter().find(|t| t.id == id)
}

/// Tools this edition offers (by its language list).
pub fn in_edition() -> impl Iterator<Item = &'static DevTool> {
    TOOLS.iter().filter(|t| {
        t.languages
            .iter()
            .any(|l| crate::edition::offers_language(l))
    })
}

/// Whether a tool's program is on PATH or in the toolchain folders.
pub fn installed(t: &DevTool) -> Option<String> {
    t.exes.iter().find_map(|e| crate::lsp::which(e))
}

/// Formatters for `language` (display name) that can format stdin, in
/// catalog order.
pub fn formatters_for(language: &str) -> impl Iterator<Item = &'static DevTool> {
    TOOLS
        .iter()
        .filter(move |t| !t.format.is_empty() && t.languages.contains(&language))
}

/// The first installed tool of this edition that can lint (`kind` =
/// Linter) or test (`TestRunner`), with the program and arguments.
pub fn first_runner(kind: ToolKind) -> Option<(&'static DevTool, &'static str, Vec<String>)> {
    in_edition().find_map(|t| {
        let (prog, args) = match kind {
            ToolKind::Linter => t.lint?,
            ToolKind::TestRunner => t.test?,
            ToolKind::Formatter => return None,
        };
        installed(t)?;
        crate::lsp::which(prog)?;
        Some((t, prog, args.iter().map(|a| (*a).to_owned()).collect()))
    })
}

/// Run formatter `t` on `text` (stdin → stdout) with `dir` as working
/// folder so it finds the project's style file. Gives up after `timeout`.
pub fn format_text(
    t: &DevTool,
    text: &str,
    file_name: &str,
    dir: Option<&Path>,
    timeout: Duration,
) -> Result<String, String> {
    let exe = installed(t).ok_or_else(|| format!("{} is not installed", t.name))?;
    let args: Vec<String> = t
        .format
        .iter()
        .map(|a| a.replace("{file}", file_name))
        .collect();
    let mut cmd = crate::lsp::tool_command(&exe);
    cmd.args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(d) = dir {
        cmd.current_dir(d);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Cannot start {}: {e}", t.name))?;
    let mut stdin = child.stdin.take().expect("piped");
    let input = text.to_owned();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(input.as_bytes());
    });
    let mut stdout = child.stdout.take().expect("piped");
    let stderr = child.stderr.take().expect("piped");
    let out_t = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = stdout.read_to_end(&mut b);
        b
    });
    let err_t = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = stderr.take(64 * 1024).read_to_end(&mut b);
        b
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "{} took longer than {}s",
                    t.name,
                    timeout.as_secs()
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(e.to_string()),
        }
    };
    let _ = writer.join();
    let out = out_t.join().unwrap_or_default();
    let err = err_t.join().unwrap_or_default();
    if !status.success() {
        let msg = String::from_utf8_lossy(&err);
        let first = msg.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
        return Err(format!("{} failed: {first}", t.name));
    }
    let out = String::from_utf8(out).map_err(|_| format!("{} wrote non-UTF-8 text", t.name))?;
    if out.trim().is_empty() && !text.trim().is_empty() {
        return Err(format!("{} returned nothing", t.name));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_consistent() {
        let mut ids: Vec<_> = TOOLS.iter().map(|t| t.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), TOOLS.len(), "duplicate ids");
        for t in TOOLS {
            let prefix = match t.kind {
                ToolKind::Formatter => "fmt-",
                ToolKind::Linter => "lint-",
                ToolKind::TestRunner => "test-",
            };
            assert!(t.id.starts_with(prefix), "{}", t.id);
            assert!(!t.languages.is_empty() && !t.exes.is_empty(), "{}", t.id);
            assert!(
                !t.format.is_empty() || t.lint.is_some() || t.test.is_some(),
                "{} does nothing",
                t.id
            );
            assert!(!t.install.is_empty() || !t.note.is_empty(), "{}", t.id);
        }
    }

    #[test]
    fn every_edition_gets_tools_of_its_own_languages() {
        for slug in [
            "web",
            "java",
            "cs",
            "cpp",
            "rust",
            "python",
            "scripting",
            "go",
            "mobile",
            "devops",
            "php",
        ] {
            crate::edition::as_edition(slug, || {
                let tools: Vec<_> = in_edition().collect();
                assert!(!tools.is_empty(), "{slug} has no dev tools");
                assert!(
                    tools.iter().any(|t| t.lint.is_some() || t.test.is_some()),
                    "{slug} cannot lint or test"
                );
            });
        }
        crate::edition::as_edition("python", || {
            assert!(in_edition().all(|t| t.languages.contains(&"Python")
                || t.languages.contains(&"TOML")
                || t.languages.contains(&"Markdown")));
        });
    }

    #[test]
    fn formatter_args_fill_in_the_file_name() {
        let ruff = find("fmt-ruff").unwrap();
        assert!(ruff.format.contains(&"{file}"));
        assert_eq!(formatters_for("Python").next().unwrap().id, "fmt-ruff");
        assert!(formatters_for("Brainfuck").next().is_none());
    }

    #[cfg(unix)]
    #[test]
    fn format_text_pipes_through_the_tool() {
        let t = DevTool {
            id: "fmt-test",
            name: "tr",
            kind: ToolKind::Formatter,
            languages: &["Rust"],
            exes: &["tr"],
            description: "",
            install: "",
            note: "x",
            format: &["a-z", "A-Z"],
            lint: None,
            test: None,
            badge: "",
        };
        if installed(&t).is_none() {
            return;
        }
        let out = format_text(&t, "abc\n", "x.rs", None, Duration::from_secs(5)).unwrap();
        assert_eq!(out, "ABC\n");
    }
}
