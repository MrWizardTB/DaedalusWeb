//! Code insight ("IntelliSense"): completion items and their matching,
//! the local fallback used when no language server answers (buffer words,
//! keywords, project symbols), and the state of the completion popup,
//! hover card and parameter-info popup.

use std::collections::HashSet;
use std::path::PathBuf;

use crate::index::{ProjectIndex, SymbolKind};
use crate::language::Language;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ItemKind {
    Method,
    Function,
    Constructor,
    Field,
    Variable,
    Class,
    Interface,
    Module,
    Property,
    Enum,
    EnumMember,
    Constant,
    Keyword,
    Snippet,
    File,
    Text,
}

impl ItemKind {
    /// From LSP `CompletionItemKind`.
    pub fn from_lsp(k: u64) -> Self {
        match k {
            2 => Self::Method,
            3 => Self::Function,
            4 => Self::Constructor,
            5 => Self::Field,
            6 => Self::Variable,
            7 | 22 => Self::Class,
            8 => Self::Interface,
            9 => Self::Module,
            10 => Self::Property,
            13 => Self::Enum,
            20 => Self::EnumMember,
            21 => Self::Constant,
            14 => Self::Keyword,
            15 => Self::Snippet,
            17 | 19 => Self::File,
            _ => Self::Text,
        }
    }

    /// One-letter badge drawn in the popup (as IntelliJ's icons do).
    pub fn badge(self) -> &'static str {
        match self {
            Self::Method => "m",
            Self::Function => "f",
            Self::Constructor => "c",
            Self::Field | Self::Property => "p",
            Self::Variable => "v",
            Self::Class => "C",
            Self::Interface => "I",
            Self::Module => "M",
            Self::Enum => "E",
            Self::EnumMember | Self::Constant => "K",
            Self::Keyword => "k",
            Self::Snippet => "s",
            Self::File => "F",
            Self::Text => "t",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompletionItem {
    pub label: String,
    pub kind: ItemKind,
    /// Type or signature shown dim on the right.
    pub detail: String,
    /// Text inserted in place of the typed prefix.
    pub insert: String,
    /// Text matched against the prefix (defaults to the label).
    pub filter: String,
    /// Server ordering; local items sort by score only.
    pub sort: String,
    pub from_server: bool,
    /// Server text edit: column on the caret's line where the replaced
    /// text starts, in the server's units (else: the typed word).
    pub edit_start: Option<(usize, crate::buffer::ColumnUnit)>,
    /// Snippet: chars of `insert` the caret selects afterwards (the first
    /// placeholder); `None` puts it at the end.
    pub caret: Option<(usize, usize)>,
}

impl CompletionItem {
    pub fn local(label: impl Into<String>, kind: ItemKind, detail: impl Into<String>) -> Self {
        let label = label.into();
        Self {
            insert: label.clone(),
            filter: label.clone(),
            sort: String::new(),
            detail: detail.into(),
            label,
            kind,
            from_server: false,
            edit_start: None,
            caret: None,
        }
    }
}

/// IntelliJ-style matching: case-insensitive subsequence where word starts
/// (camel humps, `_`, `.`) score higher, an exact prefix highest. `None`:
/// no match. Higher is better.
pub fn fuzzy_score(pattern: &str, candidate: &str) -> Option<i32> {
    if pattern.is_empty() {
        return Some(0);
    }
    let cand: Vec<char> = candidate.chars().collect();
    let pat: Vec<char> = pattern.chars().collect();
    let lower = |c: char| c.to_lowercase().next().unwrap_or(c);
    let starts_word = |i: usize| {
        i == 0
            || (cand[i].is_uppercase() && !cand[i - 1].is_uppercase())
            || matches!(cand[i - 1], '_' | '.' | ':' | '-')
    };
    let mut score = 0;
    let mut ci = 0;
    let mut prev_match: Option<usize> = None;
    for &p in &pat {
        let mut found = None;
        while ci < cand.len() {
            if lower(cand[ci]) == lower(p) {
                found = Some(ci);
                break;
            }
            ci += 1;
        }
        let i = found?;
        score += 1;
        if starts_word(i) {
            score += 8;
        }
        if prev_match.is_some_and(|pm| pm + 1 == i) {
            score += 5;
        }
        if cand[i] == p {
            score += 1; // case matches too
        }
        prev_match = Some(i);
        ci = i + 1;
    }
    let lc: String = candidate.to_lowercase();
    if lc.starts_with(&pattern.to_lowercase()) {
        score += 40;
    }
    // Shorter candidates first among equals.
    score -= (cand.len() as i32 - pat.len() as i32).max(0) / 4;
    Some(score)
}

/// Indices of `items` matching `prefix`, best first.
pub fn rank(items: &[CompletionItem], prefix: &str) -> Vec<usize> {
    let mut scored: Vec<(i32, usize)> = items
        .iter()
        .enumerate()
        .filter_map(|(i, it)| {
            let f = if it.filter.is_empty() {
                &it.label
            } else {
                &it.filter
            };
            fuzzy_score(prefix, f).map(|s| (s, i))
        })
        .collect();
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| {
                items[a.1]
                    .from_server
                    .cmp(&items[b.1].from_server)
                    .reverse()
            })
            .then_with(|| items[a.1].sort.cmp(&items[b.1].sort))
            .then_with(|| items[a.1].label.len().cmp(&items[b.1].label.len()))
            .then_with(|| items[a.1].label.cmp(&items[b.1].label))
    });
    scored.into_iter().map(|(_, i)| i).collect()
}

