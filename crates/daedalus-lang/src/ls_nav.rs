//! Navigation for `daedalus-ls`: declarations from the tree-sitter
//! outline, whole-word occurrences, and the project's source files.
//!
//! Everything is local and read-only: files are read from the workspace
//! folder the client opened, never followed through symlinks, with limits
//! on depth, count and size so a huge or hostile tree cannot stall the
//! server.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use crate::Language;
use crate::buffer::TextBuffer;
use crate::intellisense;
use crate::outline::{self, MemberKind};
use crate::syntax::Syntax;

/// Files read per language family at most.
const MAX_FILES: usize = 4000;
/// Larger files are skipped (generated or minified code).
const MAX_FILE: u64 = 1 << 20;
const MAX_DEPTH: usize = 16;
/// Folders that hold dependencies or build output, not the user's code.
const SKIP_DIRS: [&str; 10] = [
    "node_modules",
    "target",
    "build",
    "dist",
    "out",
    "bin",
    "obj",
    "vendor",
    "__pycache__",
    "venv",
];

/// A declaration: a class, function or field from the outline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decl {
    pub name: String,
    pub kind: MemberKind,
    pub detail: String,
    pub line: usize,
    /// UTF-16 column of the name on its line.
    pub col: usize,
}

/// Declarations in `text`.
pub fn decls(language: Language, text: &str) -> Vec<Decl> {
    let mut buffer = TextBuffer::from_text(text);
    let Some(syntax) = Syntax::new(language, &mut buffer) else {
        return Vec::new();
    };
    let lines: Vec<&str> = text.lines().collect();
    outline::members(language, &syntax, buffer.rope())
        .into_iter()
        .map(|mut m| {
            // PHP properties are declared as `$name` but used as `->name`.
            if let Some(bare) = m.name.strip_prefix('$') {
                m.name = bare.to_owned();
            }
            let line_text = lines.get(m.line).copied().unwrap_or("");
            let col = find_word(line_text, &m.name).map_or(0, |b| utf16_len(&line_text[..b]));
            Decl {
                name: m.name,
                kind: m.kind,
                detail: m.detail,
                line: m.line,
                col,
            }
        })
        .collect()
}

/// Syntax errors from the parser, as (line, UTF-16 start, end, message);
/// at most `limit`, outermost first.
pub fn syntax_errors(
    language: Language,
    text: &str,
    limit: usize,
) -> Vec<(usize, usize, usize, String)> {
    let mut buffer = TextBuffer::from_text(text);
    let Some(syntax) = Syntax::new(language, &mut buffer) else {
        return Vec::new();
    };
    let Some(tree) = syntax.tree() else {
        return Vec::new();
    };
    let lines: Vec<&str> = text.lines().collect();
    let col = |row: usize, byte: usize| {
        let l = lines.get(row).copied().unwrap_or("");
        let b = byte.min(l.len());
        let b = (0..=b).rev().find(|i| l.is_char_boundary(*i)).unwrap_or(0);
        utf16_len(&l[..b])
    };
    let mut out = Vec::new();
    let mut cursor = tree.walk();
    'walk: loop {
        let node = cursor.node();
        let mut descend = node.has_error();
        if node.is_error() || node.is_missing() {
            let s = node.start_position();
            let e = node.end_position();
            let end = if e.row == s.row {
                col(e.row, e.column).max(col(s.row, s.column) + 1)
            } else {
                col(s.row, usize::MAX)
            };
            let message = if node.is_missing() {
                format!("Missing {}", node.kind())
            } else {
                "Syntax error".to_owned()
            };
            out.push((s.row, col(s.row, s.column), end, message));
            if out.len() >= limit {
                break;
            }
            // Report the outermost error only.
            descend = false;
        }
        if descend && cursor.goto_first_child() {
            continue;
        }
        loop {
            if cursor.goto_next_sibling() {
                continue 'walk;
            }
            if !cursor.goto_parent() {
                break 'walk;
            }
        }
    }
    out
}

