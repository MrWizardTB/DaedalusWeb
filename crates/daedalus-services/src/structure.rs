//! Project model read from build files, for the Project Structure dialog and
//! the Welcome screen's "Rust · Cargo" descriptions.
//!
//! Cargo and Gradle are read in depth (modules, libraries, artifacts, the
//! editable name and language level); Maven, npm, Go, Python and CMake get
//! name, language level and dependencies. Nothing here runs a build tool.

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildSystem {
    Cargo,
    Gradle,
    Maven,
    Npm,
    Go,
    Python,
    CMake,
    None,
}

impl BuildSystem {
    /// Detect from the files in `root` (first match wins).
    pub fn detect(root: &Path) -> Self {
        let has = |f: &str| root.join(f).is_file();
        if has("Cargo.toml") {
            Self::Cargo
        } else if has("build.gradle.kts") || has("build.gradle") || has("settings.gradle.kts") {
            Self::Gradle
        } else if has("pom.xml") {
            Self::Maven
        } else if has("package.json") {
            Self::Npm
        } else if has("go.mod") {
            Self::Go
        } else if has("pyproject.toml") || has("setup.py") {
            Self::Python
        } else if has("CMakeLists.txt") {
            Self::CMake
        } else {
            Self::None
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Cargo => "Cargo",
            Self::Gradle => "Gradle",
            Self::Maven => "Maven",
            Self::Npm => "npm",
            Self::Go => "Go modules",
            Self::Python => "pyproject",
            Self::CMake => "CMake",
            Self::None => "No build system",
        }
    }

    /// The build file the Project page edits / opens.
    pub fn build_file(self, root: &Path) -> Option<PathBuf> {
        let candidates: &[&str] = match self {
            Self::Cargo => &["Cargo.toml"],
            Self::Gradle => &["build.gradle.kts", "build.gradle"],
            Self::Maven => &["pom.xml"],
            Self::Npm => &["package.json"],
            Self::Go => &["go.mod"],
            Self::Python => &["pyproject.toml", "setup.py"],
            Self::CMake => &["CMakeLists.txt"],
            Self::None => &[],
        };
        candidates
            .iter()
            .map(|f| root.join(f))
            .find(|p| p.is_file())
    }

    /// Label for the language-level row.
    pub fn level_label(self) -> &'static str {
        match self {
            Self::Cargo => "Rust edition",
            Self::Gradle | Self::Maven => "JVM target",
            Self::Npm => "TypeScript target",
            Self::Go => "Go version",
            Self::Python => "Requires Python",
            Self::CMake => "C++ standard",
            Self::None => "Language level",
        }
    }

    /// Values offered for the language level, if it can be edited here.
    pub fn level_choices(self) -> &'static [&'static str] {
        match self {
            Self::Cargo => &["2015", "2018", "2021", "2024"],
            Self::Gradle => &["17", "21", "23"],
            _ => &[],
        }
    }
}

/// Main language of a project, guessed from its build system and sources.
pub fn language_label(root: &Path, build: BuildSystem) -> &'static str {
    match build {
        BuildSystem::Cargo => "Rust",
        BuildSystem::Gradle => {
            if root.join("src/main/kotlin").is_dir() || root.join("build.gradle.kts").is_file() {
                "Kotlin"
            } else {
                "Java"
            }
        }
        BuildSystem::Maven => "Java",
        BuildSystem::Npm => {
            if root.join("tsconfig.json").is_file() {
                "TypeScript"
            } else {
                "JavaScript"
            }
        }
        BuildSystem::Go => "Go",
        BuildSystem::Python => "Python",
        BuildSystem::CMake => "C++",
        BuildSystem::None => "",
    }
}

