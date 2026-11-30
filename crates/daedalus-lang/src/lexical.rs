//! Lexical highlighting for languages without a tree-sitter grammar in this
//! build (Ruby, Lua, YAML, C#, Swift, SQL, …): comments, strings, numbers,
//! keywords, types and calls from a small per-language table, no new
//! dependency. A [`Lexer`] keeps the scanner state at the start of every
//! line, so multi-line comments and strings colour correctly and drawing
//! only scans the visible lines; edits rescan from the first changed line.

use std::ops::Range;

use ropey::Rope;

use crate::buffer::TextBuffer;
use crate::language::Language;
use crate::syntax::{Highlight, has_grammar};

/// Scanner state carried from one line into the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum State {
    #[default]
    Normal,
    /// Inside `spec.block_comments[idx]`, `depth` levels deep.
    Block { idx: u8, depth: u8 },
    /// Inside the multi-line string `spec.strings[idx]`.
    Str { idx: u8 },
    /// Inside a Lua long bracket `[==[ … ]==]` (comment or string).
    Long { level: u8, comment: bool },
    /// Between Ruby's `=begin` and `=end`.
    RubyDoc,
    /// Inside a markup tag (`<a href="…"` spanning lines).
    Tag,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Code,
    Ruby,
    Lua,
    Lisp,
    Yaml,
    Markup,
    Dockerfile,
}

#[derive(Debug)]
struct Spec {
    kind: Kind,
    line_comments: &'static [&'static str],
    block_comments: &'static [(&'static str, &'static str)],
    /// Block comments nest (Swift, F#).
    nested: bool,
    /// (open, close, multi-line); longest openers first.
    strings: &'static [(&'static str, &'static str, bool)],
    keywords: &'static [&'static str],
    /// `true`, `nil`, … (coloured as keywords, like tree-sitter's `boolean`).
    literals: &'static [&'static str],
    types: &'static [&'static str],
    /// The next word after one of these names a function (`def`, `func`).
    defs: &'static [&'static str],
    case_insensitive: bool,
    /// Capitalised words are types / constants.
    capital_types: bool,
    /// Characters allowed inside words besides letters, digits and `_`.
    word_extra: &'static str,
    /// `@name` is an annotation / instance variable.
    at_names: bool,
    /// `$name` / `${…}` is a variable.
    dollar_names: bool,
}

const C_STRINGS: &[(&str, &str, bool)] = &[("\"", "\"", false), ("'", "'", false)];
const TRIPLE_STRINGS: &[(&str, &str, bool)] = &[
    ("\"\"\"", "\"\"\"", true),
    ("'''", "'''", true),
    ("\"", "\"", false),
    ("'", "'", false),
];

const fn code(keywords: &'static [&'static str]) -> Spec {
    Spec {
        kind: Kind::Code,
        line_comments: &["//"],
        block_comments: &[("/*", "*/")],
        nested: false,
        strings: C_STRINGS,
        keywords,
        literals: &["true", "false", "null"],
        types: &[],
        defs: &[],
        case_insensitive: false,
        capital_types: true,
        word_extra: "",
        at_names: false,
        dollar_names: false,
    }
}

static RUBY: Spec = Spec {
    kind: Kind::Ruby,
    line_comments: &["#"],
    block_comments: &[],
    strings: &[("\"", "\"", true), ("'", "'", true), ("`", "`", false)],
    literals: &[
        "true", "false", "nil", "self", "super", "__FILE__", "__LINE__", "__dir__",
    ],
    defs: &["def"],
    word_extra: "?!",
    at_names: true,
    dollar_names: true,
    ..code(&[
        "alias",
        "and",
        "begin",
        "break",
        "case",
        "class",
        "def",
        "defined?",
        "do",
        "else",
        "elsif",
        "end",
        "ensure",
        "for",
        "if",
        "in",
        "module",
        "next",
        "not",
        "or",
        "redo",
        "rescue",
        "retry",
        "return",
        "then",
        "undef",
        "unless",
        "until",
        "when",
        "while",
        "yield",
        "require",
        "require_relative",
        "include",
        "extend",
        "prepend",
        "attr_reader",
        "attr_writer",
        "attr_accessor",
        "private",
        "protected",
        "public",
        "raise",
        "loop",
        "puts",
        "print",
        "p",
        "lambda",
        "proc",
        "module_function",
    ])
};

static LUA: Spec = Spec {
    kind: Kind::Lua,
    line_comments: &["--"],
    block_comments: &[],
    strings: C_STRINGS,
    literals: &["true", "false", "nil", "self"],
    defs: &["function"],
    capital_types: false,
    ..code(&[
        "and", "break", "do", "else", "elseif", "end", "for", "function", "goto", "if", "in",
        "local", "not", "or", "repeat", "return", "then", "until", "while", "require",
    ])
};

static LUAU: Spec = Spec {
    kind: Kind::Lua,
    line_comments: &["--"],
    block_comments: &[],
    strings: &[("\"", "\"", false), ("'", "'", false), ("`", "`", false)],
    literals: &["true", "false", "nil", "self"],
    types: &[
        "any", "boolean", "number", "string", "thread", "unknown", "never", "buffer",
    ],
    defs: &["function"],
    ..code(&[
        "and", "break", "continue", "do", "else", "elseif", "end", "export", "for", "function",
        "if", "in", "local", "not", "or", "repeat", "return", "then", "type", "typeof", "until",
        "while", "require",
    ])
};

