//! File outline for the Structure tool window: classes, functions and
//! fields with nesting depth and a short signature ("carve(seed: Long):
//! Maze", "width: Int"), from the tree-sitter parse of the open file.

use ropey::Rope;
use tree_sitter::Node;

use crate::language::Language;
use crate::syntax::Syntax;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MemberKind {
    Class,
    Function,
    Field,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub name: String,
    pub kind: MemberKind,
    /// Signature or type: "carve(seed: Long): Maze", "width: Int".
    pub detail: String,
    /// Dim suffix for classes: "data class", "struct", "interface".
    pub flavour: String,
    /// Zero-based start line.
    pub line: usize,
    /// Zero-based last line (inclusive).
    pub end_line: usize,
    /// Nesting below the file (0 = top level).
    pub depth: usize,
}

/// The members whose span contains `line`, outermost first (breadcrumbs).
/// `members` is in document order, as [`members`] returns it.
pub fn enclosing(members: &[Member], line: usize) -> Vec<&Member> {
    let mut chain: Vec<&Member> = Vec::new();
    for m in members {
        if m.line <= line && line <= m.end_line {
            chain.retain(|c| c.depth < m.depth);
            chain.push(m);
        }
    }
    chain
}

fn kind_of(lang: Language, kind: &str) -> Option<MemberKind> {
    use Language as L;
    use MemberKind::*;
    Some(match (lang, kind) {
        (
            L::Rust,
            "struct_item" | "enum_item" | "trait_item" | "union_item" | "type_item" | "mod_item",
        ) => Class,
        (L::Rust, "impl_item") => Class,
        (L::Rust, "function_item" | "function_signature_item" | "macro_definition") => Function,
        (L::Rust, "field_declaration" | "enum_variant" | "const_item" | "static_item") => Field,
        (
            L::Kotlin,
            "class_declaration" | "object_declaration" | "companion_object" | "type_alias",
        ) => Class,
        (L::Kotlin, "function_declaration" | "secondary_constructor") => Function,
        (L::Kotlin, "property_declaration" | "class_parameter" | "enum_entry") => Field,
        (
            L::Java,
            "class_declaration"
            | "interface_declaration"
            | "enum_declaration"
            | "record_declaration"
            | "annotation_type_declaration",
        ) => Class,
        (L::Java, "method_declaration" | "constructor_declaration") => Function,
        (L::Java, "field_declaration" | "enum_constant" | "constant_declaration") => Field,
        (L::Python, "class_definition") => Class,
        (L::Python, "function_definition") => Function,
        (
            L::TypeScript | L::JavaScript,
            "class_declaration"
            | "abstract_class_declaration"
            | "interface_declaration"
            | "enum_declaration"
            | "type_alias_declaration",
        ) => Class,
        (
            L::TypeScript | L::JavaScript,
            "function_declaration"
            | "generator_function_declaration"
            | "method_definition"
            | "method_signature",
        ) => Function,
        (
            L::TypeScript | L::JavaScript,
            "public_field_definition" | "field_definition" | "property_signature",
        ) => Field,
        (L::Go, "type_spec") => Class,
        (L::Go, "function_declaration" | "method_declaration") => Function,
        (L::Go, "field_declaration") => Field,
        (
            L::C | L::Cpp,
            "struct_specifier"
            | "enum_specifier"
            | "union_specifier"
            | "class_specifier"
            | "namespace_definition",
        ) => Class,
        (L::C | L::Cpp, "function_definition") => Function,
        (L::C | L::Cpp, "field_declaration") => Field,
        (l, k) if crate::syntax::is_php(l) => match k {
            "class_declaration"
            | "interface_declaration"
            | "trait_declaration"
            | "enum_declaration"
            | "namespace_definition" => Class,
            "function_definition" | "method_declaration" => Function,
            "property_element" | "const_element" | "enum_case" => Field,
            _ => return None,
        },
        _ => return None,
    })
}

fn text(rope: &Rope, n: Node<'_>) -> String {
    let r = n.byte_range();
    if r.end > rope.len_bytes() {
        return String::new();
    }
    rope.byte_slice(r).to_string()
}