/// "Rust · Cargo" for the Welcome list.
pub fn describe(root: &Path) -> String {
    let build = BuildSystem::detect(root);
    match (language_label(root, build), build) {
        (_, BuildSystem::None) => "No build system".into(),
        (lang, b) => format!("{lang} · {}", b.title()),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Module {
    pub name: String,
    /// Directory, relative to the project root ("" for the root module).
    pub dir: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Library {
    pub name: String,
    pub version: String,
    /// "compile", "dev", "build", "test", … as the build system names it.
    pub scope: String,
    /// Module that declares it.
    pub module: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Artifact {
    pub name: String,
    /// "binary", "library", "jar", …
    pub kind: String,
    /// Where it is built, relative to the root.
    pub output: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectModel {
    pub root: PathBuf,
    pub build: BuildSystem,
    pub language: &'static str,
    pub name: String,
    pub language_level: String,
    /// Build output directory.
    pub output_dir: Option<PathBuf>,
    pub build_file: Option<PathBuf>,
    pub modules: Vec<Module>,
    pub libraries: Vec<Library>,
    pub artifacts: Vec<Artifact>,
    /// Things that could not be read (shown on the Project page).
    pub warnings: Vec<String>,
}

impl ProjectModel {
    /// Whether [`apply_edits`] can rewrite the name / language level.
    pub fn editable(&self) -> bool {
        matches!(self.build, BuildSystem::Cargo | BuildSystem::Gradle) && self.build_file.is_some()
    }
}

/// Read the project model from the build files in `root`.
pub fn inspect(root: &Path) -> ProjectModel {
    let build = BuildSystem::detect(root);
    let mut m = ProjectModel {
        root: root.to_path_buf(),
        build,
        language: language_label(root, build),
        name: root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        language_level: String::new(),
        output_dir: None,
        build_file: build.build_file(root),
        modules: Vec::new(),
        libraries: Vec::new(),
        artifacts: Vec::new(),
        warnings: Vec::new(),
    };
    match build {
        BuildSystem::Cargo => cargo(root, &mut m),
        BuildSystem::Gradle => gradle(root, &mut m),
        BuildSystem::Maven => maven(root, &mut m),
        BuildSystem::Npm => npm(root, &mut m),
        BuildSystem::Go => go(root, &mut m),
        BuildSystem::Python => python(root, &mut m),
        BuildSystem::CMake => cmake(root, &mut m),
        BuildSystem::None => {}
    }
    if m.modules.is_empty() {
        m.modules.push(Module {
            name: m.name.clone(),
            dir: String::new(),
        });
    }
    m
}

fn read_toml(path: &Path, m: &mut ProjectModel) -> Option<toml::Table> {
    let text = std::fs::read_to_string(path).ok()?;
    match text.parse::<toml::Table>() {
        Ok(t) => Some(t),
        Err(e) => {
            m.warnings
                .push(format!("{}: {}", file_name(path), e.message()));
            None
        }
    }
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root)
        .map(|r| r.display().to_string())
        .unwrap_or_else(|_| p.display().to_string())
}

// ---- Cargo -------------------------------------------------------------------

fn cargo(root: &Path, m: &mut ProjectModel) {
    let Some(top) = read_toml(&root.join("Cargo.toml"), m) else {
        return;
    };
    let ws = top.get("workspace").and_then(|w| w.as_table());
    let ws_pkg = ws.and_then(|w| w.get("package")).and_then(|p| p.as_table());
    let ws_deps = ws
        .and_then(|w| w.get("dependencies"))
        .and_then(|d| d.as_table());
    m.output_dir = Some(root.join("target"));
    if !top.contains_key("package")
        && let Some(e) = ws_pkg
            .and_then(|p| p.get("edition"))
            .and_then(|v| v.as_str())
    {
        m.language_level = e.to_owned();
    }

    let mut dirs: Vec<PathBuf> = Vec::new();
    if top.contains_key("package") {
        dirs.push(root.to_path_buf());
    }
    for member in ws
        .and_then(|w| w.get("members"))
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str())
    {
        dirs.extend(expand_member(root, member));
    }
    for dir in dirs {
        let manifest = dir.join("Cargo.toml");
        let Some(t) = (if dir == root {
            Some(top.clone())
        } else {
            read_toml(&manifest, m)
        }) else {
            continue;
        };
        let Some(pkg) = t.get("package").and_then(|p| p.as_table()) else {
            continue;
        };
        let name = pkg
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_owned();
        let edition = match pkg.get("edition") {
            Some(toml::Value::String(s)) => s.clone(),
            Some(toml::Value::Table(t)) if t.get("workspace").is_some() => ws_pkg
                .and_then(|p| p.get("edition"))
                .and_then(|v| v.as_str())
                .unwrap_or("2015")
                .to_owned(),
            _ => "2015".into(),
        };
        if m.language_level.is_empty() || dir == root {
            m.language_level = edition;
        }
        if dir == root {
            m.name = name.clone();
        }
        for (table, scope) in [
            ("dependencies", "compile"),
            ("dev-dependencies", "dev"),
            ("build-dependencies", "build"),
        ] {
            for (dep, spec) in t
                .get(table)
                .and_then(|d| d.as_table())
                .into_iter()
                .flatten()
            {
                m.libraries.push(Library {
                    name: dep.clone(),
                    version: cargo_dep_version(spec, ws_deps.and_then(|w| w.get(dep))),
                    scope: scope.into(),
                    module: name.clone(),
                });
            }
        }
        cargo_targets(&dir, &t, &name, m);
        m.modules.push(Module {
            name,
            dir: rel(root, &dir),
        });
    }
    if !top.contains_key("package")
        && let Some(n) = root.file_name()
    {
        m.name = n.to_string_lossy().into_owned();
        if m.language_level.is_empty() {
            m.language_level = ws_pkg
                .and_then(|p| p.get("edition"))
                .and_then(|v| v.as_str())
                .unwrap_or("2015")
                .to_owned();
        }
    }
}

/// `crates/*` and plain paths (the glob forms Cargo workspaces use).
fn expand_member(root: &Path, member: &str) -> Vec<PathBuf> {
    match member.strip_suffix("/*") {
        Some(parent) => {
            let mut v: Vec<PathBuf> = std::fs::read_dir(root.join(parent))
                .into_iter()
                .flatten()
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.join("Cargo.toml").is_file())
                .collect();
            v.sort();
            v
        }
        None => vec![root.join(member)],
    }
}

fn cargo_dep_version(spec: &toml::Value, ws: Option<&toml::Value>) -> String {
    match spec {
        toml::Value::String(v) => v.clone(),
        toml::Value::Table(t) => {
            if t.get("workspace").and_then(|v| v.as_bool()) == Some(true) {
                return ws
                    .map(|w| cargo_dep_version(w, None))
                    .unwrap_or_else(|| "workspace".into());
            }
            if let Some(v) = t.get("version").and_then(|v| v.as_str()) {
                v.to_owned()
            } else if let Some(p) = t.get("path").and_then(|v| v.as_str()) {
                format!("path: {p}")
            } else if let Some(g) = t.get("git").and_then(|v| v.as_str()) {
                format!("git: {g}")
            } else {
                "*".into()
            }
        }
        _ => "*".into(),
    }
}

fn cargo_targets(dir: &Path, t: &toml::Table, pkg: &str, m: &mut ProjectModel) {
    let profile_dir = "target/debug";
    let lib = t.get("lib").is_some() || dir.join("src/lib.rs").is_file();
    if lib {
        let name = t
            .get("lib")
            .and_then(|l| l.get("name"))
            .and_then(|v| v.as_str())
            .map(str::to_owned)
            .unwrap_or_else(|| pkg.replace('-', "_"));
        m.artifacts.push(Artifact {
            output: format!("{profile_dir}/lib{name}.rlib"),
            name,
            kind: "library".into(),
        });
    }
    let mut bins: Vec<String> = t
        .get("bin")
        .and_then(|b| b.as_array())
        .into_iter()
        .flatten()
        .filter_map(|b| b.get("name").and_then(|v| v.as_str()).map(str::to_owned))
        .collect();
    if bins.is_empty() && dir.join("src/main.rs").is_file() {
        bins.push(pkg.to_owned());
    }
    if let Ok(rd) = std::fs::read_dir(dir.join("src/bin")) {
        let mut extra: Vec<String> = rd
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "rs"))
            .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
            .collect();
        extra.sort();
        bins.extend(extra);
    }
    for b in bins {
        m.artifacts.push(Artifact {
            output: format!("{profile_dir}/{b}"),
            name: b,
            kind: "binary".into(),
        });
    }
}