static FENNEL: Spec = Spec {
    kind: Kind::Lisp,
    line_comments: &[";"],
    block_comments: &[],
    strings: &[("\"", "\"", true)],
    literals: &["true", "false", "nil"],
    defs: &["fn", "lambda", "λ", "macro"],
    capital_types: false,
    word_extra: "-?!*<>=/+.:%&^~|$",
    ..code(&[
        "fn",
        "lambda",
        "λ",
        "let",
        "local",
        "var",
        "set",
        "global",
        "if",
        "when",
        "do",
        "each",
        "for",
        "while",
        "match",
        "case",
        "macro",
        "macros",
        "import-macros",
        "require-macros",
        "values",
        "and",
        "or",
        "not",
        "tset",
        "doto",
        "->",
        "->>",
        "-?>",
        "-?>>",
        "partial",
        "pick-values",
        "collect",
        "icollect",
        "accumulate",
        "faccumulate",
        "fcollect",
        "require",
        "include",
        "quote",
        "hashfn",
        "with-open",
        "where",
        "or",
    ])
};

static YAML: Spec = Spec {
    kind: Kind::Yaml,
    line_comments: &["#"],
    block_comments: &[],
    literals: &[
        "true", "false", "null", "yes", "no", "on", "off", "True", "False", "Null", "TRUE",
        "FALSE", "NULL", "~",
    ],
    capital_types: false,
    word_extra: "-.",
    ..code(&[])
};

static XML: Spec = Spec {
    kind: Kind::Markup,
    line_comments: &[],
    block_comments: &[("<!--", "-->")],
    strings: &[("\"", "\"", true), ("'", "'", true)],
    capital_types: false,
    word_extra: "-.:",
    ..code(&[])
};

static DOCKERFILE: Spec = Spec {
    kind: Kind::Dockerfile,
    line_comments: &["#"],
    block_comments: &[],
    case_insensitive: true,
    capital_types: false,
    word_extra: "-",
    dollar_names: true,
    ..code(&[
        "from",
        "as",
        "run",
        "cmd",
        "label",
        "maintainer",
        "expose",
        "env",
        "add",
        "copy",
        "entrypoint",
        "volume",
        "user",
        "workdir",
        "arg",
        "onbuild",
        "stopsignal",
        "healthcheck",
        "shell",
    ])
};

static TERRAFORM: Spec = Spec {
    line_comments: &["#", "//"],
    strings: &[("\"", "\"", false)],
    capital_types: false,
    types: &[
        "string", "number", "bool", "list", "map", "set", "object", "tuple", "any",
    ],
    word_extra: "-",
    ..code(&[
        "resource",
        "data",
        "variable",
        "output",
        "locals",
        "module",
        "provider",
        "terraform",
        "backend",
        "required_providers",
        "dynamic",
        "for_each",
        "count",
        "depends_on",
        "lifecycle",
        "provisioner",
        "connection",
        "moved",
        "import",
        "removed",
        "check",
        "for",
        "in",
        "if",
        "else",
        "endif",
        "endfor",
    ])
};

static SQL: Spec = Spec {
    line_comments: &["--", "#"],
    strings: &[("'", "'", true), ("\"", "\"", false), ("`", "`", false)],
    literals: &["true", "false", "null"],
    types: &[
        "int",
        "integer",
        "bigint",
        "smallint",
        "tinyint",
        "decimal",
        "numeric",
        "float",
        "real",
        "double",
        "char",
        "varchar",
        "text",
        "blob",
        "date",
        "time",
        "datetime",
        "timestamp",
        "boolean",
        "bool",
        "serial",
        "uuid",
        "json",
        "jsonb",
        "bytea",
        "enum",
    ],
    case_insensitive: true,
    capital_types: false,
    ..code(&[
        "select",
        "from",
        "where",
        "and",
        "or",
        "not",
        "in",
        "is",
        "like",
        "between",
        "insert",
        "into",
        "values",
        "update",
        "set",
        "delete",
        "create",
        "table",
        "view",
        "index",
        "drop",
        "alter",
        "add",
        "column",
        "primary",
        "key",
        "foreign",
        "references",
        "unique",
        "default",
        "constraint",
        "join",
        "inner",
        "left",
        "right",
        "full",
        "outer",
        "cross",
        "on",
        "as",
        "group",
        "by",
        "order",
        "having",
        "limit",
        "offset",
        "union",
        "all",
        "distinct",
        "case",
        "when",
        "then",
        "else",
        "end",
        "exists",
        "asc",
        "desc",
        "begin",
        "commit",
        "rollback",
        "transaction",
        "if",
        "database",
        "schema",
        "use",
        "with",
        "returning",
        "auto_increment",
        "check",
        "grant",
        "revoke",
        "trigger",
        "procedure",
        "function",
        "return",
        "returns",
        "declare",
        "replace",
        "truncate",
        "cascade",
        "engine",
        "charset",
        "collate",
        "unsigned",
    ])
};

