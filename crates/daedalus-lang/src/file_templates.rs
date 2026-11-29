//! File and Code Templates, as in JetBrains IDEs: named templates with
//! `${VARIABLE}`s, editable in Settings › Editor › File and Code Templates
//! and used by File › New.
//!
//! Syntax (a small subset of JetBrains' Velocity templates):
//! - `${NAME}` and the other variables in [`VARIABLES`]; unknown ones stay.
//! - `\$` is a literal `$`.
//! - Lines `#if (${VAR})`, `#else` and `#end` keep or drop the lines between
//!   them, depending on whether `VAR` is non-empty. They nest.
//!
//! Built-in templates are listed only when the edition has their language
//! (no C++ Class in the Java edition). A user template with a built-in's
//! name replaces it, and Reset removes the user copy.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::Language;

/// Saved in `config.toml` under `[file_templates]`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileTemplatesConfig {
    /// User templates, and user copies of built-in ones (same name).
    pub custom: Vec<UserTemplate>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UserTemplate {
    pub name: String,
    /// Without the dot: `java`, `rs`. Empty: the typed name is used as is.
    pub extension: String,
    pub body: String,
}

/// Where a listed template comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    BuiltIn,
    /// A built-in the user changed (Reset brings the original back).
    Modified,
    /// Added by the user.
    Custom,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileTemplate {
    pub name: String,
    pub extension: String,
    pub body: String,
    pub origin: Origin,
}

impl FileTemplate {
    /// The language of files made from this template.
    pub fn language(&self) -> Language {
        language_of(&self.extension)
    }

    /// `name` with this template's extension, unless it already has one.
    pub fn file_name(&self, name: &str) -> String {
        let name = name.trim();
        let last = name.rsplit(['/', '\\']).next().unwrap_or(name);
        let ext = clean_extension(&self.extension);
        if last.contains('.') || ext.is_empty() {
            name.to_owned()
        } else {
            format!("{name}.{ext}")
        }
    }
}

/// An extension as stored: letters, digits, `_`, `-` and inner dots only,
/// so a hand-edited config cannot turn it into a path (`../x`, `a/b`).
pub fn clean_extension(ext: &str) -> String {
    let kept: String = ext
        .trim()
        .trim_start_matches('.')
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
        .take(32)
        .collect();
    kept.split('.')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(".")
}

/// The language a file with extension `ext` gets.
pub fn language_of(ext: &str) -> Language {
    if ext.is_empty() {
        return Language::PlainText;
    }
    Language::detect(Path::new(&format!("template.{ext}")))
}

struct BuiltIn {
    name: &'static str,
    extension: &'static str,
    body: &'static str,
}

const fn b(name: &'static str, extension: &'static str, body: &'static str) -> BuiltIn {
    BuiltIn {
        name,
        extension,
        body,
    }
}