/// The identifier under (`line`, UTF-16 `character`): its text and its
/// UTF-16 start and end columns.
pub fn word_at(text: &str, line: usize, character: usize) -> Option<(String, usize, usize)> {
    let l = text.lines().nth(line)?;
    let mut units = 0;
    let mut at = l.len();
    for (i, c) in l.char_indices() {
        if units >= character {
            at = i;
            break;
        }
        units += c.len_utf16();
    }
    let is = intellisense::is_ident_char;
    let start = l[..at]
        .char_indices()
        .rev()
        .take_while(|(_, c)| is(*c))
        .last()
        .map_or(at, |(i, _)| i);
    let end = l[at..]
        .char_indices()
        .find(|(_, c)| !is(*c))
        .map_or(l.len(), |(i, _)| at + i);
    if start == end {
        return None;
    }
    let word = &l[start..end];
    if word.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    Some((
        word.to_owned(),
        utf16_len(&l[..start]),
        utf16_len(&l[..end]),
    ))
}

/// Every whole-word `word` in `text` as (line, UTF-16 start, end).
pub fn occurrences(text: &str, word: &str, limit: usize) -> Vec<(usize, usize, usize)> {
    let mut out = Vec::new();
    if word.is_empty() {
        return out;
    }
    let w16 = utf16_len(word);
    for (n, line) in text.lines().enumerate() {
        let mut from = 0;
        while let Some(i) = line[from..].find(word).map(|i| i + from) {
            let before = line[..i].chars().next_back();
            let after = line[i + word.len()..].chars().next();
            if !before.is_some_and(intellisense::is_ident_char)
                && !after.is_some_and(intellisense::is_ident_char)
            {
                let s = utf16_len(&line[..i]);
                out.push((n, s, s + w16));
                if out.len() >= limit {
                    return out;
                }
            }
            from = i + word.len();
        }
    }
    out
}

/// Languages where a name is plain text, not code (no scopes, strings
/// or comments to skip): whole-word matching is right there.
fn is_text_like(language: Language) -> bool {
    matches!(
        language.display_name(),
        "Markdown"
            | "TOML"
            | "JSON"
            | "YAML"
            | "XML"
            | "Plain text"
            | "HTML"
            | "CSS"
            | "SCSS"
            | "Less"
    )
}

/// Whether `node` is (inside) a string or a comment, stopping at an
/// interpolation (`${x}`, `#{x}`, `{x}` in f-strings), which is code.
fn in_string_or_comment(node: tree_sitter::Node<'_>) -> bool {
    let mut n = Some(node);
    while let Some(x) = n {
        let k = x.kind();
        if k.contains("interpolation") || k.contains("substitution") {
            return false;
        }
        if k.contains("comment")
            || k.contains("string")
            || k.contains("heredoc")
            || k == "char_literal"
        {
            return true;
        }
        n = x.parent();
    }
    false
}

/// UTF-16 column of a tree-sitter (row, byte column) point.
fn point_col(lines: &[&str], p: tree_sitter::Point) -> usize {
    let l = lines.get(p.row).copied().unwrap_or("");
    let b = p.column.min(l.len());
    let b = (0..=b).rev().find(|i| l.is_char_boundary(*i)).unwrap_or(0);
    utf16_len(&l[..b])
}

/// Byte offset of (`line`, UTF-16 `character`) in `text`.
fn byte_at(text: &str, line: usize, character: usize) -> Option<usize> {
    let mut offset = 0;
    for (n, l) in text.split_inclusive('\n').enumerate() {
        if n == line {
            let mut units = 0;
            for (i, c) in l.char_indices() {
                if units >= character || c == '\n' || c == '\r' {
                    return Some(offset + i);
                }
                units += c.len_utf16();
            }
            return Some(offset + l.len());
        }
        offset += l.len();
    }
    None
}