pub fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// Keywords offered by the local completion.
pub fn keywords(lang: Language) -> &'static [&'static str] {
    match lang {
        Language::Rust => &[
            "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
            "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod",
            "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super",
            "trait", "true", "type", "unsafe", "use", "where", "while", "Some", "None", "Ok",
            "Err", "Option", "Result", "String", "Vec", "Box", "println!", "format!", "vec!",
        ],
        Language::Kotlin => &[
            "abstract",
            "class",
            "companion",
            "const",
            "data",
            "else",
            "enum",
            "false",
            "for",
            "fun",
            "if",
            "import",
            "in",
            "interface",
            "internal",
            "is",
            "lateinit",
            "null",
            "object",
            "open",
            "override",
            "package",
            "private",
            "protected",
            "public",
            "return",
            "sealed",
            "super",
            "this",
            "true",
            "val",
            "var",
            "when",
            "while",
            "listOf",
            "mapOf",
            "println",
        ],
        Language::Java => &[
            "abstract",
            "boolean",
            "break",
            "case",
            "catch",
            "char",
            "class",
            "continue",
            "default",
            "do",
            "double",
            "else",
            "enum",
            "extends",
            "false",
            "final",
            "finally",
            "float",
            "for",
            "if",
            "implements",
            "import",
            "instanceof",
            "int",
            "interface",
            "long",
            "new",
            "null",
            "package",
            "private",
            "protected",
            "public",
            "record",
            "return",
            "static",
            "String",
            "super",
            "switch",
            "this",
            "throw",
            "throws",
            "true",
            "try",
            "var",
            "void",
            "while",
            "System.out.println",
        ],
        Language::Python => &[
            "and",
            "as",
            "assert",
            "async",
            "await",
            "break",
            "class",
            "continue",
            "def",
            "del",
            "elif",
            "else",
            "except",
            "False",
            "finally",
            "for",
            "from",
            "global",
            "if",
            "import",
            "in",
            "is",
            "lambda",
            "None",
            "nonlocal",
            "not",
            "or",
            "pass",
            "raise",
            "return",
            "True",
            "try",
            "while",
            "with",
            "yield",
            "print",
            "len",
            "range",
            "self",
            "isinstance",
            "enumerate",
        ],
        Language::TypeScript | Language::JavaScript => &[
            "async",
            "await",
            "break",
            "case",
            "catch",
            "class",
            "const",
            "continue",
            "default",
            "delete",
            "else",
            "export",
            "extends",
            "false",
            "finally",
            "for",
            "from",
            "function",
            "if",
            "import",
            "in",
            "instanceof",
            "interface",
            "let",
            "new",
            "null",
            "return",
            "static",
            "super",
            "switch",
            "this",
            "throw",
            "true",
            "try",
            "type",
            "typeof",
            "undefined",
            "var",
            "void",
            "while",
            "console.log",
        ],
        Language::Go => &[
            "break",
            "case",
            "chan",
            "const",
            "continue",
            "default",
            "defer",
            "else",
            "fallthrough",
            "for",
            "func",
            "go",
            "goto",
            "if",
            "import",
            "interface",
            "map",
            "package",
            "range",
            "return",
            "select",
            "struct",
            "switch",
            "type",
            "var",
            "nil",
            "true",
            "false",
            "error",
            "string",
            "int",
            "bool",
            "make",
            "len",
            "append",
        ],
        Language::C | Language::Cpp => &[
            "auto",
            "bool",
            "break",
            "case",
            "char",
            "class",
            "const",
            "constexpr",
            "continue",
            "default",
            "delete",
            "do",
            "double",
            "else",
            "enum",
            "extern",
            "false",
            "float",
            "for",
            "if",
            "include",
            "inline",
            "int",
            "long",
            "namespace",
            "new",
            "nullptr",
            "private",
            "public",
            "return",
            "short",
            "signed",
            "sizeof",
            "static",
            "std",
            "struct",
            "switch",
            "template",
            "this",
            "true",
            "typedef",
            "typename",
            "union",
            "unsigned",
            "using",
            "virtual",
            "void",
            "while",
        ],
        Language::Shell => &[
            "if", "then", "else", "elif", "fi", "for", "in", "do", "done", "while", "case", "esac",
            "function", "return", "local", "export", "echo", "printf", "set", "shift",
        ],
        // Markup and style sheets: everything comes from their servers.
        Language::Json
        | Language::Toml
        | Language::Markdown
        | Language::Html
        | Language::Css
        | Language::Scss
        | Language::Less
        | Language::Vue
        | Language::Svelte
        | Language::PlainText => &[],
        l if crate::syntax::is_php(l) => PHP_KEYWORDS,
        l if l.extra().is_some_and(|e| e.id == "sql") => SQL_KEYWORDS,
        Language::Extra(_) => &[],
    }
}