/// Names of the entries File › New lists directly match
/// [`crate::file_ops::NewKind::label`], so editing "Java Class" changes
/// what New › Java Class creates.
static BUILT_IN: &[BuiltIn] = &[
    // Java
    b(
        "Java Class",
        "java",
        concat!(
            "#if (${PACKAGE_NAME})\npackage ${PACKAGE_NAME};\n\n#end\n",
            "public class ${NAME} {\n}\n"
        ),
    ),
    b(
        "Java Interface",
        "java",
        concat!(
            "#if (${PACKAGE_NAME})\npackage ${PACKAGE_NAME};\n\n#end\n",
            "public interface ${NAME} {\n}\n"
        ),
    ),
    b(
        "Java Enum",
        "java",
        concat!(
            "#if (${PACKAGE_NAME})\npackage ${PACKAGE_NAME};\n\n#end\n",
            "public enum ${NAME} {\n}\n"
        ),
    ),
    b(
        "Java Record",
        "java",
        concat!(
            "#if (${PACKAGE_NAME})\npackage ${PACKAGE_NAME};\n\n#end\n",
            "public record ${NAME}() {\n}\n"
        ),
    ),
    b(
        "Java Annotation",
        "java",
        concat!(
            "#if (${PACKAGE_NAME})\npackage ${PACKAGE_NAME};\n\n#end\n",
            "public @interface ${NAME} {\n}\n"
        ),
    ),
    // Kotlin
    b(
        "Kotlin Class",
        "kt",
        "#if (${PACKAGE_NAME})\npackage ${PACKAGE_NAME}\n\n#end\nclass ${NAME} {\n}\n",
    ),
    b(
        "Kotlin File",
        "kt",
        "#if (${PACKAGE_NAME})\npackage ${PACKAGE_NAME}\n\n#end\n",
    ),
    b(
        "Kotlin Interface",
        "kt",
        "#if (${PACKAGE_NAME})\npackage ${PACKAGE_NAME}\n\n#end\ninterface ${NAME} {\n}\n",
    ),
    b(
        "Kotlin Data Class",
        "kt",
        "#if (${PACKAGE_NAME})\npackage ${PACKAGE_NAME}\n\n#end\ndata class ${NAME}(\n    val id: Int,\n)\n",
    ),
    b(
        "Kotlin Object",
        "kt",
        "#if (${PACKAGE_NAME})\npackage ${PACKAGE_NAME}\n\n#end\nobject ${NAME} {\n}\n",
    ),
    b(
        "Kotlin Enum Class",
        "kt",
        "#if (${PACKAGE_NAME})\npackage ${PACKAGE_NAME}\n\n#end\nenum class ${NAME} {\n}\n",
    ),
    // Rust
    b("Rust File", "rs", ""),
    b(
        "Rust Struct",
        "rs",
        "#[derive(Clone, Debug, Default, PartialEq, Eq)]\npub struct ${PASCAL_NAME} {\n}\n\nimpl ${PASCAL_NAME} {\n    pub fn new() -> Self {\n        Self::default()\n    }\n}\n",
    ),
    b(
        "Rust Enum",
        "rs",
        "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\npub enum ${PASCAL_NAME} {\n}\n",
    ),
    b("Rust Trait", "rs", "pub trait ${PASCAL_NAME} {\n}\n"),
    b(
        "Rust Test Module",
        "rs",
        "#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn it_works() {\n    }\n}\n",
    ),
    // Python
    b("Python File", "py", ""),
    b(
        "Python Class",
        "py",
        "class ${PASCAL_NAME}:\n    def __init__(self) -> None:\n        pass\n",
    ),
    b(
        "Python Script",
        "py",
        "def main() -> None:\n    pass\n\n\nif __name__ == \"__main__\":\n    main()\n",
    ),
    b(
        "Python Unit Test",
        "py",
        "def test_example() -> None:\n    assert True\n",
    ),
    // Go
    b("Go File", "go", "package ${GO_PACKAGE}\n"),
    b(
        "Go Test File",
        "go",
        "package ${GO_PACKAGE}\n\nimport \"testing\"\n\nfunc Test${PASCAL_NAME}(t *testing.T) {\n}\n",
    ),
    // Web
    b("TypeScript File", "ts", ""),
    b(
        "TypeScript Interface",
        "ts",
        "export interface ${PASCAL_NAME} {\n}\n",
    ),
    b("JavaScript File", "js", ""),
    b(
        "HTML File",
        "html",
        "<!doctype html>\n<html lang=\"en\">\n  <head>\n    <meta charset=\"UTF-8\" />\n    <meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\" />\n    <title>${NAME}</title>\n  </head>\n  <body>\n    \n  </body>\n</html>\n",
    ),
    b("CSS File", "css", ""),
    // C and C++
    b("C Source File", "c", ""),
    b(
        "C Header",
        "h",
        "#ifndef ${NAME_UPPER}_H\n#define ${NAME_UPPER}_H\n\n#endif\n",
    ),
    b("C++ Source File", "cpp", ""),
    b("C/C++ Header", "h", "#pragma once\n\n"),
    b(
        "C++ Class",
        "hpp",
        "#pragma once\n\nclass ${PASCAL_NAME} {\npublic:\n    ${PASCAL_NAME}() = default;\n};\n",
    ),
    // C#, Ruby, Lua, Dart, Swift
    b(
        "C# Class",
        "cs",
        "namespace ${PROJECT_PASCAL};\n\npublic class ${PASCAL_NAME}\n{\n}\n",
    ),
    b(
        "Ruby Class",
        "rb",
        "# frozen_string_literal: true\n\nclass ${PASCAL_NAME}\nend\n",
    ),
    b(
        "Lua Module",
        "lua",
        "local ${NAME} = {}\n\nreturn ${NAME}\n",
    ),
    b("Dart Class", "dart", "class ${PASCAL_NAME} {\n}\n"),
    b("Swift File", "swift", "import Foundation\n\n"),
    // PHP and SQL
    b(
        "PHP Class",
        "php",
        "<?php\n\ndeclare(strict_types=1);\n\nnamespace App;\n\nfinal class ${PASCAL_NAME}\n{\n}\n",
    ),
    b(
        "PHP Interface",
        "php",
        "<?php\n\ndeclare(strict_types=1);\n\nnamespace App;\n\ninterface ${PASCAL_NAME}\n{\n}\n",
    ),
    b(
        "PHP Enum",
        "php",
        "<?php\n\ndeclare(strict_types=1);\n\nnamespace App;\n\nenum ${PASCAL_NAME}: string\n{\n}\n",
    ),
    b("PHP File", "php", "<?php\n\ndeclare(strict_types=1);\n\n"),
    b(
        "SQL File",
        "sql",
        "-- ${FILE_NAME}: run it in the Database window (Ctrl+Enter)\n\n",
    ),
    // Shared
    b(
        "Shell Script",
        "sh",
        "#!/usr/bin/env bash\nset -euo pipefail\n\n",
    ),
    b("Markdown File", "md", ""),
    b("JSON File", "json", ""),
    b("TOML File", "toml", ""),
    b("YAML File", "yaml", ""),
];

