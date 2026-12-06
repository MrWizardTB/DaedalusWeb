//! Plugins: the integrations Daedalus drives — language servers, debug
//! adapters, build tools and the bundled engines — with what was found on
//! this machine. Nothing is downloaded by the IDE itself: Install types the
//! documented install command into a Terminal tab for the user to run.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::dap::AdapterKind;
use crate::language::Language;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PluginCategory {
    Languages,
    /// Shared plugins (DaedalusPlugins), by pack.
    Web,
    Mobile,
    Java,
    DevOps,
    Debugging,
    VersionControl,
    BuildTools,
    Formatters,
    Linters,
    Testing,
    Database,
    Profiling,
    /// Shared plugins from a pack the IDE does not know.
    Other,
    Daedalus,
}

impl PluginCategory {
    pub const ALL: [Self; 15] = [
        Self::Languages,
        Self::Web,
        Self::Mobile,
        Self::Java,
        Self::DevOps,
        Self::Debugging,
        Self::VersionControl,
        Self::BuildTools,
        Self::Formatters,
        Self::Linters,
        Self::Testing,
        Self::Database,
        Self::Profiling,
        Self::Other,
        Self::Daedalus,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Languages => "Languages",
            Self::Debugging => "Debugging",
            Self::VersionControl => "Version control",
            Self::BuildTools => "Build tools",
            Self::Formatters => "Formatters",
            Self::Linters => "Linters",
            Self::Testing => "Testing",
            Self::Database => "Database",
            Self::Profiling => "Profiling",
            Self::Web => "Web",
            Self::Mobile => "Mobile",
            Self::Java => "Java",
            Self::DevOps => "DevOps",
            Self::Other => "Other plugins",
            Self::Daedalus => "Built in",
        }
    }
}

/// The Live Edit plugin's id: built into every edition, on until it is
/// switched off in Plugins.
pub const LIVE_EDIT: &str = "live-edit";

/// How a plugin is detected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Probe {
    /// Compiled into the IDE.
    Bundled,
    /// A language server for this family (see [`crate::lsp::candidates`]).
    Lsp(Language),
    /// A debug adapter (see [`crate::dap::find_adapter`]).
    Adapter(AdapterKind),
    /// The first executable found on PATH (or a toolchain bin directory).
    Exe(&'static [&'static str]),
    /// The `n`th shared plugin ([`crate::shared_plugins::get`]).
    Shared(u16),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PluginDef {
    pub id: &'static str,
    pub name: &'static str,
    pub vendor: &'static str,
    pub category: PluginCategory,
    pub description: &'static str,
    pub probe: Probe,
    /// Shell command that installs it; empty when there is no one-liner.
    pub install: &'static str,
    /// What to do when there is no install command (or in addition to it).
    pub note: &'static str,
    /// Badge: a `languages/` icon stem, or empty for the plugin icon.
    pub badge: &'static str,
}

impl PluginDef {
    /// Language servers and debug adapters can be switched off.
    pub fn can_disable(&self) -> bool {
        matches!(
            self.probe,
            Probe::Lsp(_) | Probe::Adapter(_) | Probe::Shared(_)
        ) || self.id == LIVE_EDIT
    }

    /// The shared plugin behind this row, if it is one.
    pub fn shared(&self) -> Option<&'static crate::shared_plugins::Plugin> {
        match self.probe {
            Probe::Shared(n) => crate::shared_plugins::get(n as usize),
            _ => None,
        }
    }
}

macro_rules! lsp {
    ($id:literal, $name:literal, $lang:expr, $desc:literal, $install:literal, $note:literal, $badge:literal) => {
        PluginDef {
            id: $id,
            name: $name,
            vendor: "language server",
            category: PluginCategory::Languages,
            description: $desc,
            probe: Probe::Lsp($lang),
            install: $install,
            note: $note,
            badge: $badge,
        }
    };
}

/// Every integration, in display order: the built-in languages' servers,
/// then the server-only languages (see [`crate::more_languages`]), then
/// the rest.
pub fn catalog() -> &'static [PluginDef] {
    // One filtered list per edition id (0 = all languages); the binary only
    // ever builds its own, unit tests switch editions.
    static BY_EDITION: [std::sync::OnceLock<Vec<PluginDef>>; 256] =
        [const { std::sync::OnceLock::new() }; 256];
    BY_EDITION[crate::edition::language_edition_id() as usize].get_or_init(|| {
        let fixed = fixed_catalog();
        let split = fixed
            .iter()
            .position(|p| p.category != PluginCategory::Languages)
            .unwrap_or(fixed.len());
        let mut all = fixed[..split].to_vec();
        all.extend(Language::every().filter_map(extra_plugin));
        let tools_at = fixed
            .iter()
            .position(|p| p.category == PluginCategory::Database)
            .unwrap_or(fixed.len());
        all.extend_from_slice(&fixed[split..tools_at]);
        all.extend(crate::dev_tools::TOOLS.iter().map(dev_tool_plugin));
        all.extend_from_slice(&fixed[tools_at..]);
        all.retain(in_edition);
        // Shared plugins are already this edition's; skip an id the IDE
        // itself uses.
        for def in shared_plugins() {
            if !all.iter().any(|p| p.id == def.id) {
                all.push(def);
            }
        }
        all
    })
}

