//! Tree-sitter parsing and highlighting.
//!
//! A [`Syntax`] owns the parse tree for one buffer. Edits recorded by the
//! buffer are applied incrementally, and highlighting queries only run over
//! the lines being drawn, so neither depends on file length.

use std::ops::Range;
use std::sync::OnceLock;

use ropey::Rope;
use tree_sitter::{
    InputEdit, Node, Parser, Point, Query, QueryCursor, StreamingIterator, TextProvider, Tree,
};

use crate::buffer::{ByteEdit, TextBuffer, TextPoint};
use crate::language::Language;

/// Highlight classes the theme assigns colours to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Highlight {
    #[default]
    Plain,
    Keyword,
    String,
    Comment,
    Function,
    Number,
    Type,
    Annotation,
    Constant,
}

impl Highlight {
    /// Map a tree-sitter capture name (`function.method`, `keyword`, …).
    pub fn from_capture(name: &str) -> Self {
        let head = name.split('.').next().unwrap_or(name);
        match (head, name) {
            (_, "constant.builtin" | "variable.builtin" | "boolean") => Self::Keyword,
            (
                "keyword" | "conditional" | "repeat" | "include" | "storageclass" | "exception",
                _,
            ) => Self::Keyword,
            ("string" | "character" | "escape", _) => Self::String,
            ("comment", _) => Self::Comment,
            ("function" | "method", _) => Self::Function,
            ("number" | "float", _) => Self::Number,
            ("type" | "constructor", _) => Self::Type,
            ("attribute" | "annotation" | "decorator" | "label" | "lifetime", _) => {
                Self::Annotation
            }
            ("constant", _) => Self::Constant,
            // HTML tags and CSS selectors; CSS at-rules.
            ("tag", _) => Self::Keyword,
            ("charset" | "import" | "keyframes" | "media" | "namespace" | "supports", _) => {
                Self::Keyword
            }
            // Markdown block structure.
            ("text", "text.title") => Self::Keyword,
            ("text", "text.literal") => Self::String,
            ("text", "text.uri" | "text.reference") => Self::Constant,
            ("punctuation", "punctuation.special") => Self::Annotation,
            _ => Self::Plain,
        }
    }
}

struct LangConfig {
    language: tree_sitter::Language,
    query: Query,
    /// Highlight for each capture index of `query`.
    kinds: Vec<Highlight>,
}

fn build(language: tree_sitter::Language, sources: &[&str]) -> LangConfig {
    let source = sources.join("\n");
    let query = Query::new(&language, &source).expect("bundled highlight query is valid");
    let kinds = query
        .capture_names()
        .iter()
        .map(|n| Highlight::from_capture(n))
        .collect();
    LangConfig {
        language,
        query,
        kinds,
    }
}

fn config(lang: Language) -> Option<&'static LangConfig> {
    // One lazily built config per language, indexed like `Language::ALL`;
    // PHP, the one server-only language with a grammar, has its own.
    static CONFIGS: [OnceLock<Option<LangConfig>>; Language::ALL.len()] =
        [const { OnceLock::new() }; Language::ALL.len()];
    static PHP: OnceLock<Option<LangConfig>> = OnceLock::new();
    // No grammar outside the edition, injections included (a ```cpp block
    // in a Java project's README stays plain).
    if !crate::edition::allows(lang) {
        return None;
    }
    if is_php(lang) {
        return PHP.get_or_init(|| make_config(lang)).as_ref();
    }
    let slot = Language::ALL.iter().position(|l| *l == lang)?;
    CONFIGS[slot].get_or_init(|| make_config(lang)).as_ref()
}