/// Every variable a template can use, with a short description.
pub const VARIABLES: &[(&str, &str)] = &[
    ("NAME", "the name typed in the New dialog (no extension)"),
    ("FILE_NAME", "the file name with extension"),
    ("PASCAL_NAME", "NAME in PascalCase: my_cell → MyCell"),
    ("NAME_UPPER", "NAME in UPPER_CASE: my-cell → MY_CELL"),
    (
        "PACKAGE_NAME",
        "Java/Kotlin package from src/*/java|kotlin/…",
    ),
    ("GO_PACKAGE", "Go package: the folder name, or main"),
    ("PROJECT_NAME", "the project folder's name"),
    ("PROJECT_PASCAL", "PROJECT_NAME in PascalCase"),
    ("USER", "your login name"),
    ("DATE", "today, YYYY-MM-DD (UTC)"),
    ("TIME", "now, HH:MM (UTC)"),
    ("YEAR", "this year"),
];

fn built_in(name: &str) -> Option<&'static BuiltIn> {
    BUILT_IN.iter().find(|t| t.name == name)
}

fn listed(ext: &str) -> bool {
    crate::edition::allows(language_of(ext))
}

/// Every template of this edition: built-ins (with user changes), then the
/// user's own. Templates for other editions' languages are left out.
pub fn all(cfg: &FileTemplatesConfig) -> Vec<FileTemplate> {
    let mut out: Vec<FileTemplate> = BUILT_IN
        .iter()
        .filter(|t| listed(t.extension))
        .map(|t| match cfg.custom.iter().find(|u| u.name == t.name) {
            Some(u) => FileTemplate {
                name: u.name.clone(),
                extension: u.extension.clone(),
                body: u.body.clone(),
                origin: Origin::Modified,
            },
            None => FileTemplate {
                name: t.name.to_owned(),
                extension: t.extension.to_owned(),
                body: t.body.to_owned(),
                origin: Origin::BuiltIn,
            },
        })
        .collect();
    for u in &cfg.custom {
        if built_in(&u.name).is_none() && listed(&u.extension) {
            out.push(FileTemplate {
                name: u.name.clone(),
                extension: u.extension.clone(),
                body: u.body.clone(),
                origin: Origin::Custom,
            });
        }
    }
    out
}