/// The languages a tool (not a language server) serves; empty = every
/// edition (git, the sampler).
fn tool_languages(def: &PluginDef) -> &'static [Language] {
    use Language::*;
    const NATIVE: &[Language] = &[C, Cpp, Rust, Go];
    const JVM: &[Language] = &[Java, Kotlin];
    const WEB: &[Language] = &[JavaScript, TypeScript, Html, Css, Scss, Less, Vue, Svelte];
    match def.probe {
        Probe::Lsp(_) | Probe::Shared(_) => &[],
        Probe::Adapter(AdapterKind::Gdb | AdapterKind::LldbDap) => NATIVE,
        Probe::Adapter(AdapterKind::Debugpy) => &[Python],
        Probe::Exe(_) | Probe::Bundled => match def.id {
            "build-cargo" => &[Rust],
            "build-gradle" | "build-maven" | "prof-jvm" => JVM,
            "build-go" => &[Go],
            "build-npm" => WEB,
            "build-uv" => &[Python],
            _ => &[],
        },
    }
}

/// Whether `def` belongs to this edition: a language server, debugger or
/// build tool shows only where its languages do (no gdb or clangd in the
/// Java edition), SQLite only where the Database window is mounted.
pub fn in_edition(def: &PluginDef) -> bool {
    if let Some(t) = crate::dev_tools::find(def.id) {
        return t
            .languages
            .iter()
            .any(|l| crate::edition::offers_language(l));
    }
    if def.id == "db-sqlite" {
        return crate::WindowId::Database.in_edition();
    }
    if let Probe::Lsp(l) = def.probe {
        // clangd serves C and C++; the TypeScript server serves JavaScript.
        return crate::lsp::family_in_edition(l);
    }
    let langs = tool_languages(def);
    langs.is_empty() || crate::edition::allows_any(langs)
}

/// The Plugins rows for the shared plugins this edition shows. Built once
/// per run, so their strings are leaked to get the `'static` lifetime.
fn shared_plugins() -> Vec<PluginDef> {
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    crate::shared_plugins::visible()
        .enumerate()
        .take(u16::MAX as usize)
        .map(|(n, p)| PluginDef {
            id: leak(p.id.clone()),
            name: leak(p.name.clone()),
            vendor: leak(if p.group.is_empty() {
                p.kind().to_owned()
            } else {
                format!("{} · {}", p.kind(), p.group)
            }),
            category: match p.pack.as_str() {
                "languages" => PluginCategory::Languages,
                "web" => PluginCategory::Web,
                "mobile" => PluginCategory::Mobile,
                "java" => PluginCategory::Java,
                "devops" => PluginCategory::DevOps,
                "databases" => PluginCategory::Database,
                _ => PluginCategory::Other,
            },
            description: leak(p.description.clone()),
            probe: Probe::Shared(n as u16),
            install: leak(p.install_command().to_owned()),
            note: leak(p.note.clone()),
            badge: "",
        })
        .collect()
}

/// The shared plugins the project at `root` uses (from their marker
/// files). Reads a few small files; call it off the UI thread.
pub fn used_in(root: &Path) -> Vec<String> {
    crate::shared_plugins::visible()
        .filter(|p| p.used_in(root))
        .map(|p| p.id.clone())
        .collect()
}

/// The Plugins row for a formatter, linter or test runner.
fn dev_tool_plugin(t: &'static crate::dev_tools::DevTool) -> PluginDef {
    use crate::dev_tools::ToolKind;
    let (category, vendor) = match t.kind {
        ToolKind::Formatter => (PluginCategory::Formatters, "formatter"),
        ToolKind::Linter => (PluginCategory::Linters, "linter"),
        ToolKind::TestRunner => (PluginCategory::Testing, "test runner"),
    };
    PluginDef {
        id: t.id,
        name: t.name,
        vendor,
        category,
        description: t.description,
        probe: Probe::Exe(t.exes),
        install: t.install,
        note: t.note,
        badge: t.badge,
    }
}

