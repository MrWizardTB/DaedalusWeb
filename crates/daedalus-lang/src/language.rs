//! Languages the IDE knows about, keyed off file names and extensions.

use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Language {
    Rust,
    Kotlin,
    Java,
    Python,
    TypeScript,
    JavaScript,
    Go,
    C,
    Cpp,
    Shell,
    Json,
    Toml,
    Markdown,
    Html,
    Css,
    Scss,
    Less,
    Vue,
    Svelte,
    /// A language known only through its server: an index into
    /// [`crate::more_languages::EXTRA`].
    Extra(u8),
    #[default]
    PlainText,
}

impl Language {
    pub const ALL: [Language; 20] = [
        Self::Rust,
        Self::Kotlin,
        Self::Java,
        Self::Python,
        Self::TypeScript,
        Self::JavaScript,
        Self::Go,
        Self::C,
        Self::Cpp,
        Self::Shell,
        Self::Json,
        Self::Toml,
        Self::Markdown,
        Self::Html,
        Self::Css,
        Self::Scss,
        Self::Less,
        Self::Vue,
        Self::Svelte,
        Self::PlainText,
    ];

    /// The built-in languages and then every server-only one.
    pub fn every() -> impl Iterator<Item = Language> {
        Self::ALL
            .into_iter()
            .chain((0..crate::more_languages::EXTRA.len()).map(|i| Self::Extra(i as u8)))
    }