/// Whether `lang`'s grammar is compiled into this binary. Each edition
/// builds only its own (`grammar-*` features, see the core `Cargo.toml`).
pub fn has_grammar(lang: Language) -> bool {
    use Language::*;
    match lang {
        Rust => cfg!(feature = "grammar-rust"),
        Kotlin => cfg!(feature = "grammar-kotlin"),
        Java => cfg!(feature = "grammar-java"),
        Python => cfg!(feature = "grammar-python"),
        TypeScript => cfg!(feature = "grammar-typescript"),
        JavaScript => cfg!(feature = "grammar-javascript"),
        Go => cfg!(feature = "grammar-go"),
        C => cfg!(feature = "grammar-c"),
        Cpp => cfg!(feature = "grammar-cpp"),
        Shell => cfg!(feature = "grammar-bash"),
        Json => cfg!(feature = "grammar-json"),
        Toml => cfg!(feature = "grammar-toml"),
        Markdown => cfg!(feature = "grammar-md"),
        Html | Vue | Svelte => cfg!(feature = "grammar-html"),
        Css | Scss | Less => cfg!(feature = "grammar-css"),
        Extra(_) => is_php(lang) && cfg!(feature = "grammar-php"),
        PlainText => false,
    }
}

fn make_config(lang: Language) -> Option<LangConfig> {
    Some(match lang {
        #[cfg(feature = "grammar-rust")]
        Language::Rust => build(
            tree_sitter_rust::LANGUAGE.into(),
            &[
                include_str!("../queries/rust_extra.scm"),
                tree_sitter_rust::HIGHLIGHTS_QUERY,
            ],
        ),
        #[cfg(feature = "grammar-kotlin")]
        Language::Kotlin => build(
            tree_sitter_kotlin_ng::LANGUAGE.into(),
            &[include_str!("../queries/kotlin.scm")],
        ),
        #[cfg(feature = "grammar-java")]
        Language::Java => build(
            tree_sitter_java::LANGUAGE.into(),
            &[tree_sitter_java::HIGHLIGHTS_QUERY],
        ),
        #[cfg(feature = "grammar-python")]
        Language::Python => build(
            tree_sitter_python::LANGUAGE.into(),
            &[tree_sitter_python::HIGHLIGHTS_QUERY],
        ),
        #[cfg(feature = "grammar-typescript")]
        Language::TypeScript => build(
            tree_sitter_typescript::LANGUAGE_TSX.into(),
            &[
                tree_sitter_typescript::HIGHLIGHTS_QUERY,
                include_str!("../queries/javascript_base.scm"),
            ],
        ),
        #[cfg(feature = "grammar-javascript")]
        Language::JavaScript => build(
            tree_sitter_javascript::LANGUAGE.into(),
            &[
                tree_sitter_javascript::HIGHLIGHT_QUERY,
                tree_sitter_javascript::JSX_HIGHLIGHT_QUERY,
            ],
        ),
        #[cfg(feature = "grammar-go")]
        Language::Go => build(
            tree_sitter_go::LANGUAGE.into(),
            &[tree_sitter_go::HIGHLIGHTS_QUERY],
        ),
        #[cfg(feature = "grammar-c")]
        Language::C => build(
            tree_sitter_c::LANGUAGE.into(),
            &[tree_sitter_c::HIGHLIGHT_QUERY],
        ),
        // The C++ query only adds to the C one, as in the grammar repo.
        #[cfg(feature = "grammar-cpp")]
        Language::Cpp => build(
            tree_sitter_cpp::LANGUAGE.into(),
            &[
                tree_sitter_cpp::HIGHLIGHT_QUERY,
                tree_sitter_c::HIGHLIGHT_QUERY,
            ],
        ),
        #[cfg(feature = "grammar-bash")]
        Language::Shell => build(
            tree_sitter_bash::LANGUAGE.into(),
            &[tree_sitter_bash::HIGHLIGHT_QUERY],
        ),
        // Keys first, so they win over the plain `@string` of the same node.
        #[cfg(feature = "grammar-json")]
        Language::Json => build(
            tree_sitter_json::LANGUAGE.into(),
            &[
                "(pair key: (string) @constant)",
                tree_sitter_json::HIGHLIGHTS_QUERY,
            ],
        ),
        #[cfg(feature = "grammar-toml")]
        Language::Toml => build(
            tree_sitter_toml_ng::LANGUAGE.into(),
            &[
                "(bare_key) @constant\n(quoted_key) @constant",
                tree_sitter_toml_ng::HIGHLIGHTS_QUERY,
            ],
        ),
        #[cfg(feature = "grammar-md")]
        Language::Markdown => build(
            tree_sitter_md::LANGUAGE.into(),
            &[tree_sitter_md::HIGHLIGHT_QUERY_BLOCK],
        ),
        // Vue and Svelte components are HTML with <script>/<style> blocks.
        #[cfg(feature = "grammar-html")]
        Language::Html | Language::Vue | Language::Svelte => build(
            tree_sitter_html::LANGUAGE.into(),
            &[tree_sitter_html::HIGHLIGHTS_QUERY],
        ),
        // SCSS and Less extend CSS; the CSS grammar covers their common part.
        #[cfg(feature = "grammar-css")]
        Language::Css | Language::Scss | Language::Less => build(
            tree_sitter_css::LANGUAGE.into(),
            // Property names first, so they win over the grammar's own
            // `@property` (plain in other languages' fields).
            &[
                "(property_name) @constant",
                tree_sitter_css::HIGHLIGHTS_QUERY,
            ],
        ),
        // PHP with its HTML template text (`?>…<?php`), see `hosts_injections`.
        #[cfg(feature = "grammar-php")]
        Language::Extra(_) if is_php(lang) => build(
            tree_sitter_php::LANGUAGE_PHP.into(),
            &[tree_sitter_php::HIGHLIGHTS_QUERY],
        ),
        // A grammar not compiled into this edition is plain text.
        #[allow(unreachable_patterns)]
        _ => return None,
    })
}