/// Uses of `word` that are code, not text inside a string or comment, as
/// (line, UTF-16 start, end); only inside `within` (a byte range) when
/// given. Without a grammar, every whole-word match.
pub fn code_occurrences(
    language: Language,
    text: &str,
    word: &str,
    limit: usize,
    within: Option<std::ops::Range<usize>>,
) -> Vec<(usize, usize, usize)> {
    let mut buffer = TextBuffer::from_text(text);
    let tree = if is_text_like(language) {
        None
    } else {
        Syntax::new(language, &mut buffer).and_then(|s| s.tree().cloned())
    };
    let Some(tree) = tree else {
        let all = occurrences(text, word, limit);
        return match within {
            None => all,
            Some(r) => {
                // Lines fully decide here: map the range to lines.
                let first = text[..r.start.min(text.len())].matches('\n').count();
                let last = text[..r.end.min(text.len())].matches('\n').count();
                all.into_iter()
                    .filter(|(l, ..)| (first..=last).contains(l))
                    .collect()
            }
        };
    };
    let lines: Vec<&str> = text.lines().collect();
    let local = within.is_some();
    let range = within.unwrap_or(0..text.len());
    let mut out = Vec::new();
    let mut cursor = tree.walk();
    'walk: loop {
        let node = cursor.node();
        let overlaps = node.end_byte() > range.start && node.start_byte() < range.end;
        let atom = is_atom(node)
            && text.get(node.start_byte()..node.end_byte()) == Some(word)
            && !(local && is_member_name(node));
        if overlaps && (node.child_count() == 0 || atom) {
            if atom && !in_string_or_comment(node) {
                let s = node.start_position();
                let e = node.end_position();
                out.push((s.row, point_col(&lines, s), point_col(&lines, e)));
                if out.len() >= limit {
                    break;
                }
            }
        } else if overlaps && !in_skippable(node) && cursor.goto_first_child() {
            continue;
        }
        loop {
            if cursor.goto_next_sibling() {
                continue 'walk;
            }
            if !cursor.goto_parent() {
                break 'walk;
            }
        }
    }
    out
}

/// `node` names a member after a `.` / `->` (`self.total`, `p->x`):
/// never the local variable of the same name.
fn is_member_name(node: tree_sitter::Node<'_>) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    let k = parent.kind();
    let access = k.contains("attribute")
        || k.contains("member")
        || k.contains("field_expression")
        || k.contains("field_access")
        || k.contains("selector")
        || k.contains("navigation")
        || k.contains("property_access");
    access && parent.child(0).is_some_and(|first| first.id() != node.id())
}

/// A name as one unit: a leaf, or PHP's `$name` (`$` plus a name).
fn is_atom(node: tree_sitter::Node<'_>) -> bool {
    node.child_count() == 0 || node.kind() == "variable_name"
}

/// Comments are leaves or hold no code: no need to walk into them.
fn in_skippable(node: tree_sitter::Node<'_>) -> bool {
    node.kind().contains("comment")
}

/// A function-like node: a scope for its parameters and locals.
fn is_function(kind: &str) -> bool {
    let k = kind;
    (k.contains("function")
        || k.contains("method")
        || k.contains("lambda")
        || k.contains("closure")
        || k.contains("constructor")
        || k == "func_literal"
        || k == "block_argument"
        || k == "do_block")
        && !k.contains("call")
        && !k.contains("type")
        && !k.contains("signature")
        && !k.contains("modifier")
        && !k.contains("reference")
        && !k.contains("invocation")
        && !k.contains("parameter")
        && !k.contains("arguments")
        && !k.ends_with("_name")
}

/// Node kinds that bind a name in the enclosing function.
fn is_binder(kind: &str) -> bool {
    [
        "parameter",
        "let_declaration",
        "variable_declarator",
        "short_var_declaration",
        "var_spec",
        "local_variable_declaration",
        "variable_declaration",
        "assignment",
        "for_statement",
        "for_in_clause",
        "for_in_statement",
        "for_expression",
        "catch",
        "with_item",
        "init_declarator",
        "property_declaration",
        "local_declaration",
        "match_arm",
        "if_let",
        "let_condition",
        "binding",
    ]
    .iter()
    .any(|b| kind.contains(b))
}

/// Whether `leaf` (an identifier) is the name a binder introduces, not
/// a type, a default value or something used on the right-hand side.
fn binds(leaf: tree_sitter::Node<'_>, scope: tree_sitter::Node<'_>) -> bool {
    if !matches!(
        leaf.kind(),
        "identifier" | "simple_identifier" | "name" | "variable_name"
    ) {
        return false;
    }
    let contains = |outer: Option<tree_sitter::Node<'_>>| {
        outer
            .is_some_and(|o| o.start_byte() <= leaf.start_byte() && leaf.end_byte() <= o.end_byte())
    };
    let mut n = leaf.parent();
    for _ in 0..4 {
        let Some(x) = n else { return false };
        if x.id() == scope.id() {
            return false;
        }
        let k = x.kind();
        if is_binder(k) {
            // Assignments and loops bind only their left side.
            if k.contains("assignment") || k.contains("for") || k.contains("with") {
                return contains(x.child_by_field_name("left"))
                    || contains(x.child_by_field_name("pattern"))
                    || contains(x.child_by_field_name("alias"));
            }
            for f in [
                "type",
                "value",
                "default_value",
                "body",
                "right",
                "condition",
            ] {
                if contains(x.child_by_field_name(f)) {
                    return false;
                }
            }
            return true;
        }
        if is_function(k) || k.contains("call") || k.contains("block") || k.contains("body") {
            return false;
        }
        n = x.parent();
    }
    false
}

