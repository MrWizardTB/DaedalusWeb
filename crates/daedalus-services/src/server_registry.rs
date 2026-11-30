//! Language-server registry: the servers that can serve each language,
//! where they come from (names and links from <https://langserver.org>),
//! and the order Daedalus tries them in.
//!
//! The order: installed servers that only read the project ([`AUTOMATIC`]),
//! then the bundled `daedalus-ls`, then the rest of the edition's list from
//! [`crate::lsp::candidates`], which start only when the user picks one
//! (Settings › Language Servers moves it to the front): they build or run
//! project code, or download schemas. Languages outside the edition list
//! nothing.

use std::path::PathBuf;

use crate::Language;
use crate::lsp::ServerCandidate;

/// What langserver.org says about one server program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServerEntry {
    pub exe: &'static str,
    pub name: &'static str,
    pub homepage: &'static str,
    pub maintainer: &'static str,
    /// Listed on langserver.org (false: a newer server it does not list).
    pub on_langserver_org: bool,
}

const fn e(
    exe: &'static str,
    name: &'static str,
    homepage: &'static str,
    maintainer: &'static str,
) -> ServerEntry {
    ServerEntry {
        exe,
        name,
        homepage,
        maintainer,
        on_langserver_org: true,
    }
}

const fn unlisted(
    exe: &'static str,
    name: &'static str,
    homepage: &'static str,
    maintainer: &'static str,
) -> ServerEntry {
    ServerEntry {
        exe,
        name,
        homepage,
        maintainer,
        on_langserver_org: false,
    }
}

/// The bundled fallback server (`crates/daedalus-app/src/bin/daedalus_ls.rs`).
pub const BUILTIN_EXE: &str = "daedalus-ls";

pub const BUILTIN: ServerCandidate = ServerCandidate {
    exe: BUILTIN_EXE,
    args: &[],
    accept: None,
};

/// Servers used without being picked, when installed: they only read the
/// project's files. Not here: servers that build or run project code on
/// start (rust-analyzer runs build scripts, jdtls and the Kotlin servers
/// run Gradle, gopls runs `go list` and may fetch a toolchain, csharp-ls
/// runs MSBuild, sourcekit-lsp, zls, elixir-ls, metals build), servers that
/// run the project's own interpreter (pyright, basedpyright, jedi, pylsp
/// plugins), servers that download schemas (JSON, TOML, YAML), servers that
/// load TypeScript from `node_modules` (typescript-language-server, Vue,
/// Svelte) and lint-only servers (ruff).
pub const AUTOMATIC: &[&str] = &[
    "clangd",
    "ccls",
    "tsgo",
    "tsc",
    "vscode-html-language-server",
    "vscode-css-language-server",
    "bash-language-server",
    "marksman",
    "dockerfile-language-server",
    "docker-langserver",
    "fortls",
    "glsl-language-server",
    "glslls",
    "vim-language-server",
];

/// Whether `exe` starts without being picked when it is installed.
pub fn starts_automatically(exe: &str) -> bool {
    AUTOMATIC.contains(&exe)
}