/// Whether `lang` is PHP (a server-only language with a bundled grammar).
pub fn is_php(lang: Language) -> bool {
    lang.extra().is_some_and(|e| e.id == "php")
}

/// Whether `lang` embeds other languages: HTML-like files their scripts and
/// styles, PHP its HTML template text.
fn hosts_injections(lang: Language) -> bool {
    matches!(lang, Language::Html | Language::Vue | Language::Svelte) || is_php(lang)
}

/// Language of a `<script>` / `<style>` block, from its `lang` / `type`
/// attribute (`<script lang="ts">`, `<style lang="scss">`); `None` for
/// blocks that are not code (`<script type="text/template">`).
fn block_language(
    element: &str,
    lang_attr: Option<&str>,
    type_attr: Option<&str>,
) -> Option<Language> {
    let lang = lang_attr.map(str::to_ascii_lowercase);
    let ty = type_attr.map(str::to_ascii_lowercase);
    if element == "style_element" {
        return Some(match lang.as_deref() {
            Some("scss" | "sass") => Language::Scss,
            Some("less") => Language::Less,
            _ => Language::Css,
        });
    }
    match (lang.as_deref(), ty.as_deref()) {
        (Some("ts" | "tsx" | "typescript"), _) => Some(Language::TypeScript),
        (_, Some(t)) if t.contains("typescript") => Some(Language::TypeScript),
        (_, Some(t)) if t.contains("json") => Some(Language::Json),
        (
            _,
            None | Some("module" | "text/javascript" | "application/javascript" | "text/babel"),
        ) => Some(Language::JavaScript),
        _ => None,
    }
}

/// An embedded language parsed over the byte ranges of its blocks.
struct Injection {
    language: Language,
    tree: Tree,
}

/// Feeds query predicates (`#eq?`, `#match?`) text straight from the rope.
struct RopeText<'a>(&'a Rope);

impl<'a> TextProvider<&'a [u8]> for RopeText<'a> {
    type I = std::iter::Map<ropey::iter::Chunks<'a>, fn(&'a str) -> &'a [u8]>;

    fn text(&mut self, node: Node) -> Self::I {
        let r = node.byte_range();
        let end = r.end.min(self.0.len_bytes());
        let start = r.start.min(end);
        self.0.byte_slice(start..end).chunks().map(str::as_bytes)
    }
}

pub struct Syntax {
    language: Language,
    parser: Parser,
    tree: Option<Tree>,
    /// `<script>` / `<style>` contents of HTML, Vue and Svelte files.
    injections: Vec<Injection>,
}