/// The node spelled like `word`: `n` itself, or the `$name` around it.
fn spelled_node<'t>(
    n: tree_sitter::Node<'t>,
    text: &str,
    word: &str,
) -> Option<tree_sitter::Node<'t>> {
    let mut n = Some(n);
    for _ in 0..3 {
        let x = n?;
        if text.get(x.start_byte()..x.end_byte()) == Some(word) {
            return Some(x);
        }
        n = x.parent();
    }
    None
}

/// When the name at (`line`, UTF-16 `character`) is a parameter or local
/// of an enclosing function: that function's byte range, and where the
/// name is first bound (line, UTF-16 column).
pub fn local_scope(
    language: Language,
    text: &str,
    line: usize,
    character: usize,
) -> Option<(std::ops::Range<usize>, (usize, usize))> {
    if is_text_like(language) {
        return None;
    }
    let (word, ..) = word_at(text, line, character)?;
    let at = byte_at(text, line, character)?;
    let mut buffer = TextBuffer::from_text(text);
    let syntax = Syntax::new(language, &mut buffer)?;
    let tree = syntax.tree()?;
    let lines: Vec<&str> = text.lines().collect();
    let root = tree.root_node();
    let leaf = root
        .descendant_for_byte_range(at, at)
        .and_then(|n| spelled_node(n, text, &word))
        .or_else(|| {
            let b = at.saturating_sub(1);
            root.descendant_for_byte_range(b, b)
                .and_then(|n| spelled_node(n, text, &word))
        })?;
    let mut f = leaf.parent();
    while let Some(scope) = f {
        if is_function(scope.kind()) {
            // The first binding of the name inside this function.
            let mut cursor = scope.walk();
            let mut found = None;
            'walk: loop {
                let n = cursor.node();
                let spelled = text.get(n.start_byte()..n.end_byte()) == Some(word.as_str());
                if is_atom(n) && spelled && binds(n, scope) {
                    found = Some(n);
                    break;
                }
                if !is_atom(n) && cursor.goto_first_child() {
                    continue;
                }
                loop {
                    if cursor.node().id() == scope.id() {
                        break 'walk;
                    }
                    if cursor.goto_next_sibling() {
                        continue 'walk;
                    }
                    if !cursor.goto_parent() {
                        break 'walk;
                    }
                }
            }
            if let Some(b) = found {
                let p = b.start_position();
                return Some((
                    scope.start_byte()..scope.end_byte(),
                    (p.row, point_col(&lines, p)),
                ));
            }
        }
        f = scope.parent();
    }
    None
}

/// The documentation written just above the declaration on `line`:
/// `///`, `//`, `#`, `--` comment lines or a `/** … */` block (markers
/// stripped), skipping attributes and decorators in between; else a
/// Python docstring on the lines below.
pub fn doc_comment(text: &str, line: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = line;
    let mut in_block = false;
    while i > 0 {
        i -= 1;
        let t = lines.get(i).map_or("", |l| l.trim());
        if !in_block && (t.starts_with("#[") || t.starts_with('@')) {
            continue;
        }
        if !in_block && t.ends_with("*/") {
            in_block = true;
        }
        let body = if in_block {
            let b = t
                .trim_start_matches("/**")
                .trim_start_matches("/*")
                .trim_end_matches("*/")
                .trim_start_matches('*')
                .trim()
                .to_owned();
            if t.starts_with("/*") {
                out.push(b);
                break;
            }
            b
        } else if let Some(r) = ["///", "//!", "//", "--", "#"]
            .iter()
            .find_map(|m| t.strip_prefix(m))
        {
            r.trim().to_owned()
        } else {
            break;
        };
        out.push(body);
        if out.len() > 40 {
            break;
        }
    }
    out.reverse();
    while out.first().is_some_and(|l| l.is_empty()) {
        out.remove(0);
    }
    if out.is_empty() {
        return docstring(&lines, line);
    }
    out.join("\n").trim().to_owned()
}