// ---- Gradle ------------------------------------------------------------------

fn gradle(root: &Path, m: &mut ProjectModel) {
    if let Some(n) = crate::run::gradle_project_name(root) {
        m.name = n;
    }
    m.output_dir = Some(root.join("build"));
    let catalog = std::fs::read_to_string(root.join("gradle/libs.versions.toml"))
        .ok()
        .and_then(|t| t.parse::<toml::Table>().ok());
    let settings = ["settings.gradle.kts", "settings.gradle"]
        .iter()
        .find_map(|f| std::fs::read_to_string(root.join(f)).ok())
        .unwrap_or_default();
    let mut module_dirs = vec![(m.name.clone(), root.to_path_buf())];
    for line in settings.lines().map(str::trim) {
        if line.starts_with("include") {
            for name in quoted_all(line) {
                let clean = name.trim_start_matches(':').to_owned();
                let dir = root.join(clean.replace(':', "/"));
                module_dirs.push((clean, dir));
            }
        }
    }
    for (name, dir) in module_dirs {
        let Some(text) = ["build.gradle.kts", "build.gradle"]
            .iter()
            .find_map(|f| std::fs::read_to_string(dir.join(f)).ok())
        else {
            continue;
        };
        if (dir == root || m.language_level.is_empty())
            && let Some(level) = gradle_toolchain(&text, catalog.as_ref())
        {
            m.language_level = level;
        }
        gradle_dependencies(&text, catalog.as_ref(), &name, m);
        let application = text.contains("application");
        m.artifacts.push(Artifact {
            name: format!("{name}.jar"),
            kind: if application {
                "application jar".into()
            } else {
                "jar".into()
            },
            output: rel(root, &dir.join("build/libs")),
        });
        m.modules.push(Module {
            name,
            dir: rel(root, &dir),
        });
    }
}

/// Every quoted string on a line.
fn quoted_all(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(start) = rest.find(['"', '\'']) {
        let q = rest[start..].chars().next().unwrap_or('"');
        let after = &rest[start + 1..];
        let Some(end) = after.find(q) else { break };
        out.push(after[..end].to_owned());
        rest = &after[end + 1..];
    }
    out
}