impl std::fmt::Debug for Syntax {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Syntax")
            .field("language", &self.language)
            .field("parsed", &self.tree.is_some())
            .field("injections", &self.injections.len())
            .finish()
    }
}

fn point(p: TextPoint) -> Point {
    Point::new(p.row, p.column)
}

impl Syntax {
    /// `None` for languages without a grammar.
    pub fn new(language: Language, buffer: &mut TextBuffer) -> Option<Self> {
        let cfg = config(language)?;
        let mut parser = Parser::new();
        parser.set_language(&cfg.language).ok()?;
        let mut s = Self {
            language,
            parser,
            tree: None,
            injections: Vec::new(),
        };
        buffer.take_edits();
        s.reparse(buffer.rope());
        Some(s)
    }

    pub fn language(&self) -> Language {
        self.language
    }

    pub fn tree(&self) -> Option<&Tree> {
        self.tree.as_ref()
    }

    /// Apply the buffer's pending edits and re-parse incrementally.
    pub fn update(&mut self, buffer: &mut TextBuffer) {
        let edits = buffer.take_edits();
        if edits.is_empty() {
            return;
        }
        if let Some(tree) = &mut self.tree {
            for e in &edits {
                tree.edit(&input_edit(e));
            }
        }
        self.reparse(buffer.rope());
    }

    fn reparse(&mut self, rope: &Rope) {
        let len = rope.len_bytes();
        let mut read = |byte: usize, _: Point| -> &[u8] {
            if byte >= len {
                return &[];
            }
            let (chunk, chunk_start, _, _) = rope.chunk_at_byte(byte);
            &chunk.as_bytes()[byte - chunk_start..]
        };
        self.tree = self
            .parser
            .parse_with_options(&mut read, self.tree.as_ref(), None);
        if hosts_injections(self.language) {
            self.injections = self.parse_injections(rope);
        }
    }

    /// Languages embedded in the host tree, as (language, byte ranges).
    pub fn embedded_blocks(&self, rope: &Rope) -> Vec<(Language, Vec<tree_sitter::Range>)> {
        let Some(tree) = &self.tree else {
            return Vec::new();
        };
        let text = |n: Node| {
            let r = n.byte_range();
            rope.byte_slice(r.start.min(rope.len_bytes())..r.end.min(rope.len_bytes()))
                .to_string()
        };
        let mut groups: Vec<(Language, Vec<tree_sitter::Range>)> = Vec::new();
        if is_php(self.language) {
            let mut html = Vec::new();
            let mut stack = vec![tree.root_node()];
            while let Some(node) = stack.pop() {
                if node.kind() == "text" {
                    html.push(node.range());
                    continue;
                }
                for i in (0..node.child_count()).rev() {
                    if let Some(c) = node.child(i) {
                        stack.push(c);
                    }
                }
            }
            if !html.is_empty() {
                html.sort_by_key(|r| r.start_byte);
                groups.push((Language::Html, html));
            }
            return groups;
        }
        let mut cursor = tree.walk();
        let mut stack = vec![tree.root_node()];
        while let Some(node) = stack.pop() {
            let kind = node.kind();
            if kind == "script_element" || kind == "style_element" {
                let mut lang_attr = None;
                let mut type_attr = None;
                let mut content = None;
                for child in node.children(&mut cursor) {
                    match child.kind() {
                        "start_tag" => {
                            let mut c2 = child.walk();
                            for attr in child.children(&mut c2).filter(|a| a.kind() == "attribute")
                            {
                                let mut c3 = attr.walk();
                                let parts: Vec<Node> = attr.children(&mut c3).collect();
                                let name = parts
                                    .iter()
                                    .find(|p| p.kind() == "attribute_name")
                                    .map(|p| text(*p).to_ascii_lowercase());
                                let value = parts.iter().find_map(|p| match p.kind() {
                                    "attribute_value" => Some(text(*p)),
                                    "quoted_attribute_value" => {
                                        Some(text(*p).trim_matches(['"', '\'']).to_owned())
                                    }
                                    _ => None,
                                });
                                match name.as_deref() {
                                    Some("lang") => lang_attr = value,
                                    Some("type") => type_attr = value,
                                    _ => {}
                                }
                            }
                        }
                        "raw_text" => content = Some(child.range()),
                        _ => {}
                    }
                }
                if let (Some(range), Some(lang)) = (
                    content,
                    block_language(kind, lang_attr.as_deref(), type_attr.as_deref()),
                ) {
                    match groups.iter_mut().find(|(l, _)| *l == lang) {
                        Some((_, ranges)) => ranges.push(range),
                        None => groups.push((lang, vec![range])),
                    }
                }
                continue;
            }
            for i in (0..node.child_count()).rev() {
                if let Some(c) = node.child(i) {
                    stack.push(c);
                }
            }
        }
        for (_, ranges) in &mut groups {
            ranges.sort_by_key(|r| r.start_byte);
        }
        groups
    }