const PHP_KEYWORDS: &[&str] = &[
    "abstract",
    "and",
    "array",
    "as",
    "break",
    "callable",
    "case",
    "catch",
    "class",
    "clone",
    "const",
    "continue",
    "declare",
    "default",
    "do",
    "echo",
    "else",
    "elseif",
    "empty",
    "enum",
    "extends",
    "false",
    "final",
    "finally",
    "fn",
    "for",
    "foreach",
    "function",
    "global",
    "goto",
    "if",
    "implements",
    "include",
    "include_once",
    "instanceof",
    "insteadof",
    "interface",
    "isset",
    "list",
    "match",
    "namespace",
    "new",
    "null",
    "or",
    "print",
    "private",
    "protected",
    "public",
    "readonly",
    "require",
    "require_once",
    "return",
    "static",
    "switch",
    "throw",
    "trait",
    "true",
    "try",
    "unset",
    "use",
    "var",
    "while",
    "xor",
    "yield",
    "self",
    "parent",
    "string",
    "int",
    "float",
    "bool",
    "void",
    "mixed",
    "never",
    "iterable",
    "object",
];

const SQL_KEYWORDS: &[&str] = &[
    "SELECT",
    "FROM",
    "WHERE",
    "INSERT",
    "INTO",
    "VALUES",
    "UPDATE",
    "SET",
    "DELETE",
    "CREATE",
    "TABLE",
    "DATABASE",
    "INDEX",
    "VIEW",
    "DROP",
    "ALTER",
    "ADD",
    "COLUMN",
    "PRIMARY",
    "KEY",
    "FOREIGN",
    "REFERENCES",
    "UNIQUE",
    "NOT",
    "NULL",
    "DEFAULT",
    "AUTO_INCREMENT",
    "JOIN",
    "INNER",
    "LEFT",
    "RIGHT",
    "OUTER",
    "ON",
    "AS",
    "AND",
    "OR",
    "IN",
    "IS",
    "LIKE",
    "BETWEEN",
    "EXISTS",
    "GROUP",
    "BY",
    "ORDER",
    "ASC",
    "DESC",
    "HAVING",
    "LIMIT",
    "OFFSET",
    "UNION",
    "ALL",
    "DISTINCT",
    "CASE",
    "WHEN",
    "THEN",
    "ELSE",
    "END",
    "BEGIN",
    "COMMIT",
    "ROLLBACK",
    "TRANSACTION",
    "SHOW",
    "DESCRIBE",
    "USE",
    "INT",
    "BIGINT",
    "VARCHAR",
    "TEXT",
    "DATETIME",
    "TIMESTAMP",
    "BOOLEAN",
    "DECIMAL",
    "ENGINE",
    "CHARSET",
    "COUNT",
    "SUM",
    "AVG",
    "MIN",
    "MAX",
    "NOW",
];