/// Python: a docstring as the first statement of the body below `line`.
fn docstring(lines: &[&str], line: usize) -> String {
    let mut j = line + 1;
    while lines.get(j).is_some_and(|l| l.trim().is_empty()) {
        j += 1;
    }
    let first = lines.get(j).map_or("", |l| l.trim());
    for q in ["\"\"\"", "'''"] {
        let Some(rest) = first.strip_prefix(q) else {
            continue;
        };
        if let Some(one) = rest.strip_suffix(q) {
            return one.trim().to_owned();
        }
        let mut doc = vec![rest.trim().to_owned()];
        for l in lines.iter().skip(j + 1).take(40) {
            let t = l.trim();
            if let Some(end) = t.strip_suffix(q) {
                doc.push(end.trim().to_owned());
                break;
            }
            doc.push(t.to_owned());
        }
        return doc.join("\n").trim().to_owned();
    }
    String::new()
}

/// The call the caret at (`line`, UTF-16 `character`) is inside: the
/// called name, the index of the argument the caret is in, and whether it
/// is a method call (`x.name(` or `x->name(`). Looks back at most 4 KB;
/// strings and comments are not skipped.
pub fn call_at(text: &str, line: usize, character: usize) -> Option<(String, usize, bool)> {
    let mut offset = 0;
    for (n, l) in text.split_inclusive('\n').enumerate() {
        if n == line {
            let mut units = 0;
            let mut at = l.trim_end_matches(['\n', '\r']).len();
            for (i, c) in l.char_indices() {
                if units >= character || c == '\n' {
                    at = i;
                    break;
                }
                units += c.len_utf16();
            }
            offset += at;
            break;
        }
        offset += l.len();
    }
    let before = &text[..offset.min(text.len())];
    let mut depth = 0usize;
    let mut commas = 0usize;
    let mut open = None;
    for (i, c) in before.char_indices().rev().take(4096) {
        match c {
            ')' | ']' | '}' => depth += 1,
            '(' | '[' | '{' if depth > 0 => depth -= 1,
            '(' => {
                open = Some(i);
                break;
            }
            // Inside a list literal that is itself an argument.
            '[' => commas = 0,
            '{' | ';' => return None,
            ',' if depth == 0 => commas += 1,
            _ => {}
        }
    }
    let head = before[..open?].trim_end();
    let name_start = head
        .char_indices()
        .rev()
        .take_while(|(_, c)| intellisense::is_ident_char(*c))
        .last()
        .map(|(i, _)| i)?;
    let name = &head[name_start..];
    if name.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let lead = head[..name_start].trim_end();
    let method = lead.ends_with('.') || lead.ends_with("->");
    Some((name.to_owned(), commas, method))
}

/// The parameters inside the first parentheses of a signature such as
/// `unwind(rooms: &[Room], depth: usize)`, as UTF-16 ranges of `label`.
pub fn param_ranges(label: &str) -> Vec<(usize, usize)> {
    let Some(open) = label.find('(') else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = open + 1;
    let mut prev = '(';
    let push = |s: usize, e: usize, out: &mut Vec<(usize, usize)>| {
        let part = &label[s..e];
        let lead = part.len() - part.trim_start().len();
        let p = part.trim();
        if !p.is_empty() {
            let s16 = utf16_len(&label[..s + lead]);
            out.push((s16, s16 + utf16_len(p)));
        }
    };
    for (i, c) in label[open + 1..]
        .char_indices()
        .map(|(i, c)| (i + open + 1, c))
    {
        match c {
            '(' | '[' | '{' | '<' => depth += 1,
            '>' if prev == '-' || prev == '=' => {}
            ')' | ']' | '}' | '>' if depth > 0 => depth -= 1,
            ')' => {
                push(start, i, &mut out);
                return out;
            }
            ',' if depth == 0 => {
                push(start, i, &mut out);
                start = i + 1;
            }
            _ => {}
        }
        prev = c;
    }
    // Cut off (the outline shortens long headers): keep what is there.
    push(start, label.len(), &mut out);
    out
}

/// `word` in `line` as a whole word: its byte offset.
pub fn find_word(line: &str, word: &str) -> Option<usize> {
    line.match_indices(word).map(|(i, _)| i).find(|&i| {
        let before = line[..i].chars().next_back();
        let after = line[i + word.len()..].chars().next();
        !before.is_some_and(intellisense::is_ident_char)
            && !after.is_some_and(intellisense::is_ident_char)
    })
}