    fn parse_injections(&self, rope: &Rope) -> Vec<Injection> {
        let len = rope.len_bytes();
        let mut out = Vec::new();
        for (language, ranges) in self.embedded_blocks(rope) {
            let Some(cfg) = config(language) else {
                continue;
            };
            let mut parser = Parser::new();
            if parser.set_language(&cfg.language).is_err()
                || parser.set_included_ranges(&ranges).is_err()
            {
                continue;
            }
            let mut read = |byte: usize, _: Point| -> &[u8] {
                if byte >= len {
                    return &[];
                }
                let (chunk, chunk_start, _, _) = rope.chunk_at_byte(byte);
                &chunk.as_bytes()[byte - chunk_start..]
            };
            if let Some(tree) = parser.parse_with_options(&mut read, None, None) {
                out.push(Injection { language, tree });
            }
        }
        out
    }

    /// Highlight classes for `lines` of `buffer`: one entry per line, holding
    /// one class per *byte* of that line (line break included).
    pub fn highlight_lines(&self, buffer: &TextBuffer, lines: Range<usize>) -> Vec<Vec<Highlight>> {
        let rope = buffer.rope();
        let lines = lines.start.min(rope.len_lines())..lines.end.min(rope.len_lines());
        let line_start: Vec<usize> = lines.clone().map(|l| rope.line_to_byte(l)).collect();
        let mut out: Vec<Vec<Highlight>> = lines
            .clone()
            .map(|l| vec![Highlight::Plain; rope.line(l).len_bytes()])
            .collect();
        let (Some(tree), Some(cfg)) = (&self.tree, config(self.language)) else {
            return out;
        };
        if out.is_empty() {
            return out;
        }
        // Winning capture per byte: (node length, pattern index); smaller wins.
        let mut rank: Vec<Vec<(usize, usize)>> = out
            .iter()
            .map(|l| vec![(usize::MAX, usize::MAX); l.len()])
            .collect();
        let range_start = line_start[0];
        let range_end = if lines.end < rope.len_lines() {
            rope.line_to_byte(lines.end)
        } else {
            rope.len_bytes()
        };

        let mut paint = |cfg: &LangConfig, tree: &Tree| {
            paint_captures(
                cfg,
                tree,
                rope,
                range_start..range_end,
                &line_start,
                &mut out,
                &mut rank,
            )
        };
        paint(cfg, tree);
        for inj in &self.injections {
            if let Some(icfg) = config(inj.language) {
                paint(icfg, &inj.tree);
            }
        }
        out
    }
}