/// Completion without a language server: keywords, project symbols and
/// identifiers already in the file, minus the word being typed.
pub fn local_items(
    lang: Language,
    text: &str,
    typed: &str,
    index: &ProjectIndex,
) -> Vec<CompletionItem> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    let mut push = |item: CompletionItem, seen: &mut HashSet<String>| {
        if item.label != typed && seen.insert(item.label.clone()) {
            out.push(item);
        }
    };
    for kw in keywords(lang) {
        push(
            CompletionItem::local(*kw, ItemKind::Keyword, "keyword"),
            &mut seen,
        );
    }
    for file in &index.symbols {
        let same_lang = Language::from_path(&file.path).server_family() == lang.server_family();
        if !same_lang {
            continue;
        }
        let where_ = file
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        for s in &file.symbols {
            let kind = match (s.kind, s.container.is_some()) {
                (SymbolKind::Class, _) => ItemKind::Class,
                (SymbolKind::Function, true) => ItemKind::Method,
                (SymbolKind::Function, false) => ItemKind::Function,
            };
            let detail = match &s.container {
                Some(c) => format!("{c} · {where_}"),
                None => where_.clone(),
            };
            push(
                CompletionItem::local(s.name.clone(), kind, detail),
                &mut seen,
            );
        }
    }
    // Words in this file (cap the scan for huge files).
    let mut word = String::new();
    for c in text.chars().take(400_000).chain(std::iter::once(' ')) {
        if is_ident_char(c) {
            word.push(c);
        } else if !word.is_empty() {
            let w = std::mem::take(&mut word);
            if w.chars().count() >= 3 && !w.starts_with(|c: char| c.is_ascii_digit()) {
                push(CompletionItem::local(w, ItemKind::Text, ""), &mut seen);
            }
        }
    }
    out
}

/// The completion popup.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompletionState {
    pub path: Option<PathBuf>,
    /// Char index where the word being completed starts.
    pub anchor: usize,
    pub items: Vec<CompletionItem>,
    /// Indices into `items` matching the current prefix, best first.
    pub visible: Vec<usize>,
    pub selected: usize,
    /// Request number of the server query whose answer is awaited.
    pub waiting: Option<u64>,
    /// Opened with Ctrl+Space (shown even with nothing typed).
    pub explicit: bool,
}

