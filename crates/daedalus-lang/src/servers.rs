//! How a user can get an external language server, as text only.
//!
//! The IDE never downloads or installs servers. Every language is served
//! by the bundled `daedalus-ls` (`daedalus-ls`); a richer server
//! the user installed themselves is found on `PATH` or in the usual
//! toolchain folders and preferred when present. A [`Recipe`] is only the
//! hint shown next to a missing server ("pip install basedpyright").

use std::path::Path;

use crate::language::Language;

/// A server that can serve a language, tried in order.
#[derive(Clone, Copy, Debug)]
pub struct ServerCandidate {
    pub exe: &'static str,
    pub args: &'static [&'static str],
    /// Extra check on a found program (`tsc` serves LSP only from v7).
    pub accept: Option<fn(&Path) -> bool>,
}

/// How a person would install a language's server themselves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recipe {
    Npm(&'static [&'static str]),
    Pip(&'static [&'static str]),
    Rustup(&'static str),
    Go(&'static str),
    Cargo(&'static [&'static str]),
    Dotnet(&'static str),
    /// Free text ("Download marksman from its GitHub releases…").
    Manual(&'static str),
}

/// The setup hint for `lang`'s server family.
pub fn recipe(lang: Language) -> Recipe {
    match lang.server_family() {
        Language::Rust => Recipe::Rustup("rust-analyzer"),
        Language::Python => Recipe::Pip(&["basedpyright"]),
        Language::TypeScript => Recipe::Npm(&["-g", "typescript@7"]),
        Language::Go => Recipe::Go("golang.org/x/tools/gopls"),
        Language::Shell => Recipe::Npm(&["-g", "bash-language-server"]),
        Language::Json | Language::Html | Language::Css => {
            Recipe::Npm(&["-g", "vscode-langservers-extracted"])
        }
        Language::Vue => Recipe::Npm(&["-g", "@vue/language-server@2"]),
        Language::Svelte => Recipe::Npm(&["-g", "svelte-language-server"]),
        Language::Toml => Recipe::Cargo(&["taplo-cli", "--locked", "--features", "lsp"]),
        Language::Kotlin => Recipe::Manual(
            "Install kotlin-language-server (github.com/fwcd/kotlin-language-server) and put it on PATH.",
        ),
        Language::Java => {
            Recipe::Manual("Install Eclipse JDT LS (jdtls) and Java 21+ and put jdtls on PATH.")
        }
        Language::Cpp => Recipe::Manual("Install clangd from your package manager."),
        Language::Markdown => {
            Recipe::Manual("Install marksman from its GitHub releases and put it on PATH.")
        }
        Language::Extra(_) => lang.extra().map_or(Recipe::Manual(""), |l| l.recipe),
        _ => Recipe::Manual(""),
    }
}

impl Recipe {
    /// The command, as a person would type it.
    pub fn describe(self) -> String {
        match self {
            Self::Npm(p) => format!("npm install {}", p.join(" ")),
            Self::Pip(p) => format!("pip install {}", p.join(" ")),
            Self::Rustup(c) => format!("rustup component add {c}"),
            Self::Go(m) => format!("go install {m}@latest"),
            Self::Cargo(a) => format!("cargo install {}", a.join(" ")),
            Self::Dotnet(t) => format!("dotnet tool install --global {t}"),
            Self::Manual(t) => t.to_owned(),
        }
    }
}

/// Major version of the npm package a program in `node_modules/.bin`
/// (or a global symlink to it) belongs to.
pub fn npm_package_major(program: &Path) -> Option<u64> {
    let real = program.canonicalize().ok()?;
    // …/<package>/bin/<exe> → …/<package>/package.json
    let pkg = real.parent()?.parent()?.join("package.json");
    let text = std::fs::read_to_string(pkg).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    v.get("version")?.as_str()?.split('.').next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hints_are_commands_or_text_never_urls_to_fetch() {
        for l in Language::every() {
            let h = recipe(l).describe();
            assert!(!h.contains("curl") && !h.contains("wget"), "{l:?}: {h}");
        }
        assert_eq!(
            recipe(Language::Python).describe(),
            "pip install basedpyright"
        );
    }
}