/// Write the winning highlight of `cfg`'s captures over `range` into `out`
/// (one class per byte of each line), smallest node first.
fn paint_captures(
    cfg: &LangConfig,
    tree: &Tree,
    rope: &Rope,
    range: Range<usize>,
    line_start: &[usize],
    out: &mut [Vec<Highlight>],
    rank: &mut [Vec<(usize, usize)>],
) {
    let (range_start, range_end) = (range.start, range.end);
    let mut cursor = QueryCursor::new();
    cursor.set_byte_range(range_start..range_end);
    let mut captures = cursor.captures(&cfg.query, tree.root_node(), RopeText(rope));
    while let Some((m, idx)) = captures.next() {
        let cap = m.captures()[*idx];
        let kind = cfg.kinds[cap.index as usize];
        if kind == Highlight::Plain {
            continue;
        }
        let r = cap.node.byte_range();
        let key = (r.len(), m.pattern_index);
        let (s, e) = (r.start.max(range_start), r.end.min(range_end));
        if s >= e {
            continue;
        }
        // Walk the lines this capture covers.
        let first = line_start.partition_point(|&b| b <= s).saturating_sub(1);
        for li in first..out.len() {
            let ls = line_start[li];
            if ls >= e {
                break;
            }
            let le = ls + out[li].len();
            let a = s.max(ls) - ls;
            let b = e.min(le) - ls;
            for byte in a..b {
                if key < rank[li][byte] {
                    rank[li][byte] = key;
                    out[li][byte] = kind;
                }
            }
        }
    }
}