/// What a dev tool is used by ("Code › Reformat File", …), for its details.
pub fn used_by(def: &PluginDef) -> Vec<&'static str> {
    let Some(t) = crate::dev_tools::find(def.id) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if !t.format.is_empty() {
        out.push("Code › Reformat File (Ctrl+Alt+L)");
    }
    if t.lint.is_some() {
        out.push("Code › Lint Project");
    }
    if t.test.is_some() {
        out.push("Run › Test Project");
    }
    out
}

/// The Plugins row for a server-only language. Built once per run, so
/// its strings are leaked to get the catalog's `'static` lifetime.
fn extra_plugin(lang: Language) -> Option<PluginDef> {
    let l = lang.extra()?;
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    let how = format!(
        "Built-in support from Daedalus Basic. For more, install it yourself: {}",
        crate::servers::recipe(lang).describe()
    );
    let note = if l.note.is_empty() {
        how
    } else {
        format!("{how} {}", l.note)
    };
    Some(PluginDef {
        id: leak(format!("lsp-{}", l.id)),
        name: leak(format!("{} ({})", l.name, l.server)),
        vendor: "language server",
        category: PluginCategory::Languages,
        description: leak(format!(
            "Completion, hover, go to definition and diagnostics for {} from {} ({}). No syntax colouring yet.",
            l.name, l.server, l.home
        )),
        probe: Probe::Lsp(lang),
        install: "",
        note: leak(note),
        badge: l.badge,
    })
}