static CSHARP: Spec = Spec {
    strings: &[
        ("@\"", "\"", true),
        ("$\"", "\"", false),
        ("\"", "\"", false),
        ("'", "'", false),
    ],
    types: &[
        "bool", "byte", "sbyte", "char", "decimal", "double", "float", "int", "uint", "long",
        "ulong", "short", "ushort", "object", "string", "void", "var", "dynamic", "nint", "nuint",
    ],
    ..code(&[
        "abstract",
        "as",
        "base",
        "break",
        "case",
        "catch",
        "checked",
        "class",
        "const",
        "continue",
        "default",
        "delegate",
        "do",
        "else",
        "enum",
        "event",
        "explicit",
        "extern",
        "finally",
        "fixed",
        "for",
        "foreach",
        "goto",
        "if",
        "implicit",
        "in",
        "interface",
        "internal",
        "is",
        "lock",
        "namespace",
        "new",
        "operator",
        "out",
        "override",
        "params",
        "private",
        "protected",
        "public",
        "readonly",
        "record",
        "ref",
        "return",
        "sealed",
        "sizeof",
        "stackalloc",
        "static",
        "struct",
        "switch",
        "this",
        "throw",
        "try",
        "typeof",
        "unchecked",
        "unsafe",
        "using",
        "virtual",
        "volatile",
        "while",
        "async",
        "await",
        "get",
        "set",
        "init",
        "yield",
        "where",
        "when",
        "and",
        "or",
        "not",
        "with",
        "required",
        "global",
        "partial",
        "nameof",
        "file",
        "scoped",
    ])
};

static FSHARP: Spec = Spec {
    line_comments: &["//"],
    block_comments: &[("(*", "*)")],
    nested: true,
    strings: &[("\"\"\"", "\"\"\"", true), ("\"", "\"", true)],
    literals: &["true", "false", "null", "()"],
    types: &[
        "int", "float", "string", "bool", "char", "unit", "byte", "decimal", "double", "int64",
        "uint", "obj", "list", "option", "seq", "array", "exn",
    ],
    defs: &["let", "member", "and"],
    ..code(&[
        "abstract",
        "and",
        "as",
        "assert",
        "base",
        "begin",
        "class",
        "default",
        "delegate",
        "do",
        "done",
        "downcast",
        "downto",
        "elif",
        "else",
        "end",
        "exception",
        "extern",
        "finally",
        "fun",
        "function",
        "global",
        "if",
        "in",
        "inherit",
        "inline",
        "interface",
        "internal",
        "lazy",
        "let",
        "match",
        "member",
        "module",
        "mutable",
        "namespace",
        "new",
        "not",
        "of",
        "open",
        "or",
        "override",
        "private",
        "public",
        "rec",
        "return",
        "static",
        "struct",
        "then",
        "to",
        "try",
        "type",
        "upcast",
        "use",
        "val",
        "when",
        "while",
        "with",
        "yield",
        "async",
        "task",
    ])
};

static SWIFT: Spec = Spec {
    nested: true,
    strings: &[("\"\"\"", "\"\"\"", true), ("\"", "\"", false)],
    literals: &["true", "false", "nil", "self", "Self", "super"],
    defs: &["func"],
    at_names: true,
    ..code(&[
        "associatedtype",
        "class",
        "deinit",
        "enum",
        "extension",
        "fileprivate",
        "func",
        "import",
        "init",
        "inout",
        "internal",
        "let",
        "open",
        "operator",
        "private",
        "protocol",
        "public",
        "rethrows",
        "static",
        "struct",
        "subscript",
        "typealias",
        "var",
        "break",
        "case",
        "continue",
        "default",
        "defer",
        "do",
        "else",
        "fallthrough",
        "for",
        "guard",
        "if",
        "in",
        "repeat",
        "return",
        "switch",
        "where",
        "while",
        "as",
        "catch",
        "is",
        "throw",
        "throws",
        "try",
        "async",
        "await",
        "some",
        "any",
        "actor",
        "override",
        "mutating",
        "nonmutating",
        "lazy",
        "weak",
        "unowned",
        "final",
        "required",
        "convenience",
        "optional",
        "indirect",
        "get",
        "set",
        "willSet",
        "didSet",
        "consuming",
        "borrowing",
        "nonisolated",
        "package",
    ])
};

static DART: Spec = Spec {
    strings: TRIPLE_STRINGS,
    types: &["int", "double", "num", "bool", "void", "dynamic", "var"],
    at_names: true,
    dollar_names: true,
    literals: &["true", "false", "null", "this", "super"],
    ..code(&[
        "abstract",
        "as",
        "assert",
        "async",
        "await",
        "base",
        "break",
        "case",
        "catch",
        "class",
        "const",
        "continue",
        "covariant",
        "default",
        "deferred",
        "do",
        "else",
        "enum",
        "export",
        "extends",
        "extension",
        "external",
        "factory",
        "final",
        "finally",
        "for",
        "Function",
        "get",
        "hide",
        "if",
        "implements",
        "import",
        "in",
        "interface",
        "is",
        "late",
        "library",
        "mixin",
        "new",
        "of",
        "on",
        "operator",
        "part",
        "required",
        "rethrow",
        "return",
        "sealed",
        "set",
        "show",
        "static",
        "switch",
        "sync",
        "throw",
        "try",
        "typedef",
        "when",
        "while",
        "with",
        "yield",
    ])
};

static GROOVY: Spec = Spec {
    strings: TRIPLE_STRINGS,
    types: &[
        "boolean", "byte", "char", "double", "float", "int", "long", "short", "void", "String",
        "Object",
    ],
    defs: &["def"],
    at_names: true,
    dollar_names: true,
    literals: &["true", "false", "null", "this", "super", "it"],
    ..code(&[
        "abstract",
        "as",
        "assert",
        "break",
        "case",
        "catch",
        "class",
        "const",
        "continue",
        "def",
        "default",
        "do",
        "else",
        "enum",
        "extends",
        "final",
        "finally",
        "for",
        "goto",
        "if",
        "implements",
        "import",
        "in",
        "instanceof",
        "interface",
        "native",
        "new",
        "package",
        "private",
        "protected",
        "public",
        "return",
        "static",
        "strictfp",
        "super",
        "switch",
        "synchronized",
        "throw",
        "throws",
        "trait",
        "transient",
        "try",
        "var",
        "volatile",
        "while",
    ])
};