/// The template called `name`, if this edition lists it.
pub fn find(cfg: &FileTemplatesConfig, name: &str) -> Option<FileTemplate> {
    all(cfg).into_iter().find(|t| t.name == name)
}

/// The original text of a built-in template.
pub fn default_body(name: &str) -> Option<&'static str> {
    built_in(name).map(|t| t.body)
}

/// Replace (or add) the user template `old_name` with `t`. A user copy
/// identical to its built-in is dropped, so Reset and "no change" agree.
pub fn upsert(cfg: &mut FileTemplatesConfig, old_name: &str, mut t: UserTemplate) {
    t.extension = clean_extension(&t.extension);
    cfg.custom
        .retain(|u| u.name != old_name && u.name != t.name);
    let same_as_built_in =
        built_in(&t.name).is_some_and(|d| d.body == t.body && d.extension == t.extension);
    if !same_as_built_in {
        cfg.custom.push(t);
    }
}

/// Remove a user template, or reset a changed built-in.
pub fn remove(cfg: &mut FileTemplatesConfig, name: &str) {
    cfg.custom.retain(|u| u.name != name);
}

/// A name for a new user template: "Unnamed", "Unnamed 2", …
pub fn free_name(cfg: &FileTemplatesConfig) -> String {
    let taken = |n: &str| built_in(n).is_some() || cfg.custom.iter().any(|u| u.name == n);
    (1..)
        .map(|i| {
            if i == 1 {
                "Unnamed".to_owned()
            } else {
                format!("Unnamed {i}")
            }
        })
        .find(|n| !taken(n))
        .expect("some free name")
}

/// Values for the variables when creating `path` in `project`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Vars {
    pairs: Vec<(&'static str, String)>,
}

impl Vars {
    pub fn for_file(path: &Path, project: Option<&Path>) -> Self {
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let file_name = path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let go_package = path
            .parent()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().replace(['-', '.'], "_"))
            .filter(|_| stem != "main")
            .unwrap_or_else(|| "main".into());
        let project_name = project
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let user = std::env::var("USER")
            .or_else(|_| std::env::var("USERNAME"))
            .unwrap_or_default();
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let (y, m, d) = civil_from_days((secs / 86_400) as i64);
        let (hh, mm) = ((secs % 86_400) / 3600, (secs % 3600) / 60);
        Self {
            pairs: vec![
                ("PASCAL_NAME", pascal(&stem)),
                ("NAME_UPPER", upper(&stem)),
                ("NAME", stem),
                ("FILE_NAME", file_name),
                (
                    "PACKAGE_NAME",
                    crate::file_ops::jvm_package(path).unwrap_or_default(),
                ),
                ("GO_PACKAGE", go_package),
                ("PROJECT_PASCAL", pascal(&project_name)),
                ("PROJECT_NAME", project_name),
                ("USER", user),
                ("DATE", format!("{y:04}-{m:02}-{d:02}")),
                ("TIME", format!("{hh:02}:{mm:02}")),
                ("YEAR", y.to_string()),
            ],
        }
    }

    /// Set or override one variable (tests, previews).
    pub fn set(&mut self, key: &'static str, value: impl Into<String>) {
        let value = value.into();
        match self.pairs.iter_mut().find(|(k, _)| *k == key) {
            Some(p) => p.1 = value,
            None => self.pairs.push((key, value)),
        }
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.pairs
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v.as_str())
    }
}