fn fixed_catalog() -> &'static [PluginDef] {
    use PluginCategory::*;
    const C: &[PluginDef] = &[
        lsp!(
            "lsp-rust",
            "Rust (rust-analyzer)",
            Language::Rust,
            "Completion, hover, go to definition and diagnostics for Cargo projects.",
            "rustup component add rust-analyzer",
            "",
            "rust"
        ),
        lsp!(
            "lsp-kotlin",
            "Kotlin Language Server",
            Language::Kotlin,
            "Completion and diagnostics for Kotlin and Gradle Kotlin scripts.",
            "",
            "Install kotlin-language-server or kotlin-lsp yourself and put it on PATH; select it in Settings › Language Servers. Daedalus Basic is the default.",
            "kotlin"
        ),
        lsp!(
            "lsp-java",
            "Java (Eclipse JDT LS)",
            Language::Java,
            "Completion, navigation and compiler diagnostics for Maven and Gradle projects.",
            "",
            "Install Eclipse JDT LS (jdtls, needs Java 21) yourself and put it on PATH; select it in Settings › Language Servers. Daedalus Basic is the default.",
            "java"
        ),
        lsp!(
            "lsp-python",
            "Python (basedpyright)",
            Language::Python,
            "Type checking as you type; also uses pyright, pylsp or ruff when installed.",
            "pip install --user basedpyright",
            "",
            "python"
        ),
        lsp!(
            "lsp-typescript",
            "TypeScript & JavaScript",
            Language::TypeScript,
            "TypeScript 7's own server (tsc --lsp) for .ts, .tsx, .js and .jsx; typescript-language-server for older TypeScript.",
            "npm i -g typescript typescript-language-server",
            "",
            "typescript"
        ),
        lsp!(
            "lsp-go",
            "Go (gopls)",
            Language::Go,
            "The official Go language server: completion, navigation, vet diagnostics.",
            "go install golang.org/x/tools/gopls@latest",
            "",
            "go"
        ),
        lsp!(
            "lsp-cpp",
            "C & C++ (clangd)",
            Language::Cpp,
            "clangd with background indexing; reads compile_commands.json.",
            "",
            "Install clangd from your package manager; select it in Settings › Language Servers. Daedalus Basic is the default.",
            "cpp"
        ),
        lsp!(
            "lsp-shell",
            "Bash Language Server",
            Language::Shell,
            "Completion, hover documentation and shellcheck diagnostics for shell scripts.",
            "npm i -g bash-language-server",
            "",
            "shell"
        ),
        lsp!(
            "lsp-json",
            "JSON Language Server",
            Language::Json,
            "Validation and completion for JSON files with schemas.",
            "npm i -g vscode-langservers-extracted",
            "",
            "json"
        ),
        lsp!(
            "lsp-html",
            "HTML Language Server",
            Language::Html,
            "Tag and attribute completion, hover docs, formatting and the CSS/JS inside pages.",
            "npm install vscode-langservers-extracted",
            "",
            "html"
        ),
        lsp!(
            "lsp-css",
            "CSS / SCSS / Less Language Server",
            Language::Css,
            "Property and value completion, colour and syntax checks, hover docs for CSS, SCSS and Less.",
            "npm install vscode-langservers-extracted",
            "",
            "css"
        ),
        lsp!(
            "lsp-vue",
            "Vue (Volar)",
            Language::Vue,
            "Completion and checks for Vue single-file components: template, script and style.",
            "npm install typescript @vue/language-server@2",
            "",
            "javascript"
        ),
        lsp!(
            "lsp-svelte",
            "Svelte Language Server",
            Language::Svelte,
            "Completion, hover and diagnostics for Svelte components.",
            "npm install typescript svelte-language-server",
            "",
            "javascript"
        ),
        lsp!(
            "lsp-toml",
            "TOML (taplo)",
            Language::Toml,
            "Formatting, validation and completion for TOML, including Cargo.toml.",
            "cargo install taplo-cli --locked --features lsp",
            "",
            ""
        ),
        lsp!(
            "lsp-markdown",
            "Markdown (marksman)",
            Language::Markdown,
            "Document outline, link completion and broken-link diagnostics.",
            "",
            "Install marksman from its GitHub releases and put it on PATH; select it in Settings › Language Servers. Daedalus Basic is the default.",
            "markdown"
        ),
        PluginDef {
            id: "dap-gdb",
            name: "GDB Debugger",
            vendor: "debug adapter",
            category: Debugging,
            description: "Native debugging of Rust, C, C++ and Go over DAP (gdb -i=dap, gdb 14 or newer).",
            probe: Probe::Adapter(AdapterKind::Gdb),
            install: "sudo apt install gdb",
            note: "",
            badge: "",
        },
        PluginDef {
            id: "dap-lldb",
            name: "LLDB Debugger",
            vendor: "debug adapter",
            category: Debugging,
            description: "lldb-dap, used for native programs when gdb is missing.",
            probe: Probe::Adapter(AdapterKind::LldbDap),
            install: "sudo apt install lldb",
            note: "",
            badge: "",
        },
        PluginDef {
            id: "dap-debugpy",
            name: "Python Debugger (debugpy)",
            vendor: "debug adapter",
            category: Debugging,
            description: "Breakpoints, stepping and variables for Python run configurations.",
            probe: Probe::Adapter(AdapterKind::Debugpy),
            install: "pip install --user debugpy",
            note: "",
            badge: "python",
        },
        PluginDef {
            id: "vcs-git",
            name: "Git",
            vendor: "bundled",
            category: VersionControl,
            description: "Status, diff, commit, branches and log through libgit2 — no git binary needed.",
            probe: Probe::Bundled,
            install: "",
            note: "",
            badge: "",
        },
        PluginDef {
            id: "vcs-git-cli",
            name: "Git command line",
            vendor: "tool",
            category: VersionControl,
            description: "Used for clone, fetch, pull and push so your credential helpers and SSH keys apply.",
            probe: Probe::Exe(&["git"]),
            install: "sudo apt install git",
            note: "",
            badge: "",
        },
        PluginDef {
            id: "build-cargo",
            name: "Cargo",
            vendor: "build tool",
            category: BuildTools,
            description: "Run, test and debug Rust projects.",
            probe: Probe::Exe(&["cargo"]),
            install: "",
            note: "Install Rust with rustup (https://rustup.rs).",
            badge: "rust",
        },
        PluginDef {
            id: "build-gradle",
            name: "Gradle",
            vendor: "build tool",
            category: BuildTools,
            description: "Gradle tool window and run configurations; projects with ./gradlew use the wrapper instead.",
            probe: Probe::Exe(&["gradle"]),
            install: "sudo apt install gradle",
            note: "",
            badge: "gradle",
        },
        PluginDef {
            id: "build-maven",
            name: "Maven",
            vendor: "build tool",
            category: BuildTools,
            description: "Maven tool window (Ctrl+Alt+M) and run configurations for pom.xml projects; ./mvnw is used when present.",
            probe: Probe::Exe(&["mvn"]),
            install: "sudo apt install maven",
            note: "",
            badge: "java",
        },
        PluginDef {
            id: "build-go",
            name: "Go toolchain",
            vendor: "build tool",
            category: BuildTools,
            description: "go run, go test and debug builds for Go modules.",
            probe: Probe::Exe(&["go"]),
            install: "sudo apt install golang-go",
            note: "",
            badge: "go",
        },
        PluginDef {
            id: "build-npm",
            name: "Node.js & npm",
            vendor: "build tool",
            category: BuildTools,
            description: "npm scripts as run configurations.",
            probe: Probe::Exe(&["npm"]),
            install: "sudo apt install nodejs npm",
            note: "",
            badge: "javascript",
        },
        PluginDef {
            id: "build-uv",
            name: "uv",
            vendor: "build tool",
            category: BuildTools,
            description: "Python projects: uv run and managed virtual environments.",
            probe: Probe::Exe(&["uv"]),
            install: "pip install --user uv",
            note: "",
            badge: "python",
        },
        PluginDef {
            id: "db-sqlite",
            name: "SQLite",
            vendor: "bundled",
            category: Database,
            description: "Database tool window: browse tables and run SQL on .db and .sqlite files.",
            probe: Probe::Bundled,
            install: "",
            note: "",
            badge: "sql",
        },
        PluginDef {
            id: "prof-sampler",
            name: "CPU & Memory Sampler",
            vendor: "bundled",
            category: Profiling,
            description: "Samples the running program from /proc: CPU, resident memory and threads.",
            probe: Probe::Bundled,
            install: "",
            note: "",
            badge: "",
        },
        PluginDef {
            id: "prof-jvm",
            name: "JVM Profiling (jcmd)",
            vendor: "tool",
            category: Profiling,
            description: "Thread dumps and heap usage for Java and Kotlin programs.",
            probe: Probe::Exe(&["jcmd"]),
            install: "sudo apt install openjdk-21-jdk-headless",
            note: "",
            badge: "java",
        },
        PluginDef {
            id: "daedalus-basic",
            name: "Daedalus Basic",
            vendor: "bundled",
            category: Daedalus,
            description: "The built-in language server for this edition's languages: outline, completion, go to definition, hover, references, rename and syntax errors. Nothing to download.",
            probe: Probe::Bundled,
            install: "",
            note: "",
            badge: "",
        },
        PluginDef {
            id: LIVE_EDIT,
            name: "Live Edit",
            vendor: "bundled",
            category: Daedalus,
            description: "Serves an HTML page or the project's web root on 127.0.0.1 and opens it in the browser, which follows your edits as you type: no save needed. Stylesheet changes apply in place without a reload. Ctrl+Shift+L, the toolbar's globe, or right-click an HTML file → Open In → Browser.",
            probe: Probe::Bundled,
            install: "",
            note: "",
            badge: "html",
        },
    ];
    C
}