/// Taken from langserver.org's implementation table on 2026-11-29.
pub static KNOWN: &[ServerEntry] = &[
    unlisted(
        BUILTIN_EXE,
        "Daedalus Basic",
        "",
        "Daedalus (built in: outline, completion, definition, hover, references, scope-aware rename, parameter info, highlights, symbols, syntax errors)",
    ),
    e(
        "rust-analyzer",
        "rust-analyzer",
        "https://github.com/rust-analyzer/rust-analyzer",
        "Aleksey Kladov and contributors",
    ),
    e(
        "kotlin-language-server",
        "KotlinLanguageServer",
        "https://github.com/fwcd/KotlinLanguageServer",
        "fwcd",
    ),
    unlisted(
        "kotlin-lsp",
        "Kotlin LSP",
        "https://github.com/Kotlin/kotlin-lsp",
        "JetBrains",
    ),
    e(
        "jdtls",
        "eclipse.jdt.ls",
        "https://github.com/eclipse/eclipse.jdt.ls",
        "Eclipse Foundation, Red Hat, Microsoft",
    ),
    unlisted(
        "basedpyright-langserver",
        "basedpyright",
        "https://github.com/DetachHead/basedpyright",
        "DetachHead",
    ),
    e(
        "pyright-langserver",
        "pyright",
        "https://github.com/microsoft/pyright",
        "Microsoft",
    ),
    e(
        "pylsp",
        "python-lsp-server",
        "https://github.com/python-lsp/python-lsp-server",
        "python-lsp",
    ),
    e(
        "jedi-language-server",
        "jedi-language-server",
        "https://github.com/pappasam/jedi-language-server",
        "Samuel Roeca",
    ),
    unlisted(
        "ruff",
        "Ruff",
        "https://github.com/astral-sh/ruff",
        "Astral",
    ),
    unlisted(
        "tsc",
        "TypeScript 7 (tsc --lsp)",
        "https://github.com/microsoft/typescript-go",
        "Microsoft",
    ),
    unlisted(
        "tsgo",
        "TypeScript native preview",
        "https://github.com/microsoft/typescript-go",
        "Microsoft",
    ),
    e(
        "typescript-language-server",
        "typescript-language-server",
        "https://github.com/theia-ide/typescript-language-server",
        "TypeFox",
    ),
    e(
        "gopls",
        "gopls",
        "https://github.com/golang/tools/tree/master/gopls",
        "Go Team",
    ),
    e(
        "clangd",
        "clangd",
        "https://github.com/llvm/llvm-project/tree/main/clang-tools-extra/clangd",
        "LLVM Team",
    ),
    e("ccls", "ccls", "https://github.com/MaskRay/ccls", "MaskRay"),
    e(
        "bash-language-server",
        "bash-language-server",
        "https://github.com/bash-lsp/bash-language-server",
        "Mads Hartmann",
    ),
    e(
        "vscode-json-language-server",
        "vscode json-language-features",
        "https://github.com/microsoft/vscode/tree/main/extensions/json-language-features/server",
        "Microsoft",
    ),
    unlisted(
        "taplo",
        "Taplo",
        "https://github.com/tamasfe/taplo",
        "tamasfe",
    ),
    e(
        "marksman",
        "marksman",
        "https://github.com/artempyanykh/marksman",
        "Artem Pianykh",
    ),
    e(
        "vscode-html-language-server",
        "vscode html extension",
        "https://github.com/Microsoft/vscode/tree/main/extensions/html",
        "Microsoft",
    ),
    e(
        "vscode-css-language-server",
        "vscode css extension",
        "https://github.com/Microsoft/vscode/tree/main/extensions/css",
        "Microsoft",
    ),
    unlisted(
        "vue-language-server",
        "Vue language tools",
        "https://github.com/vuejs/language-tools",
        "Vue",
    ),
    unlisted(
        "svelteserver",
        "Svelte language server",
        "https://github.com/sveltejs/language-tools",
        "Svelte",
    ),
    e(
        "csharp-ls",
        "csharp-language-server",
        "https://github.com/razzmatazz/csharp-language-server",
        "Saulius Menkevičius",
    ),
    e(
        "OmniSharp",
        "OmniSharp",
        "https://github.com/OmniSharp/csharp-language-server-protocol",
        "OmniSharp",
    ),
    e(
        "fsautocomplete",
        "FsAutoComplete",
        "https://github.com/fsharp/FsAutoComplete",
        "Ionide",
    ),
    e(
        "solargraph",
        "solargraph",
        "https://github.com/castwide/solargraph",
        "Fred Snyder",
    ),
    e(
        "ruby-lsp",
        "ruby-lsp",
        "https://github.com/Shopify/ruby-lsp",
        "Shopify",
    ),
    e(
        "lua-language-server",
        "lua-language-server",
        "https://github.com/LuaLS/lua-language-server",
        "LuaLS",
    ),
    e(
        "lua-lsp",
        "lua-lsp",
        "https://github.com/Alloyed/lua-lsp",
        "Alloyed",
    ),
    e(
        "dart",
        "Dart analysis server",
        "https://github.com/dart-lang/sdk/blob/master/pkg/analysis_server/tool/lsp_spec/README.md",
        "Dart Team",
    ),
    e(
        "sourcekit-lsp",
        "sourcekit-lsp",
        "https://github.com/apple/sourcekit-lsp",
        "Apple Inc",
    ),
    e(
        "yaml-language-server",
        "yaml-language-server",
        "https://github.com/redhat-developer/yaml-language-server",
        "Red Hat",
    ),
    e(
        "docker-langserver",
        "dockerfile-language-server-nodejs",
        "https://github.com/rcjsuen/dockerfile-language-server-nodejs",
        "Remy Suen",
    ),
    e(
        "terraform-ls",
        "terraform-ls",
        "https://github.com/hashicorp/terraform-ls",
        "Hashicorp",
    ),
    e(
        "terraform-lsp",
        "terraform-lsp",
        "https://github.com/juliosueiras/terraform-lsp",
        "Julio Tain Sueiras",
    ),
    e(
        "lemminx",
        "lsp4xml (LemMinX)",
        "https://github.com/angelozerr/lsp4xml",
        "Red Hat and Angelo ZERR",
    ),
    e(
        "phpactor",
        "phpactor",
        "https://github.com/phpactor/phpactor",
        "Dan Leech",
    ),
    e(
        "php-language-server",
        "php-language-server",
        "https://github.com/felixfbecker/php-language-server",
        "Felix Becker",
    ),
    e(
        "phpantom_lsp",
        "phpantom_lsp",
        "https://github.com/PHPantom-dev/phpantom_lsp",
        "AJenbo",
    ),
    e(
        "psalm-language-server",
        "psalm",
        "https://github.com/vimeo/psalm",
        "Matt Brown",
    ),
    e(
        "metals",
        "metals",
        "https://github.com/scalameta/metals",
        "Scalameta",
    ),
    e(
        "groovy-language-server",
        "groovy-language-server",
        "https://github.com/prominic/groovy-language-server",
        "Prominic",
    ),
    e(
        "zls",
        "zls",
        "https://github.com/zigtools/zls",
        "zigtools and contributors",
    ),
    e(
        "elixir-ls",
        "elixir-ls",
        "https://github.com/elixir-lsp/elixir-ls",
        "Elixir LSP",
    ),
    e(
        "haskell-language-server-wrapper",
        "haskell-language-server",
        "https://github.com/haskell/haskell-language-server",
        "Haskell",
    ),
    e(
        "haskell-language-server",
        "haskell-language-server",
        "https://github.com/haskell/haskell-language-server",
        "Haskell",
    ),
    e(
        "ocamllsp",
        "ocaml-lsp",
        "https://github.com/ocaml/ocaml-lsp",
        "OCaml",
    ),
    e(
        "perlnavigator",
        "PerlNavigator",
        "https://github.com/bscan/PerlNavigator",
        "Brian Scannell",
    ),
    e(
        "nimlsp",
        "nimlsp",
        "https://github.com/PMunch/nimlsp",
        "PMunch",
    ),
    e(
        "crystalline",
        "crystalline",
        "https://github.com/elbywan/crystalline",
        "Julien Elbaz and contributors",
    ),
    e(
        "clojure-lsp",
        "clojure-lsp",
        "https://github.com/snoe/clojure-lsp",
        "snoe",
    ),
    e(
        "erlang_ls",
        "erlang_ls",
        "https://github.com/erlang-ls/erlang_ls",
        "Roberto Aloi, Juan Facorro and other contributors",
    ),
    e(
        "elm-language-server",
        "elm-language-server",
        "https://github.com/elm-tooling/elm-language-server",
        "Elm Tooling",
    ),
    e(
        "texlab",
        "texlab",
        "https://github.com/efoerster/texlab",
        "Eric Förster",
    ),
    e(
        "fortls",
        "fortran-language-server",
        "https://github.com/hansec/fortran-language-server",
        "Chris Hansen",
    ),
    e(
        "serve-d",
        "serve-d",
        "https://github.com/Pure-D/serve-d",
        "WebFreak001",
    ),
];