/// Fill `body` in. Never fails: a malformed directive is kept as text.
pub fn render(body: &str, vars: &Vars) -> String {
    // Each open #if: (this branch is kept, the enclosing block is kept).
    let mut stack: Vec<(bool, bool)> = Vec::new();
    let keeping = |stack: &[(bool, bool)]| stack.last().is_none_or(|&(on, outer)| on && outer);
    let mut out = String::with_capacity(body.len());
    for line in body.split_inclusive('\n') {
        let t = line.trim();
        if let Some(var) = if_var(t) {
            let outer = keeping(&stack);
            let on = vars.get(var).is_some_and(|v| !v.is_empty());
            stack.push((on, outer));
            continue;
        }
        if t == "#else" && !stack.is_empty() {
            let top = stack.last_mut().expect("non-empty");
            top.0 = !top.0;
            continue;
        }
        if t == "#end" && !stack.is_empty() {
            stack.pop();
            continue;
        }
        if keeping(&stack) {
            substitute(line, vars, &mut out);
        }
    }
    out
}

/// `#if (${VAR})` → `VAR`.
fn if_var(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("#if")?.trim_start();
    let inner = rest.strip_prefix('(')?.strip_suffix(')')?.trim();
    let var = inner.strip_prefix("${")?.strip_suffix('}')?;
    (!var.is_empty() && var.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).then_some(var)
}

fn substitute(line: &str, vars: &Vars, out: &mut String) {
    let mut rest = line;
    while let Some(i) = rest.find(['$', '\\']) {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        if let Some(after) = tail.strip_prefix("\\$") {
            out.push('$');
            rest = after;
            continue;
        }
        if let Some(after) = tail.strip_prefix("${")
            && let Some(end) = after.find('}')
            && let Some(value) = vars.get(&after[..end])
        {
            out.push_str(value);
            rest = &after[end + 1..];
            continue;
        }
        out.push_str(&tail[..1]);
        rest = &tail[1..];
    }
    out.push_str(rest);
}

/// `my_cell` → `MyCell`.
fn pascal(s: &str) -> String {
    s.split(|c: char| !c.is_alphanumeric())
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default()
        })
        .collect()
}

/// `my-cell` → `MY_CELL`.
fn upper(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect()
}