/// The identifier naming a declaration: the `name` field, the C
/// declarator chain, or the first identifier a few levels down.
fn name_node<'a>(node: Node<'a>) -> Option<Node<'a>> {
    if node.kind() == "impl_item" {
        return node.child_by_field_name("type");
    }
    // PHP's `const A = 1;` element names itself with its first child.
    if node.kind() == "const_element" {
        return node.named_child(0);
    }
    if let Some(n) = node.child_by_field_name("name") {
        return Some(n);
    }
    if let Some(mut d) = node.child_by_field_name("declarator") {
        loop {
            match d.kind() {
                "identifier"
                | "field_identifier"
                | "qualified_identifier"
                | "destructor_name"
                | "operator_name" => return Some(d),
                _ => {
                    // Java's variable_declarator names itself; C nests declarators.
                    if let Some(n) = d.child_by_field_name("name") {
                        return Some(n);
                    }
                    match d.child_by_field_name("declarator") {
                        Some(next) => d = next,
                        None => break,
                    }
                }
            }
        }
    }
    // Breadth-first, skipping type positions and bodies.
    let mut queue = std::collections::VecDeque::from([(node, 0)]);
    while let Some((n, depth)) = queue.pop_front() {
        if depth > 0
            && matches!(
                n.kind(),
                "identifier"
                    | "simple_identifier"
                    | "field_identifier"
                    | "property_identifier"
                    | "type_identifier"
            )
        {
            return Some(n);
        }
        if depth >= 3 {
            continue;
        }
        let mut c = n.walk();
        for child in n.named_children(&mut c) {
            if child.kind().contains("type") && child.kind() != "type_identifier"
                || child.kind().ends_with("body")
                || child.kind().contains("block")
            {
                continue;
            }
            queue.push_back((child, depth + 1));
        }
    }
    None
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Cut a header at its body: the first `{`, `=` or `:` (Python) outside
/// brackets, or a `;` / `,` ending a field.
fn header_end(s: &str, python: bool) -> &str {
    let mut depth = 0i32;
    let mut angle = 0i32;
    for (i, c) in s.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            '<' => angle += 1,
            '>' if angle > 0 && !s[..i].ends_with('-') => angle -= 1,
            '{' | ';' if depth == 0 => return &s[..i],
            '=' if depth == 0 && angle == 0 && !s[i..].starts_with("=>") => return &s[..i],
            ',' if depth == 0 && angle == 0 => return &s[..i],
            ':' if python && depth == 0 => return &s[..i],
            _ => {}
        }
    }
    s
}

const MODIFIERS: &[&str] = &[
    "pub",
    "pub(crate)",
    "public",
    "private",
    "protected",
    "internal",
    "export",
    "static",
    "final",
    "override",
    "open",
    "abstract",
    "const",
    "readonly",
    "lateinit",
    "async",
    "default",
    "unsafe",
    "extern",
    "inline",
    "virtual",
    "mut",
    "val",
    "var",
    "let",
    "fn",
    "fun",
    "func",
    "def",
    "function",
];

fn strip_modifiers(s: &str) -> String {
    s.split_whitespace()
        .filter(|w| !MODIFIERS.contains(w) && !w.starts_with('@') && !w.starts_with("#["))
        .collect::<Vec<_>>()
        .join(" ")
}

fn describe(
    lang: Language,
    node: Node<'_>,
    name: Node<'_>,
    kind: MemberKind,
    rope: &Rope,
) -> (String, String) {
    let full = text(rope, node);
    let start = name.start_byte().saturating_sub(node.start_byte());
    let start = start.min(full.len());
    let (before, from_name) = full.split_at(start);
    let name_text = text(rope, name);
    match kind {
        MemberKind::Class => {
            let flavour = strip_modifiers(&squash(before));
            let flavour = match lang {
                Language::Rust if node.kind() == "impl_item" => {
                    // `impl Trait for Type` → "impl Trait".
                    let head = squash(header_end(&full, false));
                    head.split(" for ")
                        .next()
                        .unwrap_or("impl")
                        .trim()
                        .to_owned()
                }
                _ => flavour,
            };
            (String::new(), flavour)
        }
        MemberKind::Function => {
            let head = squash(header_end(from_name, lang == Language::Python));
            let head = head.trim_end_matches("->").trim().to_owned();
            (cap(&head, 90), String::new())
        }
        MemberKind::Field => {
            let after = squash(header_end(
                &from_name[name_text.len().min(from_name.len())..],
                false,
            ));
            let detail = if after.starts_with(':') {
                format!("{name_text}{after}")
            } else {
                // Type written before the name (Java, C, Go is after).
                let ty = strip_modifiers(&squash(before));
                let ty = ty.trim_end_matches(['*', '&']).trim();
                if !after.is_empty() && lang == Language::Go {
                    format!("{name_text}: {after}")
                } else if ty.is_empty() {
                    name_text.clone()
                } else {
                    format!("{name_text}: {ty}")
                }
            };
            (cap(&detail, 90), String::new())
        }
    }
}