/// langserver.org's entry for `exe`, if it has one.
pub fn entry(exe: &str) -> Option<&'static ServerEntry> {
    KNOWN.iter().find(|e| e.exe == exe)
}

/// Display name for `exe`: langserver.org's name, else the program name.
pub fn display_name(exe: &str) -> &str {
    entry(exe).map_or(exe, |e| e.name)
}

/// Whether the bundled server may serve `lang` in this edition.
fn builtin_serves(lang: Language) -> bool {
    lang != Language::PlainText && crate::lsp::family_in_edition(lang)
}

/// Every server to try for `lang`'s family, in order: `preferred` first
/// (when it is one of them), then installed [`AUTOMATIC`] servers, then
/// the bundled `daedalus-ls`, then the rest (reached only if the bundled
/// one is missing). Empty when the edition does not include the language.
pub fn ordered(lang: Language, preferred: Option<&str>) -> Vec<ServerCandidate> {
    let family = lang.server_family();
    if !builtin_serves(family) {
        return Vec::new();
    }
    let all = crate::lsp::candidates(family);
    let mut out: Vec<ServerCandidate> = all
        .iter()
        .filter(|c| starts_automatically(c.exe))
        .copied()
        .collect();
    out.push(BUILTIN);
    out.extend(all.iter().filter(|c| !starts_automatically(c.exe)).copied());
    if let Some(p) = preferred
        && let Some(i) = out.iter().position(|c| c.exe == p)
    {
        let c = out.remove(i);
        out.insert(0, c);
    }
    out
}