/// `jvmToolchain(21)`, `jvmToolchain(libs.versions.jdk.get().toInt())` or
/// `JavaLanguageVersion.of(21)`.
fn gradle_toolchain(text: &str, catalog: Option<&toml::Table>) -> Option<String> {
    for line in text.lines() {
        for key in ["jvmToolchain(", "JavaLanguageVersion.of("] {
            if let Some(i) = line.find(key) {
                let arg = &line[i + key.len()..];
                let digits: String = arg.chars().take_while(|c| c.is_ascii_digit()).collect();
                if !digits.is_empty() {
                    return Some(digits);
                }
                if let Some(alias) = arg
                    .strip_prefix("libs.versions.")
                    .and_then(|a| a.split(['.', ')']).next())
                {
                    return catalog_version(catalog, alias);
                }
            }
        }
    }
    None
}

fn catalog_version(catalog: Option<&toml::Table>, alias: &str) -> Option<String> {
    catalog?
        .get("versions")?
        .get(alias)?
        .as_str()
        .map(str::to_owned)
}

const GRADLE_SCOPES: [&str; 8] = [
    "implementation",
    "api",
    "compileOnly",
    "runtimeOnly",
    "testImplementation",
    "testRuntimeOnly",
    "kapt",
    "ksp",
];

fn gradle_dependencies(
    text: &str,
    catalog: Option<&toml::Table>,
    module: &str,
    m: &mut ProjectModel,
) {
    for line in text.lines().map(str::trim) {
        let Some(scope) = GRADLE_SCOPES
            .iter()
            .find(|s| line.starts_with(*s) && line[s.len()..].starts_with(['(', ' ']))
        else {
            continue;
        };
        let arg = line[scope.len()..].trim_start_matches(['(', ' ']);
        let (name, version) = if let Some(coord) = first_quoted_str(arg) {
            let mut parts = coord.split(':');
            let g = parts.next().unwrap_or_default();
            let a = parts.next().unwrap_or_default();
            let v = parts.next().unwrap_or_default();
            if a.is_empty() {
                (g.to_owned(), String::new())
            } else {
                (format!("{g}:{a}"), v.to_owned())
            }
        } else if let Some(alias) = arg.strip_prefix("libs.") {
            let alias: String = alias
                .chars()
                .take_while(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_'))
                .collect();
            catalog_library(catalog, &alias).unwrap_or((format!("libs.{alias}"), String::new()))
        } else if let Some(k) = arg.strip_prefix("kotlin(") {
            (
                format!("kotlin-{}", first_quoted_str(k).unwrap_or_default()),
                String::new(),
            )
        } else {
            continue;
        };
        m.libraries.push(Library {
            name,
            version,
            scope: (*scope).into(),
            module: module.into(),
        });
    }
}

fn first_quoted_str(s: &str) -> Option<String> {
    if s.starts_with(['"', '\'']) {
        crate::run::first_quoted(s)
    } else {
        None
    }
}

/// Resolve `libs.foo.bar` against `[libraries] foo-bar = …`.
fn catalog_library(catalog: Option<&toml::Table>, alias: &str) -> Option<(String, String)> {
    let libs = catalog?.get("libraries")?.as_table()?;
    let wanted = alias.replace(['.', '_'], "-");
    let (_, spec) = libs
        .iter()
        .find(|(k, _)| k.replace(['.', '_'], "-") == wanted)?;
    match spec {
        toml::Value::String(coord) => {
            let mut p = coord.rsplitn(2, ':');
            let v = p.next().unwrap_or_default().to_owned();
            Some((p.next().unwrap_or_default().to_owned(), v))
        }
        toml::Value::Table(t) => {
            let name = t
                .get("module")
                .and_then(|v| v.as_str())
                .map(str::to_owned)
                .or_else(|| {
                    Some(format!(
                        "{}:{}",
                        t.get("group")?.as_str()?,
                        t.get("name")?.as_str()?
                    ))
                })?;
            let version = match t.get("version") {
                Some(toml::Value::String(v)) => v.clone(),
                Some(toml::Value::Table(v)) => v
                    .get("ref")
                    .and_then(|r| r.as_str())
                    .and_then(|r| catalog_version(Some(catalog?), r))
                    .unwrap_or_default(),
                _ => String::new(),
            };
            Some((name, version))
        }
        _ => None,
    }
}

// ---- Maven / npm / Go / Python / CMake ---------------------------------------

/// Text of the first `<tag>…</tag>` in `s`.
fn xml_tag<'a>(s: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let start = s.find(&open)? + open.len();
    let end = s[start..].find(&format!("</{tag}>"))? + start;
    Some(s[start..end].trim())
}