/// Any other language: comments from its definition, C-style strings and
/// numbers, and a few words most languages share.
static GENERIC: Spec = Spec {
    capital_types: false,
    ..code(&[
        "if", "else", "for", "while", "return", "function", "fn", "func", "def", "class", "import",
        "module", "let", "var", "const", "end", "match", "case",
    ])
};

fn spec(lang: Language) -> Option<&'static Spec> {
    let extra = lang.extra()?;
    Some(match extra.id {
        "ruby" => &RUBY,
        "lua" => &LUA,
        "luau" => &LUAU,
        "fennel" => &FENNEL,
        "yaml" => &YAML,
        "xml" => &XML,
        "dockerfile" => &DOCKERFILE,
        "terraform" => &TERRAFORM,
        "sql" => &SQL,
        "csharp" => &CSHARP,
        "fsharp" => &FSHARP,
        "swift" => &SWIFT,
        "dart" => &DART,
        "groovy" => &GROOVY,
        _ => &GENERIC,
    })
}

/// Line-by-line highlighter for one buffer of a language with no grammar.
#[derive(Debug)]
pub struct Lexer {
    language: Language,
    spec: &'static Spec,
    /// Comment markers of a [`GENERIC`] language (from its definition).
    generic_comments: (Option<&'static str>, Option<(&'static str, &'static str)>),
    /// State at the start of each line.
    starts: Vec<State>,
}

impl Lexer {
    /// `None` when `language` has a grammar here, is plain text, or is not
    /// part of this edition.
    pub fn new(language: Language, buffer: &TextBuffer) -> Option<Self> {
        if language == Language::PlainText
            || has_grammar(language)
            || !crate::edition::allows(language)
        {
            return None;
        }
        let spec = spec(language)?;
        let mut lexer = Self {
            language,
            spec,
            generic_comments: (language.line_comment(), language.block_comment()),
            starts: Vec::new(),
        };
        lexer.rescan(buffer.rope(), 0);
        Some(lexer)
    }

    pub fn language(&self) -> Language {
        self.language
    }

    /// Recompute line states from `from_line` (the first edited line) on.
    pub fn rescan(&mut self, rope: &Rope, from_line: usize) {
        let lines = rope.len_lines();
        let from = from_line.min(self.starts.len()).min(lines);
        self.starts.truncate(from.max(1));
        if self.starts.is_empty() {
            self.starts.push(State::Normal);
        }
        let mut st = self.starts[self.starts.len() - 1];
        let mut buf = String::new();
        for l in self.starts.len() - 1..lines {
            buf.clear();
            buf.extend(rope.line(l).chunks());
            st = self.lex_line(&buf, st, None);
            if l + 1 < lines {
                self.starts.push(st);
            }
        }
    }

    /// Same contract as [`crate::syntax::Syntax::highlight_lines`]: one
    /// entry per line, one class per byte.
    pub fn highlight_lines(&self, buffer: &TextBuffer, lines: Range<usize>) -> Vec<Vec<Highlight>> {
        let rope = buffer.rope();
        let lines = lines.start.min(rope.len_lines())..lines.end.min(rope.len_lines());
        let mut buf = String::new();
        lines
            .map(|l| {
                buf.clear();
                buf.extend(rope.line(l).chunks());
                let mut out = vec![Highlight::Plain; buf.len()];
                let st = self.starts.get(l).copied().unwrap_or_default();
                self.lex_line(&buf, st, Some(&mut out));
                out
            })
            .collect()
    }

    fn line_comments(&self) -> &[&'static str] {
        if std::ptr::eq(self.spec, &GENERIC) {
            self.generic_comments.0.as_slice()
        } else {
            self.spec.line_comments
        }
    }

    fn block_comments(&self) -> &[(&'static str, &'static str)] {
        if std::ptr::eq(self.spec, &GENERIC) {
            self.generic_comments.1.as_slice()
        } else {
            self.spec.block_comments
        }
    }