pub fn utf16_len(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

/// Whether `name` can replace an identifier of `language`.
pub fn valid_identifier(language: Language, name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| intellisense::is_ident_char(c) && !c.is_ascii_digit())
        && chars.all(intellisense::is_ident_char)
        && !intellisense::keywords(language).contains(&name)
}

struct Cached {
    mtime: Option<SystemTime>,
    text: Arc<String>,
    decls: Arc<Vec<Decl>>,
}

/// One project file as navigation sees it.
pub struct SourceFile {
    pub path: PathBuf,
    pub language: Language,
    pub text: Arc<String>,
    pub decls: Arc<Vec<Decl>>,
}

/// The workspace folder's source files, cached by modification time.
#[derive(Default)]
pub struct Workspace {
    root: Option<PathBuf>,
    cache: HashMap<PathBuf, Cached>,
}

impl Workspace {
    pub fn set_root(&mut self, root: Option<PathBuf>) {
        // Only a real folder; `/` would mean the whole disk.
        self.root = root.filter(|r| r.is_dir() && r.parent().is_some());
        self.cache.clear();
    }

    /// Source files of `family` (this edition's languages only).
    pub fn files(&mut self, family: Language) -> Vec<SourceFile> {
        let paths = self.scan(family);
        self.cache.retain(|p, _| paths.contains(p));
        let mut out = Vec::new();
        for path in paths {
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if !meta.is_file() || meta.len() > MAX_FILE {
                continue;
            }
            let mtime = meta.modified().ok();
            let language = Language::from_path(&path);
            let fresh = self
                .cache
                .get(&path)
                .is_some_and(|c| c.mtime.is_some() && c.mtime == mtime);
            if !fresh {
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                let d = decls(language, &text);
                self.cache.insert(
                    path.clone(),
                    Cached {
                        mtime,
                        text: Arc::new(text),
                        decls: Arc::new(d),
                    },
                );
            }
            if let Some(c) = self.cache.get(&path) {
                out.push(SourceFile {
                    path,
                    language,
                    text: c.text.clone(),
                    decls: c.decls.clone(),
                });
            }
        }
        out
    }

    fn scan(&self, family: Language) -> Vec<PathBuf> {
        let Some(root) = &self.root else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut stack = vec![(root.clone(), 0usize)];
        while let Some((dir, depth)) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            let mut entries: Vec<_> = rd.flatten().collect();
            entries.sort_by_key(|e| e.file_name());
            for e in entries {
                let name = e.file_name();
                let name = name.to_string_lossy();
                if name.starts_with('.') || SKIP_DIRS.contains(&name.as_ref()) {
                    continue;
                }
                // Never through a symlink: it could point outside the project.
                let Ok(ft) = e.file_type() else {
                    continue;
                };
                let path = e.path();
                if ft.is_dir() {
                    if depth < MAX_DEPTH {
                        stack.push((path, depth + 1));
                    }
                } else if ft.is_file() && same_family(&path, family) {
                    out.push(path);
                    if out.len() >= MAX_FILES {
                        return out;
                    }
                }
            }
        }
        out
    }
}