/// Days since 1970-01-01 → (year, month, day) (Howard Hinnant's algorithm).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(path: &str) -> Vars {
        Vars::for_file(Path::new(path), Some(Path::new("/p/maze-app")))
    }

    #[test]
    fn renders_variables_and_conditionals() {
        let java = default_body("Java Class").unwrap();
        assert_eq!(
            render(java, &vars("/p/src/main/java/a/b/Cell.java")),
            "package a.b;\n\npublic class Cell {\n}\n"
        );
        assert_eq!(
            render(java, &vars("/p/src/Main.java")),
            "public class Main {\n}\n"
        );
        let mut v = vars("/p/x/my_cell.rs");
        v.set("USER", "ada");
        assert_eq!(
            render(
                "${PASCAL_NAME} ${NAME_UPPER} ${USER} ${PROJECT_PASCAL} \\${NAME} ${NOPE} $5",
                &v
            ),
            "MyCell MY_CELL ada MazeApp ${NAME} ${NOPE} $5"
        );
        // #else and nesting.
        let body = "#if (${PACKAGE_NAME})\nA\n#if (${USER})\nB\n#end\n#else\nC\n#end\nD\n";
        let mut v = vars("/p/src/main/kotlin/k/X.kt");
        v.set("USER", "");
        assert_eq!(render(body, &v), "A\nD\n");
        v.set("PACKAGE_NAME", "");
        assert_eq!(render(body, &v), "C\nD\n");
        // A stray #end is plain text; an unclosed #if just runs to the end.
        assert_eq!(render("#end\nx", &v), "#end\nx");
        assert_eq!(render("#if (${USER})\nhidden", &v), "");
    }

    #[test]
    fn dates_are_correct() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_782), (2024, 2, 29));
        assert_eq!(civil_from_days(-1), (1969, 12, 31));
    }

    #[test]
    fn user_copies_replace_and_reset() {
        let mut cfg = FileTemplatesConfig::default();
        let n = all(&cfg).len();
        upsert(
            &mut cfg,
            "Java Class",
            UserTemplate {
                name: "Java Class".into(),
                extension: "java".into(),
                body: "// ${USER}\nclass ${NAME} {}\n".into(),
            },
        );
        let t = find(&cfg, "Java Class").unwrap();
        assert_eq!(t.origin, Origin::Modified);
        assert_eq!(all(&cfg).len(), n);
        remove(&mut cfg, "Java Class");
        assert_eq!(find(&cfg, "Java Class").unwrap().origin, Origin::BuiltIn);
        // Saving the original text keeps no copy.
        upsert(
            &mut cfg,
            "Java Class",
            UserTemplate {
                name: "Java Class".into(),
                extension: "java".into(),
                body: default_body("Java Class").unwrap().into(),
            },
        );
        assert!(cfg.custom.is_empty());
        let name = free_name(&cfg);
        upsert(
            &mut cfg,
            &name,
            UserTemplate {
                name: name.clone(),
                extension: "rs".into(),
                body: "fn ${NAME}() {}\n".into(),
            },
        );
        assert_eq!(all(&cfg).len(), n + 1);
        assert_eq!(free_name(&cfg), "Unnamed 2");
        // Renaming replaces, not duplicates.
        upsert(
            &mut cfg,
            &name,
            UserTemplate {
                name: "Helper".into(),
                extension: "rs".into(),
                body: String::new(),
            },
        );
        assert_eq!(cfg.custom.len(), 1);
        assert_eq!(cfg.custom[0].name, "Helper");
    }

    #[test]
    fn templates_follow_the_edition() {
        crate::edition::as_edition("java", || {
            let cfg = FileTemplatesConfig {
                custom: vec![UserTemplate {
                    name: "Mine".into(),
                    extension: "cpp".into(),
                    body: String::new(),
                }],
            };
            let names: Vec<String> = all(&cfg).into_iter().map(|t| t.name).collect();
            assert!(names.iter().any(|n| n == "Java Record"));
            assert!(names.iter().any(|n| n == "Kotlin Data Class"));
            for gone in [
                "C++ Class",
                "C Header",
                "Rust Struct",
                "Python Class",
                "Mine",
            ] {
                assert!(!names.iter().any(|n| n == gone), "{gone} leaked into Java");
            }
        });
        crate::edition::as_edition("cpp", || {
            let names: Vec<String> = all(&FileTemplatesConfig::default())
                .into_iter()
                .map(|t| t.name)
                .collect();
            assert!(names.iter().any(|n| n == "C++ Class"));
            assert!(!names.iter().any(|n| n == "Java Class"));
        });
    }

    #[test]
    fn every_built_in_is_unique_and_new_entries_have_one() {
        for (i, t) in BUILT_IN.iter().enumerate() {
            assert!(BUILT_IN[..i].iter().all(|o| o.name != t.name), "{}", t.name);
        }
        for k in crate::file_ops::NewKind::ALL {
            assert!(built_in(k.label()).is_some(), "{}", k.label());
        }
        let t = find(&FileTemplatesConfig::default(), "Rust Struct").unwrap();
        assert_eq!(t.file_name("cell"), "cell.rs");
        assert_eq!(t.file_name("cell.txt"), "cell.txt");
        assert_eq!(t.language(), Language::Rust);
    }

    #[test]
    fn extensions_never_become_paths() {
        assert_eq!(clean_extension("../../etc/x"), "etcx");
        assert_eq!(clean_extension(".tar..gz"), "tar.gz");
        assert_eq!(clean_extension("a/b\\c"), "abc");
        let t = FileTemplate {
            name: "Evil".into(),
            extension: "/../../x".into(),
            body: String::new(),
            origin: Origin::Custom,
        };
        let f = t.file_name("note");
        assert!(crate::file_ops::validate_name(&f, true).is_ok(), "{f}");
        assert_eq!(f, "note.x");
    }
}