/// The toolchain the one-click installer provides for this plugin itself
/// (Go for "build-go", Rust for rust-analyzer, …), if this edition offers it.
pub fn toolchain_for(def: &PluginDef) -> Option<crate::toolchains::Tool> {
    use crate::toolchains::{Tool, available};
    let tool = match def.id {
        "build-gradle" => Tool::Gradle,
        "build-go" => Tool::Go,
        "build-npm" => Tool::Node,
        "build-uv" => Tool::Python,
        "prof-jvm" => Tool::Jdk,
        _ if def.install.starts_with("rustup ") => Tool::Rust,
        _ => return None,
    };
    available().contains(&tool).then_some(tool)
}

/// The toolchain whose package manager this plugin's install command needs
/// (`go install` → Go, `npm` → Node.js, `pip` → Python), and the plugin that
/// shows whether it is there.
pub fn prerequisite(def: &PluginDef) -> Option<(crate::toolchains::Tool, &'static str)> {
    use crate::toolchains::{Tool, available};
    let i = def.install;
    let need = if i.starts_with("go install") {
        (Tool::Go, "build-go")
    } else if i.starts_with("npm ") {
        (Tool::Node, "build-npm")
    } else if i.starts_with("pip ") || i.starts_with("uv ") {
        (Tool::Python, "build-uv")
    } else if i.starts_with("cargo install") {
        (Tool::Rust, "build-cargo")
    } else {
        return None;
    };
    available().contains(&need.0).then_some(need)
}

pub fn find(id: &str) -> Option<&'static PluginDef> {
    catalog().iter().find(|p| p.id == id)
}

/// The plugin that provides the language server for `lang`, if any.
pub fn lsp_plugin(lang: Language) -> Option<&'static PluginDef> {
    let family = lang.server_family();
    catalog().iter().find(|p| p.probe == Probe::Lsp(family))
}

/// What a scan found for one plugin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Detected {
    Bundled,
    Found {
        path: PathBuf,
        /// First line of `--version`, when the tool answers quickly.
        version: String,
    },
    Missing,
    /// A library or hosted service: added to a project or used online,
    /// not installed on this machine.
    NotInstalled,
}

impl Detected {
    pub fn installed(&self) -> bool {
        !matches!(self, Self::Missing | Self::NotInstalled)
    }
}