fn maven(root: &Path, m: &mut ProjectModel) {
    let Ok(pom) = std::fs::read_to_string(root.join("pom.xml")) else {
        return;
    };
    m.output_dir = Some(root.join("target"));
    // Skip <parent> so its artifactId is not taken for the project's.
    let body = match (pom.find("<parent>"), pom.find("</parent>")) {
        (Some(a), Some(b)) if a < b => format!("{}{}", &pom[..a], &pom[b..]),
        _ => pom.clone(),
    };
    let deps_start = body.find("<dependencies>").unwrap_or(body.len());
    if let Some(a) = xml_tag(&body[..deps_start], "artifactId") {
        m.name = a.to_owned();
    }
    m.language_level = xml_tag(&body, "maven.compiler.release")
        .or_else(|| xml_tag(&body, "maven.compiler.target"))
        .unwrap_or_default()
        .to_owned();
    for chunk in body.split("<module>").skip(1) {
        if let Some(end) = chunk.find("</module>") {
            let dir = chunk[..end].trim().to_owned();
            m.modules.push(Module {
                name: dir.clone(),
                dir,
            });
        }
    }
    for chunk in body.split("<dependency>").skip(1) {
        let chunk = chunk.split("</dependency>").next().unwrap_or_default();
        m.libraries.push(Library {
            name: format!(
                "{}:{}",
                xml_tag(chunk, "groupId").unwrap_or_default(),
                xml_tag(chunk, "artifactId").unwrap_or_default()
            ),
            version: xml_tag(chunk, "version").unwrap_or_default().to_owned(),
            scope: xml_tag(chunk, "scope").unwrap_or("compile").to_owned(),
            module: m.name.clone(),
        });
    }
    m.artifacts.push(Artifact {
        name: format!("{}.jar", m.name),
        kind: xml_tag(&body, "packaging").unwrap_or("jar").to_owned(),
        output: "target".into(),
    });
}

fn npm(root: &Path, m: &mut ProjectModel) {
    let Ok(text) = std::fs::read_to_string(root.join("package.json")) else {
        return;
    };
    let v: serde_json::Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(e) => {
            m.warnings.push(format!("package.json: {e}"));
            return;
        }
    };
    if let Some(n) = v.get("name").and_then(|n| n.as_str()) {
        m.name = n.to_owned();
    }
    if let Ok(ts) = std::fs::read_to_string(root.join("tsconfig.json"))
        && let Some(i) = ts.find("\"target\"")
    {
        m.language_level = crate::run::first_quoted(&ts[i + 8..]).unwrap_or_default();
    }
    m.output_dir = Some(root.join("dist"));
    for (key, scope) in [
        ("dependencies", "compile"),
        ("devDependencies", "dev"),
        ("peerDependencies", "peer"),
    ] {
        for (name, ver) in v.get(key).and_then(|d| d.as_object()).into_iter().flatten() {
            m.libraries.push(Library {
                name: name.clone(),
                version: ver.as_str().unwrap_or_default().to_owned(),
                scope: scope.into(),
                module: m.name.clone(),
            });
        }
    }
    m.artifacts.push(Artifact {
        name: "dist".into(),
        kind: "bundle".into(),
        output: "dist".into(),
    });
}

fn go(root: &Path, m: &mut ProjectModel) {
    let Ok(text) = std::fs::read_to_string(root.join("go.mod")) else {
        return;
    };
    let mut in_require = false;
    for line in text.lines().map(str::trim) {
        if let Some(module) = line.strip_prefix("module ") {
            m.name = module.trim().to_owned();
        } else if let Some(v) = line.strip_prefix("go ") {
            m.language_level = v.trim().to_owned();
        } else if line == "require (" {
            in_require = true;
        } else if in_require && line == ")" {
            in_require = false;
        } else if in_require || line.starts_with("require ") {
            let spec = line.trim_start_matches("require ").trim();
            let mut parts = spec.split_whitespace();
            if let (Some(name), Some(ver)) = (parts.next(), parts.next()) {
                m.libraries.push(Library {
                    name: name.into(),
                    version: ver.into(),
                    scope: if spec.contains("// indirect") {
                        "indirect".into()
                    } else {
                        "direct".into()
                    },
                    module: m.name.clone(),
                });
            }
        }
    }
    let bin = m.name.rsplit('/').next().unwrap_or_default().to_owned();
    m.artifacts.push(Artifact {
        name: bin.clone(),
        kind: "binary".into(),
        output: bin,
    });
}

fn python(root: &Path, m: &mut ProjectModel) {
    let Some(t) = read_toml(&root.join("pyproject.toml"), m) else {
        return;
    };
    let Some(project) = t.get("project").and_then(|p| p.as_table()) else {
        return;
    };
    if let Some(n) = project.get("name").and_then(|n| n.as_str()) {
        m.name = n.to_owned();
    }
    m.language_level = project
        .get("requires-python")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_owned();
    let push = |spec: &str, scope: &str, m: &mut ProjectModel| {
        let cut = spec
            .find(|c: char| "<>=!~;[ ".contains(c))
            .unwrap_or(spec.len());
        m.libraries.push(Library {
            name: spec[..cut].to_owned(),
            version: spec[cut..].trim().to_owned(),
            scope: scope.into(),
            module: m.name.clone(),
        });
    };
    for d in project
        .get("dependencies")
        .and_then(|d| d.as_array())
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str())
    {
        push(d, "main", m);
    }
    for (group, list) in t
        .get("dependency-groups")
        .and_then(|g| g.as_table())
        .into_iter()
        .flatten()
    {
        for d in list
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str())
        {
            push(d, group, m);
        }
    }
    m.output_dir = Some(root.join("dist"));
    m.artifacts.push(Artifact {
        name: format!("{}-*.whl", m.name.replace('-', "_")),
        kind: "wheel".into(),
        output: "dist".into(),
    });
}