    /// Scan one line from `st`, colouring into `out` when given; returns the
    /// state at the start of the next line.
    fn lex_line(&self, s: &str, mut st: State, mut out: Option<&mut [Highlight]>) -> State {
        let spec = self.spec;
        let b = s.as_bytes();
        let n = b.len();
        let mut paint = |r: Range<usize>, h: Highlight| {
            if let Some(o) = out.as_deref_mut() {
                for x in &mut o[r.start.min(n)..r.end.min(n)] {
                    *x = h;
                }
            }
        };
        let content_end = s.trim_end_matches(['\n', '\r']).len();
        let mut i = 0;
        // Word just seen that names the next word a function (`def`).
        let mut after_def = false;
        // Lisp: the next word is the head of a list.
        let mut list_head = false;
        // YAML / Dockerfile: still at the first token of the line.
        let mut line_start = true;

        while i < content_end {
            match st {
                State::Block { idx, depth } => {
                    let (open, close) = self.block_comments()[idx as usize];
                    let start = i;
                    let mut depth = depth;
                    while i < content_end {
                        if s[i..].starts_with(close) {
                            i += close.len();
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        } else if spec.nested && s[i..].starts_with(open) {
                            i += open.len();
                            depth += 1;
                        } else {
                            i += char_len(b[i]);
                        }
                    }
                    paint(start..i, Highlight::Comment);
                    st = if depth == 0 {
                        State::Normal
                    } else {
                        State::Block { idx, depth }
                    };
                    continue;
                }
                State::Str { idx } => {
                    let (_, close, _) = spec.strings[idx as usize];
                    let start = i;
                    match find_close(s, i, content_end, close, escape(spec, close)) {
                        Some(end) => {
                            i = end;
                            st = if spec.kind == Kind::Markup {
                                State::Tag
                            } else {
                                State::Normal
                            };
                        }
                        None => i = content_end,
                    }
                    paint(start..i, Highlight::String);
                    continue;
                }
                State::Long { level, comment } => {
                    let close = format!("]{}]", "=".repeat(level as usize));
                    let start = i;
                    match s[i..content_end].find(&close) {
                        Some(p) => {
                            i += p + close.len();
                            st = State::Normal;
                        }
                        None => i = content_end,
                    }
                    let h = if comment {
                        Highlight::Comment
                    } else {
                        Highlight::String
                    };
                    paint(start..i, h);
                    continue;
                }
                State::RubyDoc => {
                    paint(0..content_end, Highlight::Comment);
                    return if s.starts_with("=end") {
                        State::Normal
                    } else {
                        State::RubyDoc
                    };
                }
                State::Tag => {
                    let c = b[i];
                    if c == b'>' {
                        paint(i..i + 1, Highlight::Keyword);
                        i += 1;
                        st = State::Normal;
                    } else if s[i..].starts_with("/>") || s[i..].starts_with("?>") {
                        paint(i..i + 2, Highlight::Keyword);
                        i += 2;
                        st = State::Normal;
                    } else if let Some(idx) = spec
                        .strings
                        .iter()
                        .position(|(o, _, _)| s[i..].starts_with(o))
                    {
                        st = State::Str { idx: idx as u8 };
                        i += spec.strings[idx].0.len();
                        paint(i - 1..i, Highlight::String);
                    } else if is_word_start(spec, s, i) {
                        let end = word_end(spec, s, i, content_end);
                        paint(i..end, Highlight::Annotation);
                        i = end;
                    } else {
                        i += char_len(c);
                    }
                    continue;
                }
                State::Normal => {}
            }

            let c = b[i];
            let rest = &s[i..];

            if c == b' ' || c == b'\t' {
                i += 1;
                continue;
            }

            // Ruby: `=begin` … `=end` at the start of a line.
            if spec.kind == Kind::Ruby && i == 0 && rest.starts_with("=begin") {
                paint(0..content_end, Highlight::Comment);
                return State::RubyDoc;
            }

            // Markup text: tags, entities, comments, CDATA.
            if spec.kind == Kind::Markup {
                if rest.starts_with("<!--") {
                    st = State::Block { idx: 0, depth: 1 };
                    paint(i..i + 4, Highlight::Comment);
                    i += 4;
                    continue;
                }
                if rest.starts_with("<![CDATA[") {
                    let start = i;
                    i = rest.find("]]>").map_or(content_end, |p| i + p + 3);
                    paint(start..i, Highlight::String);
                    continue;
                }
                if c == b'<' {
                    let start = i;
                    i += 1;
                    if i < content_end && matches!(b[i], b'/' | b'?' | b'!') {
                        i += 1;
                    }
                    let end = word_end(spec, s, i, content_end);
                    paint(start..end, Highlight::Keyword);
                    i = end;
                    st = State::Tag;
                    continue;
                }
                if c == b'&'
                    && let Some(p) = rest[..content_end - i].find(';').filter(|p| *p < 12)
                {
                    paint(i..i + p + 1, Highlight::Constant);
                    i += p + 1;
                    continue;
                }
                i += char_len(c);
                continue;
            }

            // Lua long comments / strings: `--[[ … ]]`, `[==[ … ]==]`.
            if spec.kind == Kind::Lua {
                let (skip, comment) = if rest.starts_with("--") {
                    (2, true)
                } else {
                    (0, false)
                };
                if let Some(level) = long_open(&rest[skip..]) {
                    st = State::Long { level, comment };
                    let open = skip + 2 + level as usize;
                    let h = if comment {
                        Highlight::Comment
                    } else {
                        Highlight::String
                    };
                    paint(i..i + open, h);
                    i += open;
                    continue;
                }
            }

            // Line comments (YAML / Dockerfile `#` only after a space).
            if let Some(lc) = self
                .line_comments()
                .iter()
                .find(|lc| rest.starts_with(**lc))
            {
                let spaced = i == 0 || matches!(b[i - 1], b' ' | b'\t');
                let needs_space =
                    matches!(spec.kind, Kind::Yaml | Kind::Dockerfile | Kind::Ruby) && *lc == "#";
                if spaced || !needs_space {
                    paint(i..content_end, Highlight::Comment);
                    return State::Normal;
                }
            }

            // Block comments.
            if let Some(idx) = self
                .block_comments()
                .iter()
                .position(|(o, _)| rest.starts_with(o))
            {
                let open = self.block_comments()[idx].0;
                paint(i..i + open.len(), Highlight::Comment);
                i += open.len();
                st = State::Block {
                    idx: idx as u8,
                    depth: 1,
                };
                continue;
            }

            // Strings.
            if let Some(idx) = spec
                .strings
                .iter()
                .position(|(o, _, _)| rest.starts_with(o))
            {
                let (open, close, multi) = spec.strings[idx];
                // `don't`, F# `'a`: a quote right after a word does not open
                // a string.
                let glued = open == "'" && i > 0 && is_word_byte(spec, b[i - 1]);
                if !glued {
                    let start = i;
                    match find_close(s, i + open.len(), content_end, close, escape(spec, close)) {
                        Some(end) => {
                            paint(start..end, Highlight::String);
                            i = end;
                            after_def = false;
                            line_start = false;
                            continue;
                        }
                        None if multi => {
                            paint(start..content_end, Highlight::String);
                            return State::Str { idx: idx as u8 };
                        }
                        // Unterminated on one line: colour to the end only
                        // for real string quotes.
                        None if open == "\"" => {
                            paint(start..content_end, Highlight::String);
                            return State::Normal;
                        }
                        None => {}
                    }
                }
            }

            // Numbers.
            if c.is_ascii_digit() && (i == 0 || !is_word_byte(spec, b[i - 1])) {
                let start = i;
                i += 1;
                while i < content_end {
                    let d = b[i];
                    if d.is_ascii_alphanumeric() || d == b'_' {
                        i += 1;
                    } else if d == b'.' && i + 1 < content_end && b[i + 1].is_ascii_digit() {
                        i += 2;
                    } else {
                        break;
                    }
                }
                paint(start..i, Highlight::Number);
                line_start = false;
                continue;
            }

            // `@name` (Ruby instance variables, Swift / Dart / Groovy
            // annotations).
            if c == b'@' && spec.at_names {
                let mut j = i + 1;
                if j < content_end && b[j] == b'@' {
                    j += 1;
                }
                if is_word_start(spec, s, j) {
                    let end = word_end(spec, s, j, content_end);
                    paint(i..end, Highlight::Annotation);
                    i = end;
                    continue;
                }
            }

            // `$name`, `${…}`.
            if c == b'$' && spec.dollar_names {
                if rest.starts_with("${") {
                    let end = rest[..content_end - i]
                        .find('}')
                        .map_or(content_end, |p| i + p + 1);
                    paint(i..end, Highlight::Constant);
                    i = end;
                    continue;
                }
                if is_word_start(spec, s, i + 1) {
                    let end = word_end(spec, s, i + 1, content_end);
                    paint(i..end, Highlight::Constant);
                    i = end;
                    continue;
                }
            }

            // Ruby `:symbol`; Fennel `:keyword`.
            if c == b':'
                && matches!(spec.kind, Kind::Ruby | Kind::Lisp)
                && (i == 0 || !matches!(b[i - 1], b':') && !is_word_byte(spec, b[i - 1]))
                && is_word_start(spec, s, i + 1)
            {
                let end = word_end(spec, s, i + 1, content_end);
                paint(i..end, Highlight::Constant);
                i = end;
                continue;
            }

            // YAML: `key:` (also after `- `), document markers, anchors.
            if spec.kind == Kind::Yaml {
                if line_start && (rest.starts_with("---") || rest.starts_with("...")) {
                    paint(i..i + 3, Highlight::Keyword);
                    i += 3;
                    continue;
                }
                if c == b'-' && i + 1 < n && matches!(b[i + 1], b' ' | b'\n' | b'\r') {
                    paint(i..i + 1, Highlight::Keyword);
                    i += 1;
                    continue;
                }
                if matches!(c, b'&' | b'*') && is_word_start(spec, s, i + 1) {
                    let end = word_end(spec, s, i + 1, content_end);
                    paint(i..end, Highlight::Annotation);
                    i = end;
                    continue;
                }
                if line_start && let Some(end) = yaml_key_end(s, i, content_end) {
                    paint(i..end, Highlight::Keyword);
                    i = end;
                    line_start = false;
                    continue;
                }
            }

            // Lisp: `(head …`.
            if c == b'(' && spec.kind == Kind::Lisp {
                list_head = true;
                i += 1;
                continue;
            }

            // Words.
            if is_word_start(spec, s, i) {
                let end = word_end(spec, s, i, content_end);
                let word = &s[i..end];
                let h =
                    self.word_class(word, s, end, content_end, after_def, list_head, line_start);
                after_def = spec.defs.iter().any(|d| self.eq(d, word));
                list_head = false;
                line_start = false;
                paint(i..end, h);
                i = end;
                continue;
            }

            list_head = false;
            line_start = false;
            i += char_len(c);
        }
        st
    }