/// Probe one plugin (runs `--version`, so call it off the UI thread).
pub fn detect(def: &PluginDef) -> Detected {
    let found = |path: PathBuf| {
        let version = version_args(&path)
            .and_then(|args| version_line(&path, args, Duration::from_secs(3)))
            .unwrap_or_default();
        Detected::Found { path, version }
    };
    match def.probe {
        Probe::Bundled => Detected::Bundled,
        // The language's own servers, never the bundled Daedalus Basic
        // (it would show as "installed" at the IDE's own path).
        Probe::Lsp(lang) => crate::lsp::candidates(lang)
            .iter()
            .find_map(crate::lsp::locate_candidate)
            .map(found)
            .unwrap_or(Detected::Missing),
        Probe::Adapter(kind) => crate::dap::find_adapter(kind)
            .map(|(p, _)| found(p))
            .unwrap_or(Detected::Missing),
        Probe::Exe(names) => names
            .iter()
            .find_map(|n| crate::lsp::locate_exe(n))
            .map(found)
            .unwrap_or(Detected::Missing),
        // Only looked up, never run: a plugin file names the program.
        Probe::Shared(n) => match crate::shared_plugins::get(n as usize) {
            Some(p) if p.exes.is_empty() => Detected::NotInstalled,
            Some(p) => p
                .exes
                .iter()
                .find_map(|e| crate::lsp::locate_exe(e))
                .map(|path| Detected::Found {
                    path,
                    version: String::new(),
                })
                .unwrap_or(Detected::Missing),
            None => Detected::Missing,
        },
    }
}

/// Probe every plugin.
pub fn scan() -> Vec<(String, Detected)> {
    catalog()
        .iter()
        .map(|p| (p.id.to_owned(), detect(p)))
        .collect()
}

/// How to ask an executable for its version without starting a server.
/// Stdio-only servers (pyright, jdtls, the JSON server) are not asked.
fn version_args(path: &Path) -> Option<&'static [&'static str]> {
    let name = path.file_name()?.to_str()?;
    let name = name.strip_suffix(".exe").unwrap_or(name);
    Some(match name {
        "gopls" | "go" => &["version"],
        "rust-analyzer"
        | "clangd"
        | "taplo"
        | "marksman"
        | "typescript-language-server"
        | "bash-language-server"
        | "ruff"
        | "pylsp"
        | "gdb"
        | "lldb-dap"
        | "git"
        | "cargo"
        | "npm"
        | "uv"
        | "mvn"
        | "gradle" => &["--version"],
        "python3" => &[
            "-c",
            "import debugpy; print('debugpy', debugpy.__version__)",
        ],
        _ => return None,
    })
}

/// First non-empty output line of `program args`, or `None` on a timeout.
fn version_line(program: &Path, args: &[&str], timeout: Duration) -> Option<String> {
    let mut child = crate::lsp::tool_command(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < timeout => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut text = String::new();
    if let Some(mut out) = child.stdout.take() {
        let _ = out.read_to_string(&mut text);
    }
    if text.trim().is_empty()
        && let Some(mut err) = child.stderr.take()
    {
        let _ = err.read_to_string(&mut text);
    }
    let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    Some(line.chars().take(80).collect())
}

pub use crate::config::PluginsConfig;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PluginTab {
    #[default]
    All,
    Installed,
    Missing,
    /// Shared plugins the open project uses.
    Project,
}

/// The Plugins window.
#[derive(Clone, Debug, Default)]
pub struct PluginsView {
    /// Scan results by plugin id; `None` until the first scan finishes.
    pub detected: Option<Vec<(String, Detected)>>,
    pub scanning: bool,
    pub tab: PluginTab,
    pub category: Option<PluginCategory>,
    pub query: String,
    pub selected: Option<&'static str>,
    /// Shared plugins the open project uses, from the last scan.
    pub used: Vec<String>,
}

impl PluginsView {
    pub fn status(&self, id: &str) -> Option<&Detected> {
        self.detected
            .as_ref()?
            .iter()
            .find(|(i, _)| i == id)
            .map(|(_, d)| d)
    }

    fn passes_tab(&self, def: &PluginDef, tab: PluginTab) -> bool {
        match (tab, self.status(def.id)) {
            (PluginTab::All, _) => true,
            (PluginTab::Project, _) => self.is_used(def.id),
            (_, None | Some(Detected::NotInstalled)) => false,
            (PluginTab::Installed, Some(d)) => d.installed(),
            (PluginTab::Missing, Some(d)) => !d.installed(),
        }
    }

    /// Whether the open project uses this shared plugin.
    pub fn is_used(&self, id: &str) -> bool {
        self.used.iter().any(|u| u == id)
    }

    /// How many plugins a tab lists (ignoring category and search).
    pub fn count(&self, tab: PluginTab) -> usize {
        catalog().iter().filter(|p| self.passes_tab(p, tab)).count()
    }

    /// The plugins shown with the current tab, category and search.
    pub fn visible(&self) -> Vec<&'static PluginDef> {
        let q = self.query.trim().to_lowercase();
        catalog()
            .iter()
            .filter(|p| self.passes_tab(p, self.tab))
            .filter(|p| self.category.is_none_or(|c| c == p.category))
            .filter(|p| {
                q.is_empty()
                    || p.name.to_lowercase().contains(&q)
                    || p.description.to_lowercase().contains(&q)
                    || p.vendor.to_lowercase().contains(&q)
            })
            .collect()
    }
}