fn cmake(root: &Path, m: &mut ProjectModel) {
    let Ok(text) = std::fs::read_to_string(root.join("CMakeLists.txt")) else {
        return;
    };
    m.output_dir = Some(root.join("build"));
    let arg0 = |line: &str, cmd: &str| -> Option<String> {
        let rest = line.strip_prefix(cmd)?.trim_start().strip_prefix('(')?;
        rest.split([' ', ')']).next().map(str::to_owned)
    };
    for line in text.lines().map(str::trim) {
        if let Some(n) = arg0(line, "project") {
            m.name = n;
        } else if let Some(rest) = line.strip_prefix("set(CMAKE_CXX_STANDARD ") {
            m.language_level = format!("C++{}", rest.trim_end_matches(')').trim());
        } else if let Some(n) = arg0(line, "add_executable") {
            m.artifacts.push(Artifact {
                output: format!("build/{n}"),
                name: n,
                kind: "executable".into(),
            });
        } else if let Some(n) = arg0(line, "add_library") {
            m.artifacts.push(Artifact {
                output: "build".into(),
                name: n,
                kind: "library".into(),
            });
        }
    }
}

// ---- editing -------------------------------------------------------------------

/// Rewrite the project name and language level in a Cargo / Gradle build
/// file's text, keeping everything else (comments, layout) as it was.
/// Returns the new text for `file` (settings vs build file for Gradle).
pub fn apply_edits(
    model: &ProjectModel,
    name: &str,
    level: &str,
) -> Result<Vec<(PathBuf, String)>, String> {
    let root = &model.root;
    let read = |p: &Path| std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()));
    let mut out = Vec::new();
    match model.build {
        BuildSystem::Cargo => {
            let path = root.join("Cargo.toml");
            let text = read(&path)?;
            let mut new = text.clone();
            if name != model.name {
                new = set_toml_key(&new, "package", "name", name)
                    .ok_or("Cargo.toml has no [package] name to rename (workspace root)")?;
            }
            if level != model.language_level {
                new = set_toml_key(&new, "package", "edition", level)
                    .or_else(|| set_toml_key(&new, "workspace.package", "edition", level))
                    .ok_or("Cargo.toml has no edition key to change")?;
            }
            if new != text {
                out.push((path, new));
            }
        }
        BuildSystem::Gradle => {
            if name != model.name {
                let path = ["settings.gradle.kts", "settings.gradle"]
                    .iter()
                    .map(|f| root.join(f))
                    .find(|p| p.is_file())
                    .ok_or("No settings.gradle(.kts) to rename the project in")?;
                let text = read(&path)?;
                let new = replace_line(&text, "rootProject.name", |l| {
                    let old = crate::run::first_quoted(l)?;
                    Some(l.replacen(&old, name, 1))
                })
                .ok_or("settings.gradle has no rootProject.name line")?;
                out.push((path, new));
            }
            if level != model.language_level {
                let path = model.build_file.clone().ok_or("No build.gradle(.kts)")?;
                let catalog = root.join("gradle/libs.versions.toml");
                let text = read(&path)?;
                let direct = replace_line(&text, "jvmToolchain(", |l| {
                    let i = l.find("jvmToolchain(")? + "jvmToolchain(".len();
                    let digits = l[i..].chars().take_while(char::is_ascii_digit).count();
                    (digits > 0).then(|| format!("{}{level}{}", &l[..i], &l[i + digits..]))
                });
                if let Some(new) = direct {
                    out.push((path, new));
                } else if text.contains("jvmToolchain(libs.versions.") && catalog.is_file() {
                    let alias = text
                        .split("jvmToolchain(libs.versions.")
                        .nth(1)
                        .and_then(|a| a.split(['.', ')']).next())
                        .unwrap_or("jdk")
                        .to_owned();
                    let ctext = read(&catalog)?;
                    let new = set_toml_key(&ctext, "versions", &alias, level)
                        .ok_or("libs.versions.toml has no JDK version to change")?;
                    out.push((catalog, new));
                } else {
                    return Err("No jvmToolchain(…) in the build file to change".into());
                }
            }
        }
        _ => return Err("Editing is supported for Cargo and Gradle projects".into()),
    }
    Ok(out)
}

/// Set `key = "value"` inside `[section]` of TOML text, line-based.
fn set_toml_key(text: &str, section: &str, key: &str, value: &str) -> Option<String> {
    let mut in_section = false;
    let mut done = false;
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let t = line.trim();
        if t.starts_with('[') {
            in_section = t.trim_start_matches('[').trim_end_matches(']').trim() == section;
        } else if in_section
            && !done
            && t.split('=').next().map(str::trim) == Some(key)
            && t.contains('=')
        {
            let indent = &line[..line.len() - line.trim_start().len()];
            let eol = if line.ends_with("\r\n") {
                "\r\n"
            } else if line.ends_with('\n') {
                "\n"
            } else {
                ""
            };
            out.push_str(&format!("{indent}{key} = \"{value}\"{eol}"));
            done = true;
            continue;
        }
        out.push_str(line);
    }
    done.then_some(out)
}