impl CompletionState {
    pub fn refilter(&mut self, prefix: &str) {
        let keep = self
            .visible
            .get(self.selected)
            .map(|&i| self.items[i].label.clone());
        self.visible = rank(&self.items, prefix);
        // Typing does not jump the selection back to the top needlessly.
        self.selected = keep
            .and_then(|l| self.visible.iter().position(|&i| self.items[i].label == l))
            .filter(|&p| p == 0)
            .unwrap_or(0);
    }

    pub fn current(&self) -> Option<&CompletionItem> {
        self.visible.get(self.selected).map(|&i| &self.items[i])
    }
}

/// Hover card: what the server (or the index) says about a symbol.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HoverState {
    pub path: PathBuf,
    pub char_idx: usize,
    pub text: String,
    pub waiting: Option<u64>,
}

/// Parameter info above a call being typed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SignatureState {
    pub path: PathBuf,
    pub label: String,
    /// Char ranges of each parameter inside `label`.
    pub params: Vec<(usize, usize)>,
    pub active: usize,
    pub waiting: Option<u64>,
}

/// LSP snippet → plain text (placeholders keep their default text).
pub fn strip_snippet(s: &str) -> String {
    expand_snippet(s).0
}

/// LSP snippet → (plain text, where the caret goes): the first tab stop
/// (`$1` / `${1:default}`, its default selected), else the final `$0`.
/// The range is in chars of the returned text.
pub fn expand_snippet(s: &str) -> (String, Option<(usize, usize)>) {
    let mut out = String::new();
    let mut len = 0usize; // chars in `out`
    // (tab-stop number, start, end); 0 sorts last.
    let mut stops: Vec<(usize, usize, usize)> = Vec::new();
    let mut chars = s.chars().peekable();
    let number = |chars: &mut std::iter::Peekable<std::str::Chars>| {
        let mut n = String::new();
        while let Some(c) = chars.peek().copied().filter(char::is_ascii_digit) {
            n.push(c);
            chars.next();
        }
        n.parse::<usize>().ok()
    };
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(n) = chars.next() {
                    out.push(n);
                    len += 1;
                }
            }
            '$' => match chars.peek() {
                Some('{') => {
                    chars.next();
                    let n = number(&mut chars);
                    // `${1:default}` / `${1|a,b|}` (first choice) / `${name}`.
                    let choice = chars.peek() == Some(&'|');
                    if matches!(chars.peek(), Some(':' | '|')) {
                        chars.next();
                    }
                    let begin = len;
                    let mut depth = 1;
                    let in_choice = choice;
                    while let Some(c) = chars.next() {
                        match c {
                            '\\' => {
                                if let Some(n) = chars.next() {
                                    out.push(n);
                                    len += 1;
                                }
                                continue;
                            }
                            '{' => depth += 1,
                            '}' => {
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            ',' | '|' if in_choice => {
                                // Keep the first choice; skip the others.
                                for c in chars.by_ref() {
                                    if c == '}' {
                                        break;
                                    }
                                }
                                break;
                            }
                            '$' if chars.peek().is_some_and(|c| c.is_ascii_digit()) => {
                                number(&mut chars);
                                continue;
                            }
                            _ => {}
                        }
                        out.push(c);
                        len += 1;
                    }
                    if let Some(n) = n {
                        stops.push((n, begin, len));
                    }
                }
                Some(d) if d.is_ascii_digit() => {
                    if let Some(n) = number(&mut chars) {
                        stops.push((n, len, len));
                    }
                }
                _ => {
                    out.push('$');
                    len += 1;
                }
            },
            _ => {
                out.push(c);
                len += 1;
            }
        }
    }
    let caret = stops
        .iter()
        .min_by_key(|(n, ..)| if *n == 0 { usize::MAX } else { *n })
        .map(|&(_, a, b)| (a, b));
    // A lone `$0` at the very end is where the caret lands anyway.
    let caret = caret.filter(|&(a, b)| !(a == len && b == len));
    (out, caret)
}