fn same_family(path: &Path, family: Language) -> bool {
    let l = Language::from_path(path);
    l != Language::PlainText && l.server_family() == family && crate::edition::allows(l)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_and_occurrences() {
        let text = "let maze = Maze::new();\nmaze.solve(mazes);\n";
        assert_eq!(word_at(text, 0, 6), Some(("maze".into(), 4, 8)));
        assert_eq!(
            word_at(text, 0, 8),
            Some(("maze".into(), 4, 8)),
            "at the end"
        );
        assert_eq!(word_at(text, 0, 3), Some(("let".into(), 0, 3)));
        assert_eq!(word_at(text, 0, 9), None, "on a space");
        assert_eq!(occurrences(text, "maze", 10), vec![(0, 4, 8), (1, 0, 4)]);
        assert_eq!(occurrences("é maze", "maze", 10), vec![(0, 2, 6)], "UTF-16");
    }

    #[test]
    fn identifiers_for_rename() {
        assert!(valid_identifier(Language::Rust, "carve_path"));
        assert!(!valid_identifier(Language::Rust, "fn"));
        assert!(!valid_identifier(Language::Rust, "2d"));
        assert!(!valid_identifier(Language::Rust, "a b"));
        assert!(!valid_identifier(Language::Rust, ""));
    }

    #[test]
    fn syntax_errors_are_found_once() {
        // Whichever grammars this edition compiles in.
        let cases = [
            (Language::Rust, "fn main( {\n}\n", "fn main() {}\n"),
            (
                Language::Java,
                "class A { void f( }\n",
                "class A { void f() {} }\n",
            ),
            (
                Language::Python,
                "def f(:\n    pass\n",
                "def f():\n    pass\n",
            ),
            (
                Language::Go,
                "package m\nfunc f( {\n}\n",
                "package m\nfunc f() {}\n",
            ),
            (Language::Cpp, "int main( {\n}\n", "int main() {}\n"),
            (
                Language::TypeScript,
                "function f( {\n}\n",
                "function f() {}\n",
            ),
        ];
        for (lang, bad, good) in cases {
            if !crate::syntax::has_grammar(lang) {
                continue;
            }
            let errs = syntax_errors(lang, bad, 10);
            assert!(!errs.is_empty(), "{lang:?}");
            assert!(syntax_errors(lang, good, 10).is_empty(), "{lang:?}");
        }
    }

    #[test]
    fn workspace_skips_dependencies_symlinks_and_other_languages() {
        let root = std::env::temp_dir().join(format!("daedalus-nav-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join("node_modules/x")).unwrap();
        std::fs::write(root.join("src/a.rs"), "struct Maze;\n").unwrap();
        std::fs::write(root.join("node_modules/x/b.rs"), "struct Dep;\n").unwrap();
        std::fs::write(root.join("src/c.py"), "class P: pass\n").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc", root.join("src/link")).unwrap();
        let mut ws = Workspace::default();
        ws.set_root(Some(root.clone()));
        let files = ws.files(Language::Rust);
        let names: Vec<String> = files
            .iter()
            .map(|f| f.path.strip_prefix(&root).unwrap().display().to_string())
            .collect();
        assert_eq!(names, vec!["src/a.rs"]);
        let mut ws2 = Workspace::default();
        ws2.set_root(Some(PathBuf::from("/")));
        assert!(ws2.files(Language::Rust).is_empty(), "never the whole disk");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn calls_and_parameters() {
        let t = "let x = walk(maze, [1, 2], depth";
        assert_eq!(call_at(t, 0, t.len()), Some(("walk".into(), 2, false)));
        let t = "  maze.carve(";
        assert_eq!(call_at(t, 0, t.len()), Some(("carve".into(), 0, true)));
        // Nested call closed before the caret: still the outer one.
        let t = "a\nf(g(1, 2), ";
        assert_eq!(call_at(t, 1, 12), Some(("f".into(), 1, false)));
        assert_eq!(call_at("{ x, y", 0, 6), None);
        assert_eq!(call_at("(a, b", 0, 5), None);

        let label = "walk(maze: &Maze, path: Vec<(u8, u8)>, f: impl Fn(u8) -> u8)";
        let r = param_ranges(label);
        let units: Vec<u16> = label.encode_utf16().collect();
        let parts: Vec<String> = r
            .iter()
            .map(|&(s, e)| String::from_utf16_lossy(&units[s..e]))
            .collect();
        assert_eq!(
            parts,
            ["maze: &Maze", "path: Vec<(u8, u8)>", "f: impl Fn(u8) -> u8"]
        );
        assert!(param_ranges("carve()").is_empty());
        assert_eq!(param_ranges("cut(a, b…").len(), 2);
    }

    #[test]
    fn code_only_uses_and_local_scopes() {
        if !crate::syntax::has_grammar(Language::Rust) {
            return;
        }
        let t = "fn f() {\n    let maze = 1; // maze\n    let s = \"maze\";\n    maze\n}\n";
        let hits = code_occurrences(Language::Rust, t, "maze", 100, None);
        assert_eq!(hits, vec![(1, 8, 12), (3, 4, 8)]);

        let t = "fn a(x: i32) -> i32 {\n    x + 1\n}\nfn b() {\n    let x = 2;\n    x\n}\n";
        // `x` in `b` is b's own local: its range is b only.
        let (range, decl) = local_scope(Language::Rust, t, 5, 4).expect("local");
        assert_eq!(decl, (4, 8));
        let in_b = code_occurrences(Language::Rust, t, "x", 100, Some(range));
        assert_eq!(in_b, vec![(4, 8, 9), (5, 4, 5)]);
        // A parameter is local to its function too.
        let (range, decl) = local_scope(Language::Rust, t, 1, 4).expect("parameter");
        assert_eq!(decl, (0, 5));
        assert_eq!(
            code_occurrences(Language::Rust, t, "x", 100, Some(range)).len(),
            2
        );
        // A type in a parameter list is not a local; a function name neither.
        let t = "struct Maze;\nfn c(m: Maze) -> Maze { m }\n";
        assert!(local_scope(Language::Rust, t, 1, 9).is_none());
        assert!(local_scope(Language::Rust, t, 1, 3).is_none());
    }

    #[test]
    fn doc_comments_above_and_docstrings_below() {
        let t = "/// Carve the rooms.\n/// Returns how many.\n#[inline]\npub fn carve() {}\n";
        assert_eq!(doc_comment(t, 3), "Carve the rooms.\nReturns how many.");
        let t = "/**\n * A maze.\n */\nclass Maze {}\n";
        assert_eq!(doc_comment(t, 3), "A maze.");
        let t = "def carve(n):\n    \"\"\"Carve n rooms.\"\"\"\n    pass\n";
        assert_eq!(doc_comment(t, 0), "Carve n rooms.");
        assert_eq!(doc_comment("x = 1\nfn f() {}\n", 1), "");
    }

    #[test]
    fn locals_in_every_language_with_a_grammar() {
        let _all = crate::edition::all_languages();
        // (language, text, caret line, column, where the local is bound)
        type Case<'a> = (Language, &'a str, usize, usize, (usize, usize));
        let cases: &[Case<'_>] = &[
            (
                Language::Python,
                "def f(n):\n    total = n + 1\n    return total\n",
                2,
                12,
                (1, 4),
            ),
            (Language::Python, "def f(n):\n    return n\n", 1, 11, (0, 6)),
            (
                Language::Python,
                "def f(self):\n    total = 1\n    self.total = total\n",
                2,
                17,
                (1, 4),
            ),
            (
                Language::Go,
                "package m\nfunc f(n int) int {\n\ttotal := n + 1\n\treturn total\n}\n",
                3,
                8,
                (2, 1),
            ),
            (
                Language::Java,
                "class A {\n  int f(int n) {\n    int total = n + 1;\n    return total;\n  }\n}\n",
                3,
                11,
                (2, 8),
            ),
            (
                Language::JavaScript,
                "function f(n) {\n  const total = n + 1;\n  return total;\n}\n",
                2,
                9,
                (1, 8),
            ),
            (
                Language::TypeScript,
                "function f(n: number) {\n  let total = n + 1;\n  return total;\n}\n",
                2,
                9,
                (1, 6),
            ),
            (
                Language::C,
                "int f(int n) {\n  int total = n + 1;\n  return total;\n}\n",
                2,
                9,
                (1, 6),
            ),
            (
                Language::Cpp,
                "int f(int n) {\n  auto total = n + 1;\n  return total;\n}\n",
                2,
                9,
                (1, 7),
            ),
            (
                Language::Kotlin,
                "fun f(n: Int): Int {\n    val total = n + 1\n    return total\n}\n",
                2,
                11,
                (1, 8),
            ),
            (
                Language::from_path(std::path::Path::new("a.php")),
                "<?php\nfunction f($n) {\n  $total = $n + 1;\n  return $total;\n}\n",
                3,
                10,
                (2, 2),
            ),
        ];
        for (lang, text, line, col, want) in cases {
            if !crate::syntax::has_grammar(*lang) {
                continue;
            }
            let got = local_scope(*lang, text, *line, *col).map(|(_, d)| d);
            assert_eq!(got, Some(*want), "{lang:?}: {text}");
            // `self.total` is a field: a local rename leaves it alone.
            if text.contains("self.total") {
                let (range, _) = local_scope(*lang, text, *line, *col).unwrap();
                let uses = code_occurrences(*lang, text, "total", 100, Some(range));
                assert_eq!(uses, vec![(1, 4, 9), (2, 17, 22)], "{lang:?}");
            }
            // A use in a string is never a use.
            let (word, ..) = word_at(text, *line, *col).unwrap();
            let quoted = format!("{text}\nx = \"{word}\"\n");
            let all = code_occurrences(*lang, &quoted, &word, 100, None);
            assert!(
                all.iter().all(|(l, ..)| *l < text.lines().count()),
                "{lang:?}: {all:?}"
            );
        }
    }
}