fn replace_line(text: &str, needle: &str, f: impl Fn(&str) -> Option<String>) -> Option<String> {
    let mut done = false;
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        if !done && line.contains(needle) {
            let (body, eol) = match line.strip_suffix('\n') {
                Some(b) => (b, "\n"),
                None => (line, ""),
            };
            if let Some(new) = f(body) {
                out.push_str(&new);
                out.push_str(eol);
                done = true;
                continue;
            }
        }
        out.push_str(line);
    }
    done.then_some(out)
}

// ---- SDKs ------------------------------------------------------------------------

/// A toolchain found on PATH.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sdk {
    pub name: &'static str,
    pub path: Option<String>,
    pub version: String,
}

/// Tools listed on the SDKs page: (display name, executable, version flag).
pub const SDK_TOOLS: [(&str, &str, &str); 14] = [
    ("Rust compiler", "rustc", "--version"),
    ("Cargo", "cargo", "--version"),
    ("rust-analyzer", "rust-analyzer", "--version"),
    ("Java", "java", "-version"),
    ("Kotlin compiler", "kotlinc", "-version"),
    ("Gradle", "gradle", "--version"),
    ("Maven", "mvn", "--version"),
    ("Node.js", "node", "--version"),
    ("Python", "python3", "--version"),
    ("uv", "uv", "--version"),
    ("Go", "go", "version"),
    ("CMake", "cmake", "--version"),
    ("Git", "git", "--version"),
    ("LLDB DAP", "lldb-dap", "--version"),
];