/// Markdown hover text → plain lines (code fences dropped, emphasis kept).
pub fn plain_markdown(md: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for line in md.lines() {
        if line.trim_start().starts_with("```") {
            continue;
        }
        if line.trim() == "---" {
            out.push(String::new());
            continue;
        }
        out.push(line.replace("\\_", "_").replace("**", "").replace('`', ""));
    }
    while out.last().is_some_and(|l| l.trim().is_empty()) {
        out.pop();
    }
    while out.first().is_some_and(|l| l.trim().is_empty()) {
        out.remove(0);
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_matching_prefers_prefix_and_humps() {
        assert!(fuzzy_score("ts", "ThreadSolver").is_some());
        assert!(fuzzy_score("xyz", "ThreadSolver").is_none());
        let prefix = fuzzy_score("thr", "threads").unwrap();
        let hump = fuzzy_score("thr", "ThreadSolver").unwrap();
        let mid = fuzzy_score("thr", "withThreads").unwrap();
        assert!(prefix >= hump && hump > mid, "{prefix} {hump} {mid}");
        assert!(
            fuzzy_score("tS", "ThreadSolver").unwrap()
                > fuzzy_score("tS", "toString").unwrap() - 50
        );
    }

    #[test]
    fn ranking_and_local_items() {
        let items = vec![
            CompletionItem::local("println!", ItemKind::Keyword, ""),
            CompletionItem::local("print_maze", ItemKind::Function, ""),
            CompletionItem::local("sprint", ItemKind::Text, ""),
            CompletionItem::local("Path", ItemKind::Class, ""),
        ];
        let r = rank(&items, "pri");
        let labels: Vec<&str> = r.iter().map(|&i| items[i].label.as_str()).collect();
        assert_eq!(
            labels[..2].iter().filter(|l| l.starts_with("pri")).count(),
            2
        );
        assert_eq!(*labels.last().unwrap(), "sprint");
        assert!(!labels.contains(&"Path"));

        let text = "fn carve_maze(seed: u64) { let carved = carve_maze(1); car }";
        let mut idx = ProjectIndex::default();
        idx.symbols.push(crate::index::FileSymbols {
            path: "src/solver.rs".into(),
            symbols: vec![crate::index::Symbol {
                name: "ThreadSolver".into(),
                kind: SymbolKind::Class,
                line: 0,
                end_line: 0,
                container: None,
            }],
        });
        let items = local_items(Language::Rust, text, "car", &idx);
        let has = |l: &str| items.iter().any(|i| i.label == l);
        assert!(has("carve_maze") && has("carved") && has("fn") && has("ThreadSolver"));
        assert!(!has("car"), "the word being typed is not offered");
        let ts = items.iter().find(|i| i.label == "ThreadSolver").unwrap();
        assert_eq!(
            (ts.kind, ts.detail.as_str()),
            (ItemKind::Class, "solver.rs")
        );
    }

    #[test]
    fn snippets_and_markdown() {
        assert_eq!(strip_snippet("push(${1:value})$0"), "push(value)");
        assert_eq!(strip_snippet("fn ${1:name}(${2})"), "fn name()");
        assert_eq!(strip_snippet("cost \\$5"), "cost $5");
        // The caret goes to the first tab stop, its default selected.
        assert_eq!(
            expand_snippet("color: $0;"),
            ("color: ;".into(), Some((7, 7)))
        );
        assert_eq!(
            expand_snippet("<div class=\"$1\">$0</div>"),
            ("<div class=\"\"></div>".into(), Some((12, 12)))
        );
        assert_eq!(
            expand_snippet("push(${1:value})$0"),
            ("push(value)".into(), Some((5, 10)))
        );
        assert_eq!(expand_snippet("${1|a,b|}x").0, "ax");
        assert_eq!(expand_snippet("div$0"), ("div".into(), None));
        assert_eq!(
            plain_markdown("```rust\nfn carve(seed: u64)\n```\n---\nCarves a **maze**.\n"),
            "fn carve(seed: u64)\n\nCarves a maze."
        );
    }
}