    #[allow(clippy::too_many_arguments)]
    fn word_class(
        &self,
        word: &str,
        s: &str,
        end: usize,
        content_end: usize,
        after_def: bool,
        list_head: bool,
        line_start: bool,
    ) -> Highlight {
        let spec = self.spec;
        if spec.kind == Kind::Dockerfile {
            // Instructions only as the first word of a line.
            return if line_start && spec.keywords.iter().any(|k| self.eq(k, word)) {
                Highlight::Keyword
            } else {
                Highlight::Plain
            };
        }
        if spec.literals.iter().any(|k| self.eq(k, word)) {
            return Highlight::Keyword;
        }
        if after_def {
            return Highlight::Function;
        }
        if spec.keywords.iter().any(|k| self.eq(k, word)) {
            return Highlight::Keyword;
        }
        if spec.types.iter().any(|k| self.eq(k, word)) {
            return Highlight::Type;
        }
        if list_head {
            return Highlight::Function;
        }
        let next = s[end..content_end].trim_start_matches([' ', '\t']);
        if spec.kind != Kind::Lisp && next.starts_with('(') {
            return Highlight::Function;
        }
        // Ruby `key:` in a hash or keyword argument.
        if spec.kind == Kind::Ruby
            && s[end..content_end].starts_with(':')
            && !s[end..].starts_with("::")
        {
            return Highlight::Constant;
        }
        if spec.capital_types && word.starts_with(|c: char| c.is_ascii_uppercase()) {
            return Highlight::Type;
        }
        Highlight::Plain
    }