fn cap(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_owned()
    } else {
        s.chars().take(n - 1).collect::<String>() + "…"
    }
}

/// Members of a parsed file, in source order.
pub fn members(lang: Language, syntax: &Syntax, rope: &Rope) -> Vec<Member> {
    let Some(tree) = syntax.tree() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut stack: Vec<(Node<'_>, usize)> = vec![(tree.root_node(), 0)];
    while let Some((node, depth)) = stack.pop() {
        let mut child_depth = depth;
        if let Some(kind) = kind_of(lang, node.kind())
            && let Some(name) = name_node(node)
        {
            let name_text = text(rope, name);
            // `struct x;` mentions a type; only bodies declare one (C/C++).
            let c_forward = matches!(
                node.kind(),
                "struct_specifier" | "enum_specifier" | "union_specifier" | "class_specifier"
            ) && node.child_by_field_name("body").is_none();
            if !name_text.is_empty() && !c_forward {
                let (detail, flavour) = describe(lang, node, name, kind, rope);
                out.push(Member {
                    name: name_text,
                    kind,
                    detail,
                    flavour,
                    line: node.start_position().row,
                    end_line: node.end_position().row,
                    depth,
                });
                child_depth = depth + 1;
            }
        }
        // Fields and locals inside function bodies are not members.
        if kind_of(lang, node.kind()) == Some(MemberKind::Function) {
            continue;
        }
        let mut c = node.walk();
        let children: Vec<Node<'_>> = node.named_children(&mut c).collect();
        for child in children.into_iter().rev() {
            stack.push((child, child_depth));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buffer::TextBuffer;

    #[test]
    #[cfg_attr(
        not(feature = "grammar-rust"),
        ignore = "needs grammars not in this edition: rust"
    )]
    fn enclosing_chain_for_breadcrumbs() {
        let src = "struct A {}\nimpl A {\n    fn one() {\n        let x = 1;\n    }\n\n    fn two() {}\n}\nfn main() {}\n";
        let mut buf = TextBuffer::from_text(src);
        let syn = Syntax::new(Language::Rust, &mut buf).unwrap();
        let m = members(Language::Rust, &syn, buf.rope());
        let names =
            |line| -> Vec<String> { enclosing(&m, line).iter().map(|m| m.name.clone()).collect() };
        assert_eq!(names(3), ["A", "one"], "inside fn one");
        assert_eq!(names(5), ["A"], "blank line after one: only the impl");
        assert_eq!(names(8), ["main"]);
    }

    fn outline(lang: Language, src: &str) -> Vec<(usize, MemberKind, String, String)> {
        let mut buf = TextBuffer::from_text(src);
        let syn = Syntax::new(lang, &mut buf).unwrap();
        members(lang, &syn, buf.rope())
            .into_iter()
            .map(|m| {
                (
                    m.depth,
                    m.kind,
                    m.name,
                    if m.detail.is_empty() {
                        m.flavour
                    } else {
                        m.detail
                    },
                )
            })
            .collect()
    }

    use MemberKind::*;

    #[test]
    #[cfg_attr(
        not(feature = "grammar-php"),
        ignore = "needs grammars not in this edition: php"
    )]
    fn php_classes_methods_and_properties() {
        let php = Language::named("PHP").unwrap();
        let src = "<html><?php\nnamespace App;\n\nfinal class UserRepository\n{\n    private array $cache = [];\n    const TABLE = 'users';\n\n    public function find(int $id): ?array\n    {\n        return null;\n    }\n}\n\nfunction helper(): void {}\n";
        let names: Vec<(MemberKind, String)> = outline(php, src)
            .into_iter()
            .map(|(_, k, n, _)| (k, n))
            .collect();
        assert!(
            names.contains(&(Class, "UserRepository".into())),
            "{names:?}"
        );
        assert!(names.contains(&(Function, "find".into())), "{names:?}");
        assert!(names.contains(&(Function, "helper".into())), "{names:?}");
        assert!(names.contains(&(Field, "TABLE".into())), "{names:?}");
        assert!(
            names
                .iter()
                .any(|(k, n)| *k == Field && n.contains("cache")),
            "{names:?}"
        );
    }

    #[test]
    #[cfg_attr(
        not(feature = "grammar-kotlin"),
        ignore = "needs grammars not in this edition: kotlin"
    )]
    fn kotlin_like_the_artboard() {
        let src = "class ThreadSolver(val width: Int, val height: Int) {\n    private val cells: Array<BooleanArray> = arrayOf()\n    fun carve(seed: Long): Maze {\n        val local = 1\n        return Maze()\n    }\n    fun solve(from: Cell, to: Cell): List<Cell> = emptyList()\n}\ndata class Cell(val x: Int, val y: Int)\n";
        let o = outline(Language::Kotlin, src);
        assert_eq!(o[0], (0, Class, "ThreadSolver".into(), "class".into()));
        assert!(
            o.contains(&(1, Field, "width".into(), "width: Int".into())),
            "{o:?}"
        );
        assert!(
            o.contains(&(
                1,
                Field,
                "cells".into(),
                "cells: Array<BooleanArray>".into()
            )),
            "{o:?}"
        );
        assert!(
            o.contains(&(
                1,
                Function,
                "carve".into(),
                "carve(seed: Long): Maze".into()
            )),
            "{o:?}"
        );
        assert!(
            o.contains(&(
                1,
                Function,
                "solve".into(),
                "solve(from: Cell, to: Cell): List<Cell>".into()
            )),
            "{o:?}"
        );
        assert!(!o.iter().any(|m| m.2 == "local"), "locals are not members");
        assert!(
            o.contains(&(0, Class, "Cell".into(), "data class".into())),
            "{o:?}"
        );
        assert!(o.contains(&(1, Field, "x".into(), "x: Int".into())));
    }

    #[test]
    #[cfg_attr(
        not(all(
            feature = "grammar-c",
            feature = "grammar-go",
            feature = "grammar-java",
            feature = "grammar-python",
            feature = "grammar-rust"
        )),
        ignore = "needs grammars not in this edition: c, go, java, python, rust"
    )]
    fn rust_java_go_c_python() {
        let o = outline(
            Language::Rust,
            "pub struct Maze {\n    pub width: usize,\n}\nimpl Maze {\n    pub fn solve(&self, from: Cell) -> Vec<Cell> {\n        vec![]\n    }\n}\n",
        );
        assert_eq!(o[0], (0, Class, "Maze".into(), "struct".into()));
        assert_eq!(o[1], (1, Field, "width".into(), "width: usize".into()));
        assert_eq!(o[2].0, 0);
        assert_eq!(o[2].1, Class);
        assert_eq!(
            o[3],
            (
                1,
                Function,
                "solve".into(),
                "solve(&self, from: Cell) -> Vec<Cell>".into()
            )
        );

        let o = outline(
            Language::Java,
            "public class Maze {\n    private int width;\n    public int solve(int a) { return a; }\n}\n",
        );
        assert_eq!(o[1], (1, Field, "width".into(), "width: int".into()));
        assert_eq!(o[2], (1, Function, "solve".into(), "solve(int a)".into()));

        let o = outline(
            Language::Go,
            "package m\ntype Cell struct {\n    X int\n}\nfunc (c Cell) Open() bool { return true }\n",
        );
        assert_eq!(o[1], (1, Field, "X".into(), "X: int".into()));
        assert_eq!(o[2].2, "Open");

        let o = outline(
            Language::C,
            "struct cell { int x; };\nstatic char *name(int n) { return 0; }\n",
        );
        assert_eq!(o[1], (1, Field, "x".into(), "x: int".into()));
        assert_eq!(o[2], (0, Function, "name".into(), "name(int n)".into()));

        let o = outline(
            Language::Python,
            "class A:\n    def f(self, x: int) -> str:\n        pass\n",
        );
        assert_eq!(
            o[1],
            (1, Function, "f".into(), "f(self, x: int) -> str".into())
        );
    }
}