/// One server option for a language, as Settings lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerOption {
    pub exe: &'static str,
    pub name: &'static str,
    pub homepage: &'static str,
    pub on_langserver_org: bool,
    /// Where it was found; `None` when it is not installed.
    pub installed: Option<PathBuf>,
    /// Used without being picked when installed ([`AUTOMATIC`]).
    pub automatic: bool,
}

/// The servers for one language family.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub language: Language,
    pub servers: Vec<ServerOption>,
}

/// Every language family of this edition with its servers and whether
/// each is installed. Probes the file system, so callers cache it.
pub fn rows() -> Vec<Row> {
    let mut families: Vec<Language> = Vec::new();
    for l in Language::offered() {
        let f = l.server_family();
        if builtin_serves(f) && !families.contains(&f) {
            families.push(f);
        }
    }
    families
        .into_iter()
        .map(|language| Row {
            language,
            servers: ordered(language, None)
                .into_iter()
                .map(|c| {
                    let info = entry(c.exe);
                    ServerOption {
                        exe: c.exe,
                        name: info.map_or(c.exe, |e| e.name),
                        homepage: info.map_or("", |e| e.homepage),
                        on_langserver_org: info.is_some_and(|e| e.on_langserver_org),
                        installed: crate::lsp::locate_candidate(&c),
                        automatic: starts_automatically(c.exe),
                    }
                })
                .collect(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_comes_first_unless_another_is_preferred() {
        // Shared code, exercised with every language.
        let _langs = crate::edition::all_languages();
        let order: Vec<_> = ordered(Language::Python, None)
            .iter()
            .map(|c| c.exe)
            .collect();
        // No Python server starts by itself: they run the project's Python.
        assert_eq!(order.first(), Some(&BUILTIN_EXE));
        assert_eq!(order[1], "basedpyright-langserver");
        // clangd only reads files: when installed it comes before the
        // bundled server; rust-analyzer builds the project: after it.
        let cpp: Vec<_> = ordered(Language::Cpp, None).iter().map(|c| c.exe).collect();
        assert_eq!(&cpp[..3], &["clangd", "ccls", BUILTIN_EXE]);
        let rust: Vec<_> = ordered(Language::Rust, None)
            .iter()
            .map(|c| c.exe)
            .collect();
        assert_eq!(rust, vec![BUILTIN_EXE, "rust-analyzer"]);
        let order: Vec<_> = ordered(Language::Python, Some("pylsp"))
            .iter()
            .map(|c| c.exe)
            .collect();
        assert_eq!(order[0], "pylsp");
        assert_eq!(order.iter().filter(|e| **e == "pylsp").count(), 1);
        // An unknown preference changes nothing.
        let same: Vec<_> = ordered(Language::Python, Some("nope"))
            .iter()
            .map(|c| c.exe)
            .collect();
        assert_eq!(same[0], BUILTIN_EXE);
    }

    #[test]
    fn plain_text_and_other_editions_get_no_server() {
        assert!(ordered(Language::PlainText, None).is_empty());
        crate::edition::as_edition("java", || {
            assert!(ordered(Language::Cpp, None).is_empty());
            assert!(ordered(Language::C, None).is_empty());
            assert!(!ordered(Language::Java, None).is_empty());
            assert!(rows().iter().all(|r| r.language != Language::Cpp));
        });
    }

    #[test]
    fn known_servers_have_links_and_unique_programs() {
        for (i, k) in KNOWN.iter().enumerate() {
            assert!(
                KNOWN[..i].iter().all(|o| o.exe != k.exe),
                "{} listed twice",
                k.exe
            );
            if k.exe != BUILTIN_EXE {
                assert!(k.homepage.starts_with("https://"), "{}", k.exe);
            }
        }
        assert_eq!(display_name("gopls"), "gopls");
        assert_eq!(display_name("something-else"), "something-else");
    }
}