/// First non-empty line of a version banner, minus "Gradle"/"openjdk" noise.
pub fn version_line(output: &str) -> String {
    output
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.chars().all(|c| c == '-'))
        .unwrap_or_default()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("daedalus-structure-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn write(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[test]
    fn cargo_workspace_modules_libraries_and_artifacts() {
        let d = tmp("cargo");
        write(
            &d,
            "Cargo.toml",
            "[workspace]\nmembers = [\"crates/*\"]\n\n[workspace.package]\nedition = \"2024\"\n\n[workspace.dependencies]\nserde = { version = \"1\", features = [\"derive\"] }\n",
        );
        write(
            &d,
            "crates/core/Cargo.toml",
            "[package]\nname = \"maze-core\"\nedition.workspace = true\n\n[dependencies]\nserde.workspace = true\nropey = \"1.6\"\n\n[dev-dependencies]\nlocal = { path = \"../x\" }\n",
        );
        write(&d, "crates/core/src/lib.rs", "");
        write(
            &d,
            "crates/app/Cargo.toml",
            "[package]\nname = \"maze\"\nedition = \"2021\"\n",
        );
        write(&d, "crates/app/src/main.rs", "fn main() {}");
        write(&d, "crates/app/src/bin/gen.rs", "fn main() {}");
        let m = inspect(&d);
        assert_eq!(m.build, BuildSystem::Cargo);
        assert_eq!(m.language, "Rust");
        assert_eq!(
            m.modules
                .iter()
                .map(|m| m.name.as_str())
                .collect::<Vec<_>>(),
            ["maze", "maze-core"]
        );
        assert_eq!(m.language_level, "2024", "workspace edition for the root");
        let libs: Vec<_> = m
            .libraries
            .iter()
            .map(|l| (l.name.as_str(), l.version.as_str(), l.scope.as_str()))
            .collect();
        assert_eq!(
            libs,
            [
                ("ropey", "1.6", "compile"),
                ("serde", "1", "compile"),
                ("local", "path: ../x", "dev")
            ]
        );
        let arts: Vec<_> = m
            .artifacts
            .iter()
            .map(|a| (a.name.as_str(), a.kind.as_str()))
            .collect();
        assert_eq!(
            arts,
            [
                ("maze", "binary"),
                ("gen", "binary"),
                ("maze_core", "library")
            ]
        );
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn edits_cargo_name_and_edition_in_place() {
        let d = tmp("cargo-edit");
        let text = "# comment kept\n[package]\nname = \"maze\"   # inline\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\nname = \"not this\"\n";
        write(&d, "Cargo.toml", text);
        let m = inspect(&d);
        assert_eq!(
            (m.name.as_str(), m.language_level.as_str()),
            ("maze", "2021")
        );
        assert!(m.editable());
        let edits = apply_edits(&m, "labyrinth", "2024").unwrap();
        assert_eq!(edits.len(), 1);
        assert_eq!(
            edits[0].1,
            "# comment kept\n[package]\nname = \"labyrinth\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nname = \"not this\"\n"
        );
        assert!(apply_edits(&m, "maze", "2021").unwrap().is_empty());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn gradle_modules_catalog_and_toolchain_edit() {
        let d = tmp("gradle");
        write(
            &d,
            "settings.gradle.kts",
            "rootProject.name = \"labyrinth-core\"\ninclude(\"renderer\", \":cli\")\n",
        );
        write(
            &d,
            "gradle/libs.versions.toml",
            "[versions]\njdk = \"21\"\njunit = \"5.11.3\"\n\n[libraries]\njunit-jupiter = { module = \"org.junit.jupiter:junit-jupiter\", version.ref = \"junit\" }\nokio = \"com.squareup.okio:okio:3.9.0\"\n",
        );
        write(
            &d,
            "build.gradle.kts",
            "plugins { application }\nkotlin { jvmToolchain(libs.versions.jdk.get().toInt()) }\ndependencies {\n    implementation(libs.okio)\n    testImplementation(libs.junit.jupiter)\n    testImplementation(kotlin(\"test\"))\n}\n",
        );
        write(
            &d,
            "renderer/build.gradle.kts",
            "dependencies {\n    implementation(\"org.lwjgl:lwjgl:3.3.4\")\n}\n",
        );
        let m = inspect(&d);
        assert_eq!(m.name, "labyrinth-core");
        assert_eq!(m.language, "Kotlin");
        assert_eq!(m.language_level, "21");
        assert_eq!(
            m.modules
                .iter()
                .map(|m| m.name.as_str())
                .collect::<Vec<_>>(),
            ["labyrinth-core", "renderer"],
            "cli has no build file"
        );
        let libs: Vec<_> = m
            .libraries
            .iter()
            .map(|l| (l.name.as_str(), l.version.as_str()))
            .collect();
        assert_eq!(
            libs,
            [
                ("com.squareup.okio:okio", "3.9.0"),
                ("org.junit.jupiter:junit-jupiter", "5.11.3"),
                ("kotlin-test", ""),
                ("org.lwjgl:lwjgl", "3.3.4")
            ]
        );
        let edits = apply_edits(&m, "maze", "17").unwrap();
        assert_eq!(edits.len(), 2);
        assert!(edits[0].0.ends_with("settings.gradle.kts"));
        assert!(edits[0].1.starts_with("rootProject.name = \"maze\"\n"));
        assert!(edits[1].0.ends_with("libs.versions.toml"));
        assert!(edits[1].1.contains("jdk = \"17\"\njunit"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn other_build_systems() {
        let d = tmp("go");
        write(
            &d,
            "go.mod",
            "module example.com/thread\n\ngo 1.23\n\nrequire (\n\tgithub.com/a/b v1.2.0\n\tgolang.org/x/c v0.1.0 // indirect\n)\n",
        );
        let m = inspect(&d);
        assert_eq!(
            (m.name.as_str(), m.language_level.as_str()),
            ("example.com/thread", "1.23")
        );
        assert_eq!(m.libraries.len(), 2);
        assert_eq!(m.libraries[1].scope, "indirect");
        assert_eq!(describe(&d), "Go · Go modules");
        let _ = std::fs::remove_dir_all(d);

        let d = tmp("maven");
        write(
            &d,
            "pom.xml",
            "<project><parent><artifactId>p</artifactId></parent><artifactId>ariadne</artifactId><properties><maven.compiler.release>21</maven.compiler.release></properties><dependencies><dependency><groupId>org.junit</groupId><artifactId>junit</artifactId><version>5</version><scope>test</scope></dependency></dependencies></project>",
        );
        let m = inspect(&d);
        assert_eq!(
            (m.name.as_str(), m.language_level.as_str()),
            ("ariadne", "21")
        );
        assert_eq!(m.libraries[0].name, "org.junit:junit");
        assert_eq!(m.libraries[0].scope, "test");
        assert!(!m.editable());
        let _ = std::fs::remove_dir_all(d);

        let d = tmp("py");
        write(
            &d,
            "pyproject.toml",
            "[project]\nname = \"thread\"\nrequires-python = \">=3.13\"\ndependencies = [\"numpy>=2\"]\n[dependency-groups]\ndev = [\"pytest>=8\"]\n",
        );
        let m = inspect(&d);
        assert_eq!(m.language_level, ">=3.13");
        assert_eq!(
            m.libraries
                .iter()
                .map(|l| (l.name.as_str(), l.version.as_str(), l.scope.as_str()))
                .collect::<Vec<_>>(),
            [("numpy", ">=2", "main"), ("pytest", ">=8", "dev")]
        );
        let _ = std::fs::remove_dir_all(d);

        assert_eq!(describe(&tmp("none")), "No build system");
    }

    #[test]
    fn version_banner() {
        assert_eq!(version_line("\n------\nGradle 8.10\n"), "Gradle 8.10");
        assert_eq!(
            version_line("rustc 1.90.0 (abc 2025)\n"),
            "rustc 1.90.0 (abc 2025)"
        );
    }
}