impl crate::state::AppState {
    pub(crate) fn plugin_action(&mut self, action: crate::command::PluginAction) {
        use crate::command::{Command, PluginAction};
        match action {
            PluginAction::Rescan => self.scan_plugins(),
            PluginAction::Tab(t) => self.plugins.tab = t,
            PluginAction::Category(c) => self.plugins.category = c,
            PluginAction::Query(q) => self.plugins.query = q,
            PluginAction::Select(id) => self.plugins.selected = find(&id).map(|p| p.id),
            PluginAction::Toggle(id) => {
                let Some(def) = find(&id).filter(|d| d.can_disable()) else {
                    return;
                };
                let disabled = &mut self.config.plugins.disabled;
                let now_enabled = if let Some(i) = disabled.iter().position(|d| d == def.id) {
                    disabled.remove(i);
                    true
                } else {
                    disabled.push(def.id.to_owned());
                    false
                };
                self.effects.push(Command::SaveConfig);
                if let Probe::Lsp(lang) = def.probe {
                    // Restart servers so only the enabled ones run.
                    if self.servers.contains_key(&lang) || now_enabled {
                        self.restart_servers();
                    }
                }
                self.report(
                    format!(
                        "{} {}",
                        def.name,
                        if now_enabled { "enabled" } else { "disabled" }
                    ),
                    false,
                );
            }
            PluginAction::Install(id) => {
                let Some(def) = find(&id) else { return };
                // The IDE never downloads language servers: say how to
                // get one; Daedalus Basic serves the language meanwhile.
                if let Probe::Lsp(lang) = def.probe
                    && def.install.is_empty()
                {
                    self.report(
                        format!(
                            "{}: {}",
                            lang.display_name(),
                            crate::servers::recipe(lang).describe()
                        ),
                        false,
                    );
                    return;
                }
                if def.install.is_empty() {
                    self.report(def.note, false);
                    return;
                }
                // Other tools (debuggers, build tools) are typed, not run:
                // the user reads the command and presses Enter.
                self.dialog = None;
                self.new_terminal_pub(None);
                let tid = self.terminals.sessions.last().map(|s| s.id);
                if let Some(tid) = tid {
                    self.effects.push(Command::TerminalInput {
                        id: tid,
                        bytes: def.install.as_bytes().to_vec(),
                    });
                }
                self.report(
                    format!("Press Enter in the Terminal to run: {}", def.install),
                    false,
                );
            }
            PluginAction::RunTask(id, n) => {
                let Some(task) = find(&id)
                    .and_then(PluginDef::shared)
                    .and_then(|p| p.tasks.get(n))
                else {
                    return;
                };
                if self.project.root.is_none() {
                    self.report(
                        "Open a project first: plugin commands run in its folder",
                        true,
                    );
                    return;
                }
                // The click is the explicit action: the command is typed
                // into a new Terminal tab in the project folder and run.
                self.dialog = None;
                self.new_terminal_pub(None);
                if let Some(tid) = self.terminals.sessions.last().map(|s| s.id) {
                    let mut bytes = task.run.clone().into_bytes();
                    bytes.push(b'\r');
                    self.effects.push(Command::TerminalInput { id: tid, bytes });
                }
                self.report(format!("{}: {}", task.name, task.run), false);
            }
            PluginAction::CopyInstall(id) => {
                if let Some(def) = find(&id) {
                    let text = if def.install.is_empty() {
                        def.note
                    } else {
                        def.install
                    };
                    self.clipboard_out = Some(text.to_owned());
                    self.report("Copied to the clipboard", false);
                }
            }
        }
    }

    pub(crate) fn scan_plugins(&mut self) {
        if !self.plugins.scanning {
            self.plugins.scanning = true;
            self.effects.push(crate::command::Command::ScanPlugins);
        }
    }

    pub(crate) fn plugins_scanned(&mut self, found: Vec<(String, Detected)>) {
        self.plugins.scanning = false;
        self.plugins.detected = Some(found);
    }