fn input_edit(e: &ByteEdit) -> InputEdit {
    InputEdit {
        start_byte: e.start_byte,
        old_end_byte: e.old_end_byte,
        new_end_byte: e.new_end_byte,
        start_position: point(e.start),
        old_end_position: point(e.old_end),
        new_end_position: point(e.new_end),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds_of(lang: Language, src: &str, line: usize) -> Vec<(String, Highlight)> {
        let mut buf = TextBuffer::from_text(src);
        let syn = Syntax::new(lang, &mut buf).expect("grammar");
        let hl = &syn.highlight_lines(&buf, line..line + 1)[0];
        let text = buf.line(line).to_string();
        // Collapse into runs of (text, kind).
        let mut runs: Vec<(String, Highlight)> = Vec::new();
        for (i, c) in text.char_indices() {
            let k = hl[i];
            match runs.last_mut() {
                Some((s, lk)) if *lk == k => s.push(c),
                _ => runs.push((c.to_string(), k)),
            }
        }
        runs
    }

    fn kind_of(runs: &[(String, Highlight)], needle: &str) -> Highlight {
        runs.iter()
            .find(|(s, _)| s.trim() == needle)
            .map(|(_, k)| *k)
            .unwrap_or_else(|| panic!("{needle:?} not a run in {runs:?}"))
    }

    #[test]
    fn every_bundled_query_compiles() {
        // Exactly the compiled-in grammars load; the rest are not in the binary.
        for lang in Language::ALL {
            assert_eq!(config(lang).is_some(), has_grammar(lang), "{lang:?}");
        }
        assert!(config(Language::PlainText).is_none());
    }

    #[test]
    #[cfg_attr(
        not(feature = "grammar-php"),
        ignore = "needs grammars not in this edition: php"
    )]
    fn php_highlights_code_and_its_html() {
        let php = Language::named("PHP").unwrap();
        let src =
            "<p class=\"x\"><?php echo $name; ?></p>\n<?php\nfunction f(): int { return 42; }\n";
        let runs = kinds_of(php, src, 2);
        assert_eq!(kind_of(&runs, "function"), Highlight::Keyword);
        assert_eq!(kind_of(&runs, "42"), Highlight::Number);
        let runs = kinds_of(php, src, 0);
        assert_eq!(kind_of(&runs, "echo"), Highlight::Keyword);
        assert_ne!(
            kind_of(&runs, "class"),
            Highlight::Plain,
            "HTML from the injection"
        );
    }

    #[test]
    #[cfg_attr(
        not(all(
            feature = "grammar-bash",
            feature = "grammar-cpp",
            feature = "grammar-go",
            feature = "grammar-java",
            feature = "grammar-javascript",
            feature = "grammar-json",
            feature = "grammar-md",
            feature = "grammar-toml"
        )),
        ignore = "needs grammars not in this edition: bash, cpp, go, java, javascript, json, md, toml"
    )]
    fn new_languages_highlight() {
        let runs = kinds_of(Language::Java, "class A { int f() { return 1; } }\n", 0);
        assert_eq!(kind_of(&runs, "class"), Highlight::Keyword);
        assert_eq!(kind_of(&runs, "1"), Highlight::Number);
        let runs = kinds_of(Language::Go, "func main() { s := \"x\" }\n", 0);
        assert_eq!(kind_of(&runs, "func"), Highlight::Keyword);
        assert_eq!(kind_of(&runs, "\"x\""), Highlight::String);
        let runs = kinds_of(Language::Cpp, "#include <x>\nclass M { int n = 3; };\n", 1);
        assert_eq!(kind_of(&runs, "class"), Highlight::Keyword);
        let runs = kinds_of(Language::C, "int main(void) { return 0; }\n", 0);
        assert_eq!(kind_of(&runs, "main"), Highlight::Function);
        let runs = kinds_of(Language::JavaScript, "const x = () => 'a';\n", 0);
        assert_eq!(kind_of(&runs, "const"), Highlight::Keyword);
        let runs = kinds_of(Language::Json, "{\"name\": \"v\", \"n\": 2}\n", 0);
        assert_eq!(kind_of(&runs, "\"name\""), Highlight::Constant);
        assert_eq!(kind_of(&runs, "\"v\""), Highlight::String);
        let runs = kinds_of(Language::Toml, "edition = \"2021\" # c\n", 0);
        assert_eq!(kind_of(&runs, "edition"), Highlight::Constant);
        assert_eq!(kind_of(&runs, "# c"), Highlight::Comment);
        let runs = kinds_of(Language::Shell, "if [ -f x ]; then echo hi; fi\n", 0);
        assert_eq!(kind_of(&runs, "if"), Highlight::Keyword);
        let runs = kinds_of(Language::Markdown, "# Title\n", 0);
        assert_ne!(kind_of(&runs, "Title"), Highlight::Plain);
    }

    #[test]
    #[cfg_attr(
        not(all(feature = "grammar-css", feature = "grammar-html")),
        ignore = "needs grammars not in this edition: css, html"
    )]
    fn web_languages_highlight() {
        let runs = kinds_of(Language::Html, "<div class=\"maze\"><!-- c --></div>\n", 0);
        assert_eq!(kind_of(&runs, "div"), Highlight::Keyword);
        assert_eq!(kind_of(&runs, "class"), Highlight::Annotation);
        assert_eq!(kind_of(&runs, "maze"), Highlight::String);
        assert_eq!(kind_of(&runs, "<!-- c -->"), Highlight::Comment);
        let runs = kinds_of(Language::Css, ".wall { color: #fff; width: 10px; }\n", 0);
        assert_eq!(kind_of(&runs, "color"), Highlight::Constant);
        assert_eq!(kind_of(&runs, "10"), Highlight::Number);
        let runs = kinds_of(Language::Scss, "@media screen { a { margin: 0; } }\n", 0);
        assert_eq!(kind_of(&runs, "@media"), Highlight::Keyword);
    }

    #[test]
    #[cfg_attr(
        not(all(
            feature = "grammar-css",
            feature = "grammar-html",
            feature = "grammar-javascript"
        )),
        ignore = "needs grammars not in this edition: css, html, javascript"
    )]
    fn script_and_style_blocks_use_their_own_grammar() {
        let src = "<template><p>hi</p></template>\n\
                   <script setup lang=\"ts\">\n\
                   const n: number = carve(1);\n\
                   </script>\n\
                   <style lang=\"scss\">\n\
                   .wall { color: red; }\n\
                   </style>\n";
        let runs = kinds_of(Language::Vue, src, 2);
        assert_eq!(kind_of(&runs, "const"), Highlight::Keyword);
        assert_eq!(kind_of(&runs, "carve"), Highlight::Function);
        assert_eq!(kind_of(&runs, "1"), Highlight::Number);
        let runs = kinds_of(Language::Vue, src, 5);
        assert_eq!(kind_of(&runs, "color"), Highlight::Constant);
        // The host still highlights its own tags.
        let runs = kinds_of(Language::Vue, src, 1);
        assert_eq!(kind_of(&runs, "script"), Highlight::Keyword);
        // A template script is not code.
        let mut buf = TextBuffer::from_text(
            "<script type=\"text/template\"><b></b></script><script>let a</script>",
        );
        let syn = Syntax::new(Language::Html, &mut buf).unwrap();
        let blocks = syn.embedded_blocks(buf.rope());
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].0, Language::JavaScript);
        assert_eq!(
            block_language("style_element", Some("less"), None),
            Some(Language::Less)
        );
    }

    #[test]
    #[cfg_attr(
        not(feature = "grammar-rust"),
        ignore = "needs grammars not in this edition: rust"
    )]
    fn rust_highlights() {
        let runs = kinds_of(
            Language::Rust,
            "// hi\nfn main() { let n = 42; println!(\"x\"); }\n",
            1,
        );
        assert_eq!(kind_of(&runs, "fn"), Highlight::Keyword);
        assert_eq!(kind_of(&runs, "main"), Highlight::Function);
        assert_eq!(kind_of(&runs, "42"), Highlight::Number);
        assert_eq!(kind_of(&runs, "\"x\""), Highlight::String);
        let c = kinds_of(Language::Rust, "// hi\n", 0);
        assert_eq!(kind_of(&c, "// hi"), Highlight::Comment);
    }

    #[test]
    #[cfg_attr(
        not(feature = "grammar-kotlin"),
        ignore = "needs grammars not in this edition: kotlin"
    )]
    fn kotlin_highlights() {
        let src = crate::test_samples::KOTLIN_SAMPLE;
        let runs = kinds_of(Language::Kotlin, src, 10);
        assert_eq!(kind_of(&runs, "fun"), Highlight::Keyword);
        assert_eq!(kind_of(&runs, "carve"), Highlight::Function);
        assert_eq!(kind_of(&runs, "42L"), Highlight::Number);
        let runs = kinds_of(Language::Kotlin, src, 5);
        assert_eq!(kind_of(&runs, "@JvmInline"), Highlight::Annotation);
    }

    #[test]
    #[cfg_attr(
        not(all(feature = "grammar-python", feature = "grammar-typescript")),
        ignore = "needs grammars not in this edition: python, typescript"
    )]
    fn python_and_typescript_highlights() {
        let runs = kinds_of(Language::Python, "def f(x):\n    return 'a'\n", 1);
        assert_eq!(kind_of(&runs, "return"), Highlight::Keyword);
        assert_eq!(kind_of(&runs, "'a'"), Highlight::String);
        let runs = kinds_of(Language::TypeScript, "const n: number = foo(1);\n", 0);
        assert_eq!(kind_of(&runs, "const"), Highlight::Keyword);
        assert_eq!(kind_of(&runs, "foo"), Highlight::Function);
        assert_eq!(kind_of(&runs, "1"), Highlight::Number);
    }

    #[test]
    #[cfg_attr(
        not(feature = "grammar-rust"),
        ignore = "needs grammars not in this edition: rust"
    )]
    fn multiline_comment_spans_lines() {
        let src = "/* a\n b */ fn x() {}\n";
        let runs = kinds_of(Language::Rust, src, 1);
        assert_eq!(kind_of(&runs, "b */"), Highlight::Comment);
        assert_eq!(kind_of(&runs, "fn"), Highlight::Keyword);
    }

    #[test]
    #[cfg_attr(
        not(feature = "grammar-rust"),
        ignore = "needs grammars not in this edition: rust"
    )]
    fn incremental_edits_keep_tree_in_sync() {
        let mut buf = TextBuffer::from_text("fn a() {}\n");
        let mut syn = Syntax::new(Language::Rust, &mut buf).unwrap();
        buf.set_cursor(buf.len_chars(), false);
        for c in "fn b() { let x = 1; }\n".chars() {
            buf.insert_at_cursor(&c.to_string());
            syn.update(&mut buf);
        }
        let incremental = syn.tree().unwrap().root_node().to_sexp();
        let mut fresh_buf = TextBuffer::from_text(&buf.rope().to_string());
        let fresh = Syntax::new(Language::Rust, &mut fresh_buf).unwrap();
        assert_eq!(incremental, fresh.tree().unwrap().root_node().to_sexp());
        buf.undo();
        syn.update(&mut buf);
        assert!(!syn.tree().unwrap().root_node().has_error());
    }
}