    fn eq(&self, keyword: &str, word: &str) -> bool {
        if self.spec.case_insensitive {
            keyword.eq_ignore_ascii_case(word)
        } else {
            keyword == word
        }
    }
}

fn char_len(first: u8) -> usize {
    match first {
        0x00..=0x7F => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF7 => 4,
        _ => 1,
    }
}

fn is_word_byte(spec: &Spec, c: u8) -> bool {
    c.is_ascii_alphanumeric()
        || c == b'_'
        || c >= 0x80
        || (c.is_ascii() && spec.word_extra.contains(c as char))
}

fn is_word_start(spec: &Spec, s: &str, i: usize) -> bool {
    let Some(c) = s[i.min(s.len())..].chars().next() else {
        return false;
    };
    c.is_alphabetic()
        || c == '_'
        // Fennel words may start with symbols (`->`, `+`), not with `.`/`:`.
        || (spec.kind == Kind::Lisp && c.is_ascii() && "-?!*<>=/+%&^~|$".contains(c))
}

fn word_end(spec: &Spec, s: &str, mut i: usize, limit: usize) -> usize {
    let b = s.as_bytes();
    while i < limit {
        let c = b[i];
        // Ruby `?`/`!` only end a word (`empty?`), they never continue it.
        if spec.kind == Kind::Ruby && matches!(c, b'?' | b'!') {
            if !(i + 1 < limit && b[i + 1] == b'=') {
                i += 1;
            }
            break;
        }
        if is_word_byte(spec, c) {
            i += char_len(c);
        } else {
            break;
        }
    }
    i.min(limit)
}

/// The escape character inside strings closed by `close` (`'` strings in
/// SQL double the quote instead).
fn escape(spec: &Spec, close: &str) -> Option<u8> {
    match spec.kind {
        Kind::Markup => None,
        _ if spec.case_insensitive => None,
        _ if close == "`" && spec.kind == Kind::Code => None,
        _ => Some(b'\\'),
    }
}

/// End (exclusive) of the string closed by `close`, scanning from `from`.
fn find_close(s: &str, mut i: usize, limit: usize, close: &str, esc: Option<u8>) -> Option<usize> {
    let b = s.as_bytes();
    while i < limit {
        if Some(b[i]) == esc {
            i += 2;
            continue;
        }
        if s[i..].starts_with(close) {
            return Some(i + close.len());
        }
        i += char_len(b[i]);
    }
    None
}

/// Lua long bracket opener `[[` / `[==[`: its level.
fn long_open(rest: &str) -> Option<u8> {
    let r = rest.strip_prefix('[')?;
    let level = r.bytes().take_while(|c| *c == b'=').count();
    r[level..].starts_with('[').then_some(level as u8)
}

/// End of a YAML mapping key starting at `i` (`name:` followed by a space
/// or the end of the line; quoted keys too).
fn yaml_key_end(s: &str, i: usize, limit: usize) -> Option<usize> {
    let b = s.as_bytes();
    let mut j = i;
    if matches!(b[i], b'"' | b'\'') {
        let q = b[i];
        j += 1;
        while j < limit && b[j] != q {
            j += 1;
        }
        j = (j + 1).min(limit);
    } else {
        while j < limit && b[j] != b':' && b[j] != b'#' {
            if b[j] == b' ' && j + 1 < limit && b[j + 1] == b'#' {
                return None;
            }
            j += 1;
        }
    }
    let key_end = s[i..j].trim_end().len() + i;
    (j < limit
        && b[j] == b':'
        && (j + 1 == limit || matches!(b[j + 1], b' ' | b'\t' | b'\n' | b'\r'))
        && key_end > i)
        .then_some(key_end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Highlight::*;

    fn lexer(id: &str, text: &str) -> (Lexer, TextBuffer) {
        let _all = crate::edition::all_languages();
        let lang = Language::every()
            .find(|l| l.extra().is_some_and(|e| e.id == id))
            .unwrap();
        let buf = TextBuffer::from_text(text);
        let lx = Lexer::new(lang, &buf).expect("no grammar, so a lexer");
        (lx, buf)
    }

    /// Class of the first byte of `needle` on `line`.
    fn class(id: &str, text: &str, line: usize, needle: &str) -> Highlight {
        let (lx, buf) = lexer(id, text);
        let hl = lx.highlight_lines(&buf, line..line + 1);
        let l = buf.rope().line(line).to_string();
        hl[0][l.find(needle).unwrap()]
    }

    #[test]
    fn ruby_basics() {
        let src = "# frozen_string_literal: true\n\nrequire_relative \"lib/app\"\n\nputs App.greeting(\"x\")\ndef hi(name) = @name\n";
        assert_eq!(class("ruby", src, 0, "frozen"), Comment);
        assert_eq!(class("ruby", src, 2, "require"), Keyword);
        assert_eq!(class("ruby", src, 2, "\"lib"), String);
        assert_eq!(class("ruby", src, 4, "App"), Type);
        assert_eq!(class("ruby", src, 4, "greeting"), Function);
        assert_eq!(class("ruby", src, 5, "hi"), Function);
        assert_eq!(class("ruby", src, 5, "@name"), Annotation);
        assert_eq!(class("ruby", "x = :sym\n", 0, ":sym"), Constant);
        assert_eq!(class("ruby", "\"#{a}\" # c\n", 0, "# c"), Comment);
        assert_eq!(class("ruby", "\"#{a}\" # c\n", 0, "#{"), String);
    }

    #[test]
    fn multi_line_states() {
        let src = "=begin\nnot code\n=end\nx = 1\n";
        assert_eq!(class("ruby", src, 1, "not"), Comment);
        assert_eq!(class("ruby", src, 3, "1"), Number);
        let lua = "--[[ a\nb ]] local x = [[s\nt]] y\n";
        assert_eq!(class("lua", lua, 1, "b"), Comment);
        assert_eq!(class("lua", lua, 1, "local"), Keyword);
        assert_eq!(class("lua", lua, 2, "t"), String);
        assert_eq!(class("lua", lua, 2, "y"), Plain);
        let swift = "/* a /* b */ c */ let\n";
        assert_eq!(class("swift", swift, 0, "c"), Comment);
        assert_eq!(class("swift", swift, 0, "let"), Keyword);
    }

    #[test]
    fn edits_rescan_from_the_changed_line() {
        let (mut lx, mut buf) = lexer("ruby", "a\nb\nc\n");
        assert_eq!(lx.highlight_lines(&buf, 2..3)[0][0], Plain);
        buf.insert(0, "=begin\n");
        lx.rescan(buf.rope(), 0);
        assert_eq!(lx.highlight_lines(&buf, 3..4)[0][0], Comment);
    }

    #[test]
    fn other_editions() {
        assert_eq!(class("yaml", "name: x # c\n", 0, "name"), Keyword);
        assert_eq!(class("yaml", "name: x # c\n", 0, "# c"), Comment);
        assert_eq!(class("yaml", "on: true\n", 0, "true"), Keyword);
        assert_eq!(
            class("sql", "SELECT id FROM t -- c\n", 0, "SELECT"),
            Keyword
        );
        assert_eq!(class("sql", "select 'it''s'\n", 0, "'it"), String);
        assert_eq!(
            class(
                "dockerfile",
                "FROM alpine AS b\nRUN echo from $HOME\n",
                1,
                "from"
            ),
            Plain
        );
        assert_eq!(class("dockerfile", "RUN echo $HOME\n", 0, "RUN"), Keyword);
        assert_eq!(
            class("dockerfile", "RUN echo $HOME\n", 0, "$HOME"),
            Constant
        );
        assert_eq!(
            class("xml", "<a href=\"x\">t &amp;</a>\n", 0, "<a"),
            Keyword
        );
        assert_eq!(
            class("xml", "<a href=\"x\">t &amp;</a>\n", 0, "href"),
            Annotation
        );
        assert_eq!(
            class("xml", "<a href=\"x\">t &amp;</a>\n", 0, "\"x"),
            String
        );
        assert_eq!(class("xml", "<a>don't</a>\n", 0, "'t"), Plain);
        assert_eq!(
            class("csharp", "public class Foo { int x; }\n", 0, "class"),
            Keyword
        );
        assert_eq!(
            class("csharp", "public class Foo { int x; }\n", 0, "int"),
            Type
        );
        assert_eq!(
            class("fsharp", "let f (x: 'a) = (* c *) x\n", 0, "f "),
            Function
        );
        assert_eq!(
            class("fsharp", "let f (x: 'a) = (* c *) x\n", 0, "c *"),
            Comment
        );
        assert_eq!(
            class("dart", "@override\nvoid main() => print('hi');\n", 0, "@"),
            Annotation
        );
        assert_eq!(
            class("terraform", "resource \"a\" \"b\" {}\n", 0, "resource"),
            Keyword
        );
        assert_eq!(
            class("fennel", "(fn greet [name] (print :hi))\n", 0, "fn"),
            Keyword
        );
        assert_eq!(
            class("fennel", "(fn greet [name] (print :hi))\n", 0, "greet"),
            Function
        );
        assert_eq!(
            class("fennel", "(fn greet [name] (print :hi))\n", 0, "print"),
            Function
        );
        assert_eq!(
            class("fennel", "(fn greet [name] (print :hi))\n", 0, ":hi"),
            Constant
        );
    }

    #[test]
    fn languages_with_a_grammar_keep_tree_sitter() {
        let _all = crate::edition::all_languages();
        let buf = TextBuffer::from_text("fn main() {}\n");
        if has_grammar(Language::Rust) {
            assert!(Lexer::new(Language::Rust, &buf).is_none());
        }
        assert!(Lexer::new(Language::PlainText, &buf).is_none());
    }

    #[test]
    fn long_files_scan_quickly() {
        let line = "  def greet(name) = \"hi #{name}\" # comment\n";
        let (mut lx, buf) = lexer("ruby", &line.repeat(20_000));
        let t = std::time::Instant::now();
        lx.rescan(buf.rope(), 0);
        let hl = lx.highlight_lines(&buf, 19_950..20_000);
        assert_eq!(hl.len(), 50);
        // Generous: debug builds are slow; release is ~10x faster.
        assert!(t.elapsed().as_millis() < 2_000, "{:?}", t.elapsed());
    }
}