    pub(crate) fn plugins_used(&mut self, used: Vec<String>) {
        self.plugins.used = used;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_findable() {
        let mut ids: Vec<&str> = catalog().iter().map(|p| p.id).collect();
        ids.sort_unstable();
        let n = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), n);
        for p in catalog() {
            assert_eq!(find(p.id).map(|d| d.id), Some(p.id));
            assert!(
                !p.install.is_empty() || !p.note.is_empty() || p.probe == Probe::Bundled,
                "{} has no way to install",
                p.id
            );
        }
    }

    #[test]
    fn every_server_family_has_a_plugin() {
        // Shared code, exercised with every language.
        let _langs = crate::edition::all_languages();
        for lang in Language::every() {
            if !crate::lsp::candidates(lang).is_empty() {
                assert!(lsp_plugin(lang).is_some(), "{lang:?}");
            }
        }
        assert_eq!(
            lsp_plugin(Language::JavaScript).map(|p| p.id),
            Some("lsp-typescript")
        );
        assert_eq!(lsp_plugin(Language::C).map(|p| p.id), Some("lsp-cpp"));
    }

    #[test]
    fn filters_by_tab_category_and_query() {
        // Shared code, exercised with every language.
        let _langs = crate::edition::all_languages();
        let mut v = PluginsView::default();
        assert_eq!(v.visible().len(), catalog().len());
        assert_eq!(v.count(PluginTab::Installed), 0, "nothing before a scan");
        v.detected = Some(
            catalog()
                .iter()
                .map(|p| {
                    let d = if p.id == "lsp-go" {
                        Detected::Missing
                    } else {
                        Detected::Bundled
                    };
                    (p.id.to_owned(), d)
                })
                .collect(),
        );
        assert_eq!(v.count(PluginTab::Missing), 1);
        v.tab = PluginTab::Missing;
        assert_eq!(v.visible()[0].id, "lsp-go");
        v.tab = PluginTab::All;
        v.category = Some(PluginCategory::Debugging);
        assert!(
            v.visible()
                .iter()
                .all(|p| p.category == PluginCategory::Debugging)
        );
        v.category = None;
        v.query = "CLANGD".into();
        let found: Vec<&str> = v.visible().iter().map(|p| p.id).collect();
        assert_eq!(found.first(), Some(&"lsp-cpp"));
        assert!(v.visible().iter().all(|p| {
            (p.name.to_lowercase() + &p.description.to_lowercase()).contains("clangd")
        }));
    }

    #[test]
    fn shared_plugins_follow_the_edition() {
        crate::edition::as_edition("devops", || {
            let docker = find("docker").expect("Docker in DevOps");
            assert_eq!(docker.category, PluginCategory::DevOps);
            assert!(docker.shared().is_some_and(|p| !p.tasks.is_empty()));
            assert!(find("flutter").is_none());
        });
        crate::edition::as_edition("mobile", || {
            assert_eq!(
                find("flutter").map(|p| p.category),
                Some(PluginCategory::Mobile)
            );
        });
        crate::edition::as_edition("java", || {
            assert_eq!(
                find("spring-boot").map(|p| p.category),
                Some(PluginCategory::Java)
            );
            assert!(matches!(
                detect(find("spring-boot").unwrap()),
                Detected::NotInstalled
            ));
        });
    }

    #[test]
    fn plugin_file_types_colour_files_in_their_edition() {
        use crate::language::Language;
        crate::edition::as_edition("devops", || {
            let l = Language::from_path(Path::new("ci/Jenkinsfile"));
            assert_eq!(l, Language::PlainText, "Groovy is not a DevOps language");
            assert_eq!(
                Language::from_path(Path::new("site/top.sls")).display_name(),
                "YAML"
            );
        });
        crate::edition::as_edition("java", || {
            assert_eq!(
                Language::from_path(Path::new("Jenkinsfile")).display_name(),
                "Groovy"
            );
        });
    }

    #[test]
    fn running_a_task_types_it_into_a_terminal() {
        crate::edition::as_edition("devops", || {
            let mut s = crate::state::AppState::default();
            s.plugin_action(crate::command::PluginAction::RunTask("docker".into(), 0));
            assert!(s.terminals.sessions.is_empty(), "no project: nothing runs");
            s.project.root = Some(std::env::temp_dir());
            s.plugin_action(crate::command::PluginAction::RunTask("docker".into(), 0));
            assert_eq!(s.terminals.sessions.len(), 1);
            assert!(s.effects.iter().any(|e| matches!(
                e,
                crate::command::Command::TerminalInput { bytes, .. }
                    if bytes.ends_with(b"docker build -t app .\r")
            )));
        });
    }

    #[test]
    fn version_line_times_out_and_reads_output() {
        let sh = Path::new("/bin/sh");
        if !sh.exists() {
            return;
        }
        assert_eq!(
            version_line(sh, &["-c", "echo; echo 'tool 1.2'"], Duration::from_secs(3)).as_deref(),
            Some("tool 1.2")
        );
        let t = Instant::now();
        assert_eq!(
            version_line(sh, &["-c", "sleep 5"], Duration::from_millis(200)),
            None
        );
        assert!(t.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn config_round_trips() {
        let mut c = PluginsConfig::default();
        assert!(c.is_enabled("lsp-rust"));
        c.disabled.push("lsp-rust".into());
        assert!(!c.is_enabled("lsp-rust"));
    }
}