    /// The server-only language's entry.
    pub fn extra(self) -> Option<&'static crate::more_languages::ExtraLanguage> {
        match self {
            Self::Extra(i) => crate::more_languages::EXTRA.get(i as usize),
            _ => None,
        }
    }

    /// The language of `path` as this edition sees it: a language outside
    /// the edition is plain text, so it gets no grammar, server, runner or
    /// debugger (see [`crate::edition::allows`]).
    pub fn from_path(path: &Path) -> Self {
        Self::detect(path).in_edition()
    }

    /// `self`, or plain text when this edition does not include it.
    pub fn in_edition(self) -> Self {
        if crate::edition::allows(self) {
            self
        } else {
            Self::PlainText
        }
    }

    /// The languages this edition includes, plain text last.
    pub fn offered() -> impl Iterator<Item = Language> {
        Self::every().filter(|&l| crate::edition::allows(l))
    }

    /// The language `path` is written in, whatever the edition.
    pub fn detect(path: &Path) -> Self {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        match name {
            "Cargo.lock" | "uv.lock" | "poetry.lock" | "Pipfile" => return Self::Toml,
            ".bashrc" | ".bash_profile" | ".profile" | ".zshrc" | "PKGBUILD" | "gradlew" => {
                return Self::Shell;
            }
            ".eslintrc" | ".prettierrc" | ".babelrc" | "tsconfig.json" => return Self::Json,
            _ => {}
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        match ext.as_str() {
            "rs" => Self::Rust,
            "kt" | "kts" => Self::Kotlin,
            "java" => Self::Java,
            "py" | "pyi" | "pyw" => Self::Python,
            "ts" | "tsx" | "mts" | "cts" => Self::TypeScript,
            "js" | "jsx" | "mjs" | "cjs" => Self::JavaScript,
            "go" => Self::Go,
            "c" | "h" => Self::C,
            "cc" | "cpp" | "cxx" | "c++" | "hh" | "hpp" | "hxx" | "ipp" | "inl" => Self::Cpp,
            "sh" | "bash" | "zsh" | "ksh" => Self::Shell,
            "json" | "jsonc" | "json5" | "geojson" => Self::Json,
            "toml" => Self::Toml,
            "md" | "markdown" | "mdx" => Self::Markdown,
            "html" | "htm" | "xhtml" | "shtml" => Self::Html,
            "css" | "pcss" | "postcss" => Self::Css,
            "scss" => Self::Scss,
            "less" => Self::Less,
            "vue" => Self::Vue,
            "svelte" => Self::Svelte,
            _ => crate::more_languages::by_file(name, &ext)
                .map(|i| Self::Extra(i as u8))
                .or_else(|| crate::shared_plugins::language_for(name))
                .unwrap_or(Self::PlainText),
        }
    }

    /// Language for a file whose extension says nothing, from a `#!` line.
    pub fn from_shebang(first_line: &str) -> Option<Self> {
        Self::detect_shebang(first_line).filter(|&l| crate::edition::allows(l))
    }

    pub fn detect_shebang(first_line: &str) -> Option<Self> {
        let line = first_line.strip_prefix("#!")?;
        let mut words = line.split_whitespace();
        let mut prog = words.next()?.rsplit('/').next()?;
        if prog == "env" {
            prog = words.find(|w| !w.starts_with('-'))?;
        }
        Some(
            match prog.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.') {
                "sh" | "bash" | "zsh" | "dash" | "ksh" => Self::Shell,
                "python" => Self::Python,
                "node" | "deno" | "bun" => Self::JavaScript,
                "ruby" => return Self::named("Ruby"),
                "perl" => return Self::named("Perl"),
                "php" => return Self::named("PHP"),
                "lua" => return Self::named("Lua"),
                "Rscript" => return Self::named("R"),
                "julia" => return Self::named("Julia"),
                "racket" => return Self::named("Racket"),
                "elixir" => return Self::named("Elixir"),
                _ => return None,
            },
        )
    }

    /// The usual extension of a new file in this language.
    pub fn primary_extension(self) -> &'static str {
        match self {
            Self::Rust => "rs",
            Self::Kotlin => "kt",
            Self::Java => "java",
            Self::Python => "py",
            Self::TypeScript => "ts",
            Self::JavaScript => "js",
            Self::Go => "go",
            Self::C => "c",
            Self::Cpp => "cpp",
            Self::Shell => "sh",
            Self::Json => "json",
            Self::Toml => "toml",
            Self::Markdown => "md",
            Self::Html => "html",
            Self::Css => "css",
            Self::Scss => "scss",
            Self::Less => "less",
            Self::Vue => "vue",
            Self::Svelte => "svelte",
            Self::Extra(_) => self
                .extra()
                .and_then(|l| l.exts.first().copied())
                .unwrap_or("txt"),
            Self::PlainText => "txt",
        }
    }

    /// A server-only language by its display name.
    pub fn named(name: &str) -> Option<Self> {
        crate::more_languages::EXTRA
            .iter()
            .position(|l| l.name == name)
            .map(|i| Self::Extra(i as u8))
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Extra(_) => self.extra().map_or("Plain text", |l| l.name),
            Self::Rust => "Rust",
            Self::Kotlin => "Kotlin",
            Self::Java => "Java",
            Self::Python => "Python",
            Self::TypeScript => "TypeScript",
            Self::JavaScript => "JavaScript",
            Self::Go => "Go",
            Self::C => "C",
            Self::Cpp => "C++",
            Self::Shell => "Shell Script",
            Self::Json => "JSON",
            Self::Toml => "TOML",
            Self::Markdown => "Markdown",
            Self::Html => "HTML",
            Self::Css => "CSS",
            Self::Scss => "SCSS",
            Self::Less => "Less",
            Self::Vue => "Vue",
            Self::Svelte => "Svelte",
            Self::PlainText => "Plain text",
        }
    }

    /// LSP `languageId` for a document of this language at `path`.
    pub fn lsp_id(self, path: &Path) -> &'static str {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        match self {
            Self::Rust => "rust",
            Self::Kotlin => "kotlin",
            Self::Java => "java",
            Self::Python => "python",
            Self::TypeScript if ext == "tsx" => "typescriptreact",
            Self::TypeScript => "typescript",
            Self::JavaScript if ext == "jsx" => "javascriptreact",
            Self::JavaScript => "javascript",
            Self::Go => "go",
            Self::C => "c",
            Self::Cpp => "cpp",
            Self::Shell => "shellscript",
            Self::Json => "json",
            Self::Toml => "toml",
            Self::Markdown => "markdown",
            Self::Html => "html",
            Self::Css => "css",
            Self::Scss => "scss",
            Self::Less => "less",
            Self::Vue => "vue",
            Self::Svelte => "svelte",
            Self::Extra(_) => self.extra().map_or("plaintext", |l| l.id),
            Self::PlainText => "plaintext",
        }
    }

    /// Line-comment prefix, for Comment with Line Comment (Ctrl+/).
    pub fn line_comment(self) -> Option<&'static str> {
        match self {
            Self::Extra(_) => self.extra().and_then(|l| l.line_comment),
            Self::Rust
            | Self::Kotlin
            | Self::Java
            | Self::TypeScript
            | Self::JavaScript
            | Self::Go
            | Self::C
            | Self::Cpp
            | Self::Scss
            | Self::Less => Some("//"),
            Self::Python | Self::Shell | Self::Toml => Some("#"),
            Self::Json
            | Self::Markdown
            | Self::Html
            | Self::Css
            | Self::Vue
            | Self::Svelte
            | Self::PlainText => None,
        }
    }

    /// Block-comment delimiters, for Comment with Block Comment
    /// (Ctrl+Shift+/), and for line comments where there is no line form.
    pub fn block_comment(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Extra(_) => self.extra().and_then(|l| l.block_comment),
            Self::Rust
            | Self::Kotlin
            | Self::Java
            | Self::TypeScript
            | Self::JavaScript
            | Self::Go
            | Self::C
            | Self::Cpp
            | Self::Css
            | Self::Scss
            | Self::Less => Some(("/*", "*/")),
            Self::Html | Self::Markdown | Self::Vue | Self::Svelte => Some(("<!--", "-->")),
            Self::Python => Some(("\"\"\"", "\"\"\"")),
            Self::Shell | Self::Toml | Self::Json | Self::PlainText => None,
        }
    }

    /// Characters that belong to a word here, beyond letters, digits and
    /// `_`: CSS properties and HTML tags/attributes contain `-`.
    pub fn word_char(self, c: char) -> bool {
        c.is_alphanumeric()
            || c == '_'
            || match self {
                Self::Html | Self::Css | Self::Scss | Self::Less | Self::Vue | Self::Svelte => {
                    c == '-'
                }
                Self::Shell => c == '-',
                Self::JavaScript | Self::TypeScript => c == '$',
                Self::Extra(_) => c == '-' && self.extra().is_some_and(|l| l.dash),
                _ => false,
            }
    }

    /// Languages that share one language server (one process serves both).
    pub fn server_family(self) -> Self {
        match self {
            Self::JavaScript => Self::TypeScript,
            Self::C => Self::Cpp,
            // vscode-css-language-server serves all three.
            Self::Scss | Self::Less => Self::Css,
            other => other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_mapping() {
        let l = |p: &str| Language::detect(Path::new(p));
        assert_eq!(l("a/b.rs"), Language::Rust);
        assert_eq!(l("build.gradle.kts"), Language::Kotlin);
        assert_eq!(l("x.TSX"), Language::TypeScript);
        assert_eq!(l("README"), Language::PlainText);
        assert_eq!(l("Main.java"), Language::Java);
        assert_eq!(l("main.go"), Language::Go);
        assert_eq!(l("lib.h"), Language::C);
        assert_eq!(l("maze.hpp"), Language::Cpp);
        assert_eq!(l("index.mjs"), Language::JavaScript);
        assert_eq!(l("package.json"), Language::Json);
        assert_eq!(l("Cargo.lock"), Language::Toml);
        assert_eq!(l("gradlew"), Language::Shell);
        assert_eq!(l("run.sh"), Language::Shell);
        assert_eq!(l("index.html"), Language::Html);
        assert_eq!(l("site.css"), Language::Css);
        assert_eq!(l("theme.scss"), Language::Scss);
        assert_eq!(l("vars.less"), Language::Less);
        assert_eq!(l("App.vue"), Language::Vue);
        assert_eq!(l("Page.svelte"), Language::Svelte);
        assert_eq!(Language::Scss.server_family(), Language::Css);
        assert!(Language::Css.word_char('-') && !Language::Rust.word_char('-'));
        let zig = l("build.zig");
        assert_eq!(zig.display_name(), "Zig");
        assert_eq!(zig.lsp_id(Path::new("build.zig")), "zig");
        assert_eq!(zig.line_comment(), Some("//"));
        assert_eq!(l("Dockerfile").display_name(), "Dockerfile");
        assert_eq!(l("app.rb"), Language::named("Ruby").unwrap());
        assert!(Language::every().count() > Language::ALL.len() + 50);
    }

    #[test]
    fn shebangs_and_ids() {
        assert_eq!(
            Language::detect_shebang("#!/usr/bin/env -S python3 -u"),
            Some(Language::Python)
        );
        assert_eq!(
            Language::detect_shebang("#!/bin/bash"),
            Some(Language::Shell)
        );
        assert_eq!(Language::detect_shebang("fn main"), None);
        assert_eq!(
            Language::detect_shebang("#!/usr/bin/env ruby"),
            Language::named("Ruby")
        );
        assert_eq!(
            Language::TypeScript.lsp_id(Path::new("a.tsx")),
            "typescriptreact"
        );
        assert_eq!(Language::C.server_family(), Language::Cpp);
    }
}
