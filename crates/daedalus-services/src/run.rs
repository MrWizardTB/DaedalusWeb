//! Run configurations and Run-console output handling.
//!
//! A [`RunConfig`] is what the Run/Debug Configurations dialog edits; it is
//! stored per project in `.daedalus/run.toml`. Projects without that file
//! get configurations [`detect`]ed from their build files. [`RunConfig::launch`]
//! turns a configuration into the concrete process to start, applying the
//! build settings (extra cargo args, Gradle wrapper / offline) at that point.

use crate::Language;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::Config;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RunKind {
    Cargo,
    Gradle,
    Maven,
    Npm,
    Go,
    Uv,
    /// Any executable with arguments.
    Shell,
}

impl RunKind {
    pub const ALL: [Self; 7] = [
        Self::Cargo,
        Self::Gradle,
        Self::Maven,
        Self::Npm,
        Self::Go,
        Self::Uv,
        Self::Shell,
    ];

    /// Whether this kind belongs to the edition: Cargo only where Rust is,
    /// Gradle and Maven only with the JVM languages, and so on. A shell
    /// command is any program, so every edition has it.
    pub fn in_edition(self) -> bool {
        use crate::Language::*;
        crate::edition::allows_any(match self {
            Self::Cargo => &[Rust],
            Self::Gradle | Self::Maven => &[Java, Kotlin],
            Self::Npm => &[JavaScript, TypeScript, Vue, Svelte],
            Self::Go => &[Go],
            Self::Uv => &[Python],
            Self::Shell => return true,
        })
    }

    /// The kinds this edition offers, in dialog order.
    pub fn offered() -> impl Iterator<Item = Self> {
        Self::ALL.into_iter().filter(|k| k.in_edition())
    }

    /// Group heading in the dialog's list.
    pub fn title(self) -> &'static str {
        match self {
            Self::Cargo => "Cargo",
            Self::Gradle => "Gradle",
            Self::Maven => "Maven",
            Self::Npm => "npm",
            Self::Go => "Go",
            Self::Uv => "Python (uv)",
            Self::Shell => "Shell command",
        }
    }

    /// Label of the `command` field for this kind.
    pub fn command_label(self) -> &'static str {
        match self {
            Self::Cargo => "Cargo command",
            Self::Gradle => "Tasks",
            Self::Maven => "Goals",
            Self::Npm => "Script",
            Self::Go => "Package",
            Self::Uv => "Command",
            Self::Shell => "Executable and arguments",
        }
    }

    /// Default `command` for a new configuration of this kind.
    pub fn default_command(self) -> &'static str {
        match self {
            Self::Cargo => "run",
            Self::Gradle => "run",
            Self::Maven => "compile exec:java",
            Self::Npm => "dev",
            Self::Go => ".",
            Self::Uv => "python main.py",
            Self::Shell => "",
        }
    }
}

/// Working directory placeholder, expanded at launch.
pub const PROJECT_DIR: &str = "$PROJECT_DIR$";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RunConfig {
    /// Shown in the toolbar pill and the Run tab chip.
    pub name: String,
    pub kind: RunKind,
    /// Kind-specific: cargo subcommand and flags, Gradle tasks, Maven goals,
    /// npm script, Go package, uv command, or the shell command line.
    pub command: String,
    /// Arguments for the program itself (after `--`, `--args=`, …).
    pub program_args: String,
    /// `$PROJECT_DIR$`-relative or absolute; empty means the project root.
    pub working_dir: String,
    /// `KEY=value` pairs separated by `;` or newlines.
    pub env: String,
    /// Save modified editors before starting.
    pub save_before_launch: bool,
    /// Bring the Run tool window forward on start.
    pub activate_tool_window: bool,
    /// Starting while this configuration runs restarts it instead of refusing.
    pub restart_if_running: bool,
    /// Run the program in a pseudo-terminal: prompts without a newline show
    /// at once and C/C++ stdio is line-buffered (stdout and stderr merge).
    /// Off: separate pipes, stderr in red.
    pub emulate_terminal: bool,
    /// Batch input: a file (`$PROJECT_DIR$`-relative or absolute) sent to the
    /// program's stdin, which is then closed. Empty: type input in the console.
    pub redirect_input: String,
    /// A dotenv file (`KEY=value` lines) loaded before [`RunConfig::env`],
    /// which overrides it. `$PROJECT_DIR$`-relative or absolute; empty: none.
    pub env_file: String,
    /// Steps run in the Run console before the program starts (for Run and
    /// for Debug); the launch is cancelled when one fails.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub before_launch: Vec<BeforeLaunch>,
}

/// A step before a configuration starts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum BeforeLaunch {
    /// Build › Build Project.
    Build,
    /// Another configuration of the project, by name (its own
    /// before-launch steps are not run, so chains cannot loop).
    RunConfig(String),
    /// A command line, run in the project root (macros expand).
    Command(String),
}

impl BeforeLaunch {
    /// Shown in the dialog's Before launch list.
    pub fn label(&self) -> String {
        match self {
            Self::Build => "Build Project".to_owned(),
            Self::RunConfig(name) => format!("Run “{name}”"),
            Self::Command(cmd) => format!("Run command: {cmd}"),
        }
    }
}

/// `$MACRO$`s a configuration may use in its command, arguments, working
/// directory, environment, environment file and input file, with what each
/// becomes.
pub const MACROS: &[(&str, &str)] = &[
    (PROJECT_DIR, "the project folder"),
    ("$PROJECT_NAME$", "the project folder's name"),
    ("$FILE$", "the active editor's file"),
    ("$FILE_DIR$", "the folder of the active editor's file"),
    ("$FILE_NAME$", "the active editor's file name"),
    (
        "$FILE_NAME_WITHOUT_EXTENSION$",
        "the active editor's file name without its extension",
    ),
    ("$USER_HOME$", "your home folder"),
];

/// What the file macros refer to at launch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Macros {
    /// The active editor's file, if there is one.
    pub file: Option<PathBuf>,
}

impl Macros {
    pub fn with_file(file: Option<PathBuf>) -> Self {
        Self { file }
    }

    /// `s` with every known macro replaced.
    ///
    /// # Errors
    ///
    /// A file macro without an active file, or `$USER_HOME$` without a
    /// home folder.
    pub fn expand(&self, s: &str, root: &Path) -> Result<String, String> {
        if !s.contains('$') {
            return Ok(s.to_owned());
        }
        let mut out = s.to_owned();
        for (name, _) in MACROS {
            if out.contains(name) {
                let value = self.value(name, root)?;
                out = out.replace(name, &value);
            }
        }
        Ok(out)
    }

    fn value(&self, name: &str, root: &Path) -> Result<String, String> {
        let lossy = |p: &Path| p.to_string_lossy().into_owned();
        let file = || {
            self.file
                .as_deref()
                .ok_or_else(|| format!("{name} needs a file open in the editor"))
        };
        Ok(match name {
            PROJECT_DIR => lossy(root),
            "$PROJECT_NAME$" => root
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            "$FILE$" => lossy(file()?),
            "$FILE_DIR$" => file()?.parent().map(lossy).unwrap_or_default(),
            "$FILE_NAME$" => file()?
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            "$FILE_NAME_WITHOUT_EXTENSION$" => file()?
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            "$USER_HOME$" => std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .map(|h| h.to_string_lossy().into_owned())
                .ok_or("$USER_HOME$: no home folder is set")?,
            other => other.to_owned(),
        })
    }

    /// [`Macros::expand`] over each argument.
    ///
    /// # Errors
    ///
    /// As [`Macros::expand`].
    pub fn expand_all(&self, args: Vec<String>, root: &Path) -> Result<Vec<String>, String> {
        args.into_iter().map(|a| self.expand(&a, root)).collect()
    }
}

/// A `$PROJECT_DIR$`-relative, relative or absolute path setting.
fn resolve_path(value: &str, root: &Path) -> PathBuf {
    let expanded = match value.strip_prefix(PROJECT_DIR) {
        Some(rest) => root.join(rest.trim_start_matches(['/', '\\'])),
        None => PathBuf::from(value),
    };
    if expanded.is_absolute() {
        expanded
    } else {
        root.join(expanded)
    }
}

/// Parse a dotenv file: `KEY=value` lines, optional `export `, `#`
/// comments, and values in single or double quotes.
///
/// # Errors
///
/// A line that is not `KEY=value` (with its line number).
pub fn parse_env_file(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line);
        let Some((k, v)) = line.split_once('=') else {
            return Err(format!("Line {}: expected KEY=value", n + 1));
        };
        let k = k.trim();
        if k.is_empty() || k.contains(char::is_whitespace) {
            return Err(format!("Line {}: bad variable name “{k}”", n + 1));
        }
        let v = v.trim();
        let v = match (v.chars().next(), v.chars().last()) {
            (Some(q @ ('"' | '\'')), Some(e)) if v.len() >= 2 && q == e => &v[1..v.len() - 1],
            // An unquoted value ends at an inline comment.
            _ => v.split(" #").next().unwrap_or(v).trim_end(),
        };
        out.push((k.to_owned(), v.to_owned()));
    }
    Ok(out)
}

impl Default for RunConfig {
    fn default() -> Self {
        Self::new("Unnamed", RunKind::Shell)
    }
}

impl RunConfig {
    pub fn new(name: impl Into<String>, kind: RunKind) -> Self {
        Self {
            name: name.into(),
            kind,
            command: kind.default_command().into(),
            program_args: String::new(),
            working_dir: PROJECT_DIR.into(),
            env: String::new(),
            save_before_launch: true,
            activate_tool_window: true,
            restart_if_running: false,
            emulate_terminal: true,
            redirect_input: String::new(),
            env_file: String::new(),
            before_launch: Vec::new(),
        }
    }

    /// The environment for a launch: the environment file's variables,
    /// then [`RunConfig::env`] (which wins), macros expanded.
    ///
    /// # Errors
    ///
    /// A missing or malformed environment file, a bad `env` entry, or a
    /// macro that cannot be expanded.
    pub fn env_pairs(&self, root: &Path, macros: &Macros) -> Result<Vec<(String, String)>, String> {
        let mut pairs = Vec::new();
        let file = self.env_file.trim();
        if !file.is_empty() {
            let path = resolve_path(&macros.expand(file, root)?, root);
            let text = std::fs::read_to_string(&path)
                .map_err(|e| format!("Cannot read environment file {}: {e}", path.display()))?;
            pairs = parse_env_file(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        for (k, v) in parse_env(&self.env)? {
            let v = macros.expand(&v, root)?;
            pairs.retain(|(old, _)| *old != k);
            pairs.push((k, v));
        }
        Ok(pairs)
    }

    /// Where the program's stdin comes from (no active file: file macros
    /// fail).
    ///
    /// # Errors
    ///
    /// An input file whose macros cannot be expanded.
    pub fn input(&self, root: &Path) -> Result<RunInput, String> {
        self.input_with(root, &Macros::default())
    }

    fn input_with(&self, root: &Path, macros: &Macros) -> Result<RunInput, String> {
        let file = self.redirect_input.trim();
        Ok(if !file.is_empty() {
            let file = macros
                .expand(file, root)
                .map_err(|e| format!("Input file: {e}"))?;
            RunInput::File(resolve_path(&file, root))
        } else if self.emulate_terminal {
            RunInput::Terminal
        } else {
            RunInput::Pipes
        })
    }

    /// The process to start, with build settings applied (no active file:
    /// file macros fail).
    pub fn launch(&self, root: &Path, config: &Config) -> Result<Launch, String> {
        self.launch_with(root, config, &Macros::default())
    }

    /// [`RunConfig::launch`] with macros expanded against `macros`.
    pub fn launch_with(
        &self,
        root: &Path,
        config: &Config,
        macros: &Macros,
    ) -> Result<Launch, String> {
        if !self.kind.in_edition() {
            return Err(format!(
                "{} configurations are not part of {}",
                self.kind.title(),
                crate::edition::PRODUCT_NAME
            ));
        }
        let command = macros.expand_all(split_args(&self.command)?, root)?;
        let program_args = macros.expand_all(split_args(&self.program_args)?, root)?;
        // Gradle and Maven get the arguments as one string (their own quoting).
        let raw_args = macros.expand(self.program_args.trim(), root)?;
        let env = self.env_pairs(root, macros)?;
        let cwd = resolve_path(&macros.expand(self.cwd_setting(), root)?, root);
        let mut args: Vec<String> = Vec::new();
        let mut extra_env: Vec<(String, String)> = Vec::new();
        let program = match self.kind {
            RunKind::Cargo => {
                let mut it = command.into_iter();
                args.push(it.next().unwrap_or_else(|| "run".into()));
                args.extend(["--color".into(), "never".into()]);
                args.extend(it);
                args.extend(
                    config
                        .build
                        .cargo_args
                        .split_whitespace()
                        .map(str::to_owned),
                );
                if !program_args.is_empty() {
                    args.push("--".into());
                    args.extend(program_args);
                }
                extra_env.push(("CARGO_TERM_COLOR".into(), "never".into()));
                "cargo".to_owned()
            }
            RunKind::Gradle => {
                args.extend(command);
                args.push("--console=plain".into());
                if config.build.gradle_offline {
                    args.push("--offline".into());
                }
                if !program_args.is_empty() {
                    args.push(format!("--args={raw_args}"));
                }
                wrapper_or(root, config.build.gradle_use_wrapper, "gradlew", "gradle")
            }
            RunKind::Maven => {
                args.push("-B".into());
                args.extend(command);
                if !program_args.is_empty() {
                    args.push(format!("-Dexec.args={raw_args}"));
                }
                wrapper_or(root, true, "mvnw", "mvn")
            }
            RunKind::Npm => {
                args.push("run".into());
                args.extend(command);
                if !program_args.is_empty() {
                    args.push("--".into());
                    args.extend(program_args);
                }
                extra_env.push(("FORCE_COLOR".into(), "0".into()));
                "npm".to_owned()
            }
            RunKind::Go => {
                args.push("run".into());
                if command.is_empty() {
                    args.push(".".into());
                }
                args.extend(command);
                args.extend(program_args);
                "go".to_owned()
            }
            RunKind::Uv => {
                args.push("run".into());
                args.extend(command);
                args.extend(program_args);
                extra_env.push(("NO_COLOR".into(), "1".into()));
                "uv".to_owned()
            }
            RunKind::Shell => {
                let mut it = command.into_iter();
                let program = it
                    .next()
                    .ok_or_else(|| format!("“{}” has no command to run", self.name))?;
                args.extend(it);
                args.extend(program_args);
                program
            }
        };
        extra_env.extend(env);
        let input = self.input_with(root, macros)?;
        if let RunInput::File(path) = &input
            && !path.is_file()
        {
            return Err(format!("Input file not found: {}", path.display()));
        }
        Ok(Launch {
            name: self.name.clone(),
            program,
            args,
            cwd,
            env: extra_env,
            input,
        })
    }

    /// The working directory (macros that cannot expand are left as typed).
    pub fn resolve_cwd(&self, root: &Path) -> PathBuf {
        self.resolve_cwd_with(root, &Macros::default())
    }

    pub fn resolve_cwd_with(&self, root: &Path, macros: &Macros) -> PathBuf {
        let wd = self.cwd_setting();
        resolve_path(
            &macros.expand(wd, root).unwrap_or_else(|_| wd.to_owned()),
            root,
        )
    }

    /// The working directory setting; empty means the project root.
    fn cwd_setting(&self) -> &str {
        match self.working_dir.trim() {
            "" => PROJECT_DIR,
            wd => wd,
        }
    }

    /// Problems that would stop [`RunConfig::launch`] (shown in the dialog).
    pub fn validate(&self) -> Option<String> {
        if self.name.trim().is_empty() {
            return Some("Name must not be empty".into());
        }
        if let Err(e) = split_args(&self.command).and(split_args(&self.program_args)) {
            return Some(e);
        }
        if let Err(e) = parse_env(&self.env) {
            return Some(e);
        }
        if self.kind == RunKind::Shell && self.command.trim().is_empty() {
            return Some("Enter the executable to run".into());
        }
        None
    }
}

/// `./gradlew` / `./mvnw` when present (and wanted), else the tool on PATH.
pub(crate) fn wrapper_or(root: &Path, use_wrapper: bool, wrapper: &str, tool: &str) -> String {
    let script = if cfg!(windows) {
        root.join(format!("{wrapper}.bat"))
    } else {
        root.join(wrapper)
    };
    if use_wrapper && script.is_file() {
        script.display().to_string()
    } else {
        tool.to_owned()
    }
}

/// Where a run's stdin comes from and how its output is read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum RunInput {
    /// Pseudo-terminal: interactive, prompts flush, the terminal echoes input.
    #[default]
    Terminal,
    /// Piped stdin/stdout/stderr: interactive, stderr kept apart.
    Pipes,
    /// Piped, stdin fed from this file and then closed (batch input).
    File(PathBuf),
}

impl RunInput {
    /// The console accepts typed input for this run.
    pub fn interactive(&self) -> bool {
        !matches!(self, RunInput::File(_))
    }
}

/// A process ready to start.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Launch {
    pub name: String,
    pub program: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
    /// Only the Run pipeline uses this; `capture` and debug preparation
    /// always run without input.
    pub input: RunInput,
}

impl Launch {
    /// `$ cargo run --color never` line echoed at the top of the console.
    pub fn command_line(&self) -> String {
        std::iter::once(self.program.as_str())
            .chain(self.args.iter().map(String::as_str))
            .map(|a| {
                if a.is_empty() || a.contains(char::is_whitespace) {
                    format!("'{a}'")
                } else {
                    a.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Split a command line into words: whitespace separates, single and double
/// quotes group, backslash escapes the next character (outside single quotes).
pub fn split_args(s: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_word = false;
    let mut quote: Option<char> = None;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('\''), c) => cur.push(c),
            (_, '\\') => match chars.next() {
                Some(n) => {
                    cur.push(n);
                    in_word = true;
                }
                None => return Err("Trailing backslash".into()),
            },
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                in_word = true;
            }
            (None, c) if c.is_whitespace() => {
                if in_word {
                    out.push(std::mem::take(&mut cur));
                    in_word = false;
                }
            }
            (None, c) => {
                cur.push(c);
                in_word = true;
            }
        }
    }
    if let Some(q) = quote {
        return Err(format!("Unclosed {q} quote"));
    }
    if in_word {
        out.push(cur);
    }
    Ok(out)
}

/// Parse `KEY=value; OTHER=x` (or one pair per line).
pub fn parse_env(s: &str) -> Result<Vec<(String, String)>, String> {
    s.split([';', '\n'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|pair| match pair.split_once('=') {
            Some((k, v)) if !k.trim().is_empty() && !k.trim().contains(char::is_whitespace) => {
                Ok((k.trim().to_owned(), v.trim().to_owned()))
            }
            Some((k, _)) if !k.trim().is_empty() => Err(format!(
                "Environment variable name “{}” contains spaces",
                k.trim()
            )),
            _ => Err(format!("Expected KEY=value, got “{pair}”")),
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputStream {
    Stdout,
    Stderr,
}

/// Name from `[package] name` in Cargo.toml.
fn cargo_package_name(manifest: &Path) -> Option<String> {
    let text = std::fs::read_to_string(manifest).ok()?;
    let value: toml::Table = text.parse().ok()?;
    value
        .get("package")?
        .get("name")?
        .as_str()
        .map(str::to_owned)
}

/// `rootProject.name = "x"` from settings.gradle(.kts).
pub fn gradle_project_name(root: &Path) -> Option<String> {
    ["settings.gradle.kts", "settings.gradle"]
        .iter()
        .filter_map(|f| std::fs::read_to_string(root.join(f)).ok())
        .flat_map(|text| text.lines().map(str::to_owned).collect::<Vec<_>>())
        .find(|l| l.contains("rootProject.name"))
        .and_then(|l| first_quoted(&l))
}

/// Text between the first pair of matching quotes on a line.
pub(crate) fn first_quoted(l: &str) -> Option<String> {
    let start = l.find(['"', '\''])?;
    let q = l[start..].chars().next()?;
    let rest = &l[start + 1..];
    let end = rest.find(q)?;
    Some(rest[..end].to_owned())
}

/// Detect runnable configurations for a project root.
pub fn detect(root: &Path) -> Vec<RunConfig> {
    let dir_name = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "project".into());
    let mut out = Vec::new();
    let manifest = root.join("Cargo.toml");
    if manifest.is_file() {
        let name = cargo_package_name(&manifest).unwrap_or_else(|| dir_name.clone());
        out.push(RunConfig::new(name, RunKind::Cargo));
        let mut test = RunConfig::new("cargo test", RunKind::Cargo);
        test.command = "test".into();
        out.push(test);
    }
    if ["build.gradle.kts", "build.gradle"]
        .iter()
        .any(|f| root.join(f).is_file())
    {
        let name = gradle_project_name(root).unwrap_or_else(|| dir_name.clone());
        out.push(RunConfig::new(name, RunKind::Gradle));
        let mut test = RunConfig::new("gradle test", RunKind::Gradle);
        test.command = "test".into();
        out.push(test);
    }
    if root.join("pom.xml").is_file() {
        out.push(RunConfig::new(dir_name.clone(), RunKind::Maven));
    }
    if let Some(script) = npm_script(root) {
        let mut c = RunConfig::new(format!("npm {script}"), RunKind::Npm);
        c.command = script;
        out.push(c);
    }
    if root.join("go.mod").is_file() {
        out.push(RunConfig::new(dir_name.clone(), RunKind::Go));
    }
    if let Some(script) = uv_script(root) {
        let mut c = RunConfig::new(script.clone(), RunKind::Uv);
        c.command = script;
        out.push(c);
    }
    // A Cargo.toml in a Java project is not a reason to offer Cargo there.
    out.retain(|c| c.kind.in_edition());
    out
}

/// `dev` or `start` from package.json scripts.
fn npm_script(root: &Path) -> Option<String> {
    let text = std::fs::read_to_string(root.join("package.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let scripts = v.get("scripts")?.as_object()?;
    ["dev", "start"]
        .into_iter()
        .find(|s| scripts.contains_key(*s))
        .map(str::to_owned)
}

/// First `[project.scripts]` entry from pyproject.toml.
fn uv_script(root: &Path) -> Option<String> {
    let text = std::fs::read_to_string(root.join("pyproject.toml")).ok()?;
    let v: toml::Table = text.parse().ok()?;
    v.get("project")?
        .get("scripts")?
        .as_table()?
        .keys()
        .next()
        .cloned()
}

/// Stored configurations of a project (`.daedalus/run.toml`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RunFile {
    /// Name of the configuration the toolbar runs.
    pub selected: String,
    #[serde(rename = "config")]
    pub configs: Vec<RunConfig>,
}

/// Where this edition reads `run.toml` (its own `.daedalus/<slug>/`, else
/// the shared `.daedalus/`).
pub fn run_file_path(root: &Path) -> PathBuf {
    crate::edition::project_file(root, "run.toml").0
}

/// Load stored configurations; `Ok(None)` when the project has none yet.
pub fn load(root: &Path) -> Result<Option<RunFile>, String> {
    let path = run_file_path(root);
    match std::fs::read_to_string(&path) {
        Ok(text) => toml::from_str(&text)
            .map(Some)
            .map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

pub fn save(root: &Path, file: &RunFile) -> std::io::Result<()> {
    let path = crate::edition::project_file(root, "run.toml").1;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = toml::to_string_pretty(file).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(tmp, path)
}

/// Remove ANSI escape sequences (tools that ignore `--color never`).
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('[') => {
                for c in chars.by_ref() {
                    if ('@'..='~').contains(&c) {
                        break;
                    }
                }
            }
            Some(']') => {
                while let Some(c) = chars.next() {
                    if c == '\x07' || (c == '\x1b' && chars.next_if_eq(&'\\').is_some()) {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// Colour class for a line of build / program output.
pub fn classify(stream: OutputStream, line: &str) -> ConsoleKind {
    let t = line.trim_start();
    const STATUS: [&str; 11] = [
        "Compiling ",
        "Checking ",
        "Finished ",
        "Running ",
        "Blocking ",
        "Updating ",
        "Downloading ",
        "Downloaded ",
        "Locking ",
        "Fresh ",
        "> Task ",
    ];
    if t.starts_with("error") || t.contains("BUILD FAILED") || t.starts_with("FAILURE:") {
        ConsoleKind::Error
    } else if t.starts_with("warning") {
        ConsoleKind::Warning
    } else if t.starts_with("BUILD SUCCESSFUL") {
        ConsoleKind::Success
    } else if STATUS.iter().any(|p| t.starts_with(p)) || t.starts_with("-->") {
        ConsoleKind::Dim
    } else if stream == OutputStream::Stderr {
        // Program stderr is shown in red, cargo's own chatter is Dim above.
        ConsoleKind::Error
    } else {
        ConsoleKind::Normal
    }
}

// ---- Run Current File ---------------------------------------------------------------

/// How a file is run on its own.
enum Runner {
    /// `program args… <file>`; the first program found wins.
    Interp(&'static [(&'static str, &'static [&'static str])]),
    /// Compile, then run: a `sh` script with the file as `$1` and an
    /// output path (in the temp folder, not the project) as `$2`.
    Build(&'static str, &'static str),
}

/// Runners by lower-case extension.
fn runner_for(ext: &str) -> Option<Runner> {
    use Runner::*;
    Some(match ext {
        "py" | "pyw" => Interp(&[("python3", &["-u"]), ("python", &["-u"])]),
        "js" | "mjs" | "cjs" => Interp(&[("node", &[]), ("bun", &["run"]), ("deno", &["run"])]),
        "ts" | "mts" | "cts" => Interp(&[
            ("deno", &["run"]),
            ("bun", &["run"]),
            ("tsx", &[]),
            ("node", &["--experimental-strip-types"]),
        ]),
        "rb" => Interp(&[("ruby", &[])]),
        "pl" | "pm" => Interp(&[("perl", &[])]),
        "php" => Interp(&[("php", &[])]),
        "lua" => Interp(&[("lua", &[]), ("luajit", &[])]),
        "sh" | "bash" => Interp(&[("bash", &[]), ("sh", &[])]),
        "zsh" => Interp(&[("zsh", &[])]),
        "fish" => Interp(&[("fish", &[])]),
        "ps1" => Interp(&[("pwsh", &["-File"])]),
        "r" => Interp(&[("Rscript", &[])]),
        "jl" => Interp(&[("julia", &[])]),
        "ex" | "exs" => Interp(&[("elixir", &[])]),
        "erl" | "escript" => Interp(&[("escript", &[])]),
        "dart" => Interp(&[("dart", &["run"])]),
        "go" => Interp(&[("go", &["run"])]),
        "java" => Interp(&[("java", &[])]),
        "kts" => Interp(&[("kotlin", &[]), ("kotlinc", &["-script"])]),
        "groovy" => Interp(&[("groovy", &[])]),
        "scala" | "sc" => Interp(&[("scala-cli", &["run"]), ("scala", &[])]),
        "clj" | "cljc" => Interp(&[("clojure", &["-M"]), ("bb", &[])]),
        "rkt" => Interp(&[("racket", &[])]),
        "scm" | "ss" => Interp(&[("guile", &[]), ("chez", &["--script"])]),
        "lisp" | "cl" => Interp(&[("sbcl", &["--script"])]),
        "hs" => Interp(&[("runghc", &[]), ("stack", &["runghc"])]),
        "ml" => Interp(&[("ocaml", &[])]),
        "fsx" => Interp(&[("dotnet", &["fsi"])]),
        // .NET 10+: `dotnet run file.cs` runs a single file.
        "cs" => Interp(&[("dotnet", &["run"])]),
        "csx" => Interp(&[("dotnet-script", &[])]),
        "swift" => Interp(&[("swift", &[])]),
        "nim" => Interp(&[("nim", &["r", "--hints:off"])]),
        "cr" => Interp(&[("crystal", &["run"])]),
        "zig" => Interp(&[("zig", &["run"])]),
        "v" => Interp(&[("v", &["run"])]),
        "d" => Interp(&[("rdmd", &[])]),
        "tcl" => Interp(&[("tclsh", &[])]),
        "awk" => Interp(&[("awk", &["-f"])]),
        "coffee" => Interp(&[("coffee", &[])]),
        "raku" | "p6" => Interp(&[("raku", &[])]),
        "rs" => Build("rustc", r#"rustc "$1" -o "$2" && "$2""#),
        "c" => Build("cc", r#"cc "$1" -o "$2" -lm && "$2""#),
        // GNU assembler syntax via the C driver (needs a `main` symbol).
        "s" => Build("cc", r#"cc "$1" -o "$2" && "$2""#),
        "asm" | "nasm" => Build(
            "nasm",
            r#"nasm -f elf64 "$1" -o "$2.o" && cc -no-pie "$2.o" -o "$2" && "$2""#,
        ),
        "cpp" | "cc" | "cxx" | "c++" => Build("c++", r#"c++ -std=c++20 "$1" -o "$2" && "$2""#),
        "f" | "f90" | "f95" | "f03" | "f08" => {
            Build("gfortran", r#"gfortran "$1" -o "$2" && "$2""#)
        }
        "kt" => Build(
            "kotlinc",
            r#"kotlinc "$1" -include-runtime -d "$2.jar" && java -jar "$2.jar""#,
        ),
        "pas" | "pp" => Build("fpc", r#"fpc -v0 -o"$2" "$1" >/dev/null && "$2""#),
        "odin" => Build("odin", r#"odin run "$1" -file -out:"$2""#),
        // SQL scratchpads: an in-memory SQLite database.
        "sql" => Build("sqlite3", r#"sqlite3 -header -column :memory: < "$1""#),
        _ => return None,
    })
}

/// Run Current File: a [`Launch`] for one file in any known language —
/// its `#!` line first, else its extension. `has(tool)` says whether a
/// program is installed. Compiled output goes to the temp folder.
pub fn file_launch_with(
    path: &Path,
    first_line: &str,
    has: impl Fn(&str) -> bool,
) -> Result<Launch, String> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let cwd = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let file = path.to_string_lossy().into_owned();
    let launch = |program: String, mut args: Vec<String>| {
        args.push(file.clone());
        Launch {
            name: name.clone(),
            program,
            args,
            cwd: cwd.clone(),
            env: Vec::new(),
            input: RunInput::Terminal,
        }
    };
    // #!/usr/bin/env python3 -u  →  /usr/bin/env python3 -u <file>
    if let Some(rest) = first_line.strip_prefix("#!") {
        let mut words = rest.split_whitespace().map(str::to_owned);
        if let Some(program) = words.next() {
            return Ok(launch(program, words.collect()));
        }
    }
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let no_runner = || {
        if ext.is_empty() {
            format!("No runner for {name}: add a #! line or a run configuration.")
        } else {
            format!(
                "No runner for .{ext} files: add a run configuration (Run › Edit Configurations…)."
            )
        }
    };
    match runner_for(&ext).ok_or_else(no_runner)? {
        Runner::Interp(list) => {
            let (program, args) = list
                .iter()
                .find(|(p, _)| has(p))
                .ok_or_else(|| {
                    let names: Vec<&str> = list.iter().map(|(p, _)| *p).collect();
                    format!(
                        "Running .{ext} files needs {}, which was not found on PATH or in the toolchain folders.",
                        names.join(" or ")
                    )
                })?;
            Ok(launch(
                (*program).to_owned(),
                args.iter().map(|a| (*a).to_owned()).collect(),
            ))
        }
        Runner::Build(tool, script) => {
            if !has(tool) {
                return Err(format!(
                    "Running .{ext} files needs {tool}, which was not found on PATH or in the toolchain folders."
                ));
            }
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "main".into());
            let out_dir = build_dir(path);
            let out = out_dir.join(stem).to_string_lossy().into_owned();
            // The paths are positional parameters, never spliced into the
            // script, so spaces or quotes in a file name cannot break out.
            Ok(Launch {
                name,
                program: "sh".into(),
                args: vec!["-c".into(), script.into(), "sh".into(), file, out],
                cwd,
                env: Vec::new(),
                input: RunInput::Terminal,
            })
        }
    }
}

/// [`file_launch_with`] using the real PATH and toolchain folders.
pub fn file_launch(path: &Path, first_line: &str) -> Result<Launch, String> {
    let lang = file_language(path, first_line);
    // An edition runs only its own languages; an unknown file is no one's.
    if crate::edition::is_curated()
        && (lang == Language::PlainText || !crate::edition::allows(lang))
    {
        let what = if lang == Language::PlainText {
            path.file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
        } else {
            format!("{} files", lang.display_name())
        };
        return Err(format!(
            "Running {what} is not part of {}",
            crate::edition::PRODUCT_NAME
        ));
    }
    file_launch_with(path, first_line, |t| crate::lsp::locate_exe(t).is_some())
}

/// Private folder for a compiled single file: under the edition's own
/// cache (`~/.cache/daedalus-<slug>/run/`), never a shared `/tmp`
/// folder another user could plant a program in, and one sub-folder per
/// source path so two projects' `main.c` do not overwrite each other.
fn build_dir(source: &Path) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    source.hash(&mut h);
    let base = crate::edition::Dirs::current().map_or_else(
        || std::env::temp_dir().join(format!("daedalus-run-{}", user_tag())),
        |d| d.cache.join("run"),
    );
    let dir = base.join(format!("{:016x}", h.finish()));
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    let _ = b.create(&dir);
    dir
}

/// The user's id (Unix) or name, to keep temp folders per user.
fn user_tag() -> String {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let Ok(m) = std::fs::metadata(std::env::var_os("HOME").unwrap_or_default()) {
            return m.uid().to_string();
        }
    }
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_default()
}

/// What Run Current File would run `path` as, whatever the edition: the
/// `#!` line first, assembly counted as C (the C/C++ edition runs it).
pub fn file_language(path: &Path, first_line: &str) -> Language {
    if let Some(l) = Language::detect_shebang(first_line) {
        return l;
    }
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase());
    match ext.as_deref() {
        Some("s" | "asm" | "nasm") => Language::C,
        _ => Language::detect(path),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConsoleKind {
    #[default]
    Normal,
    Dim,
    Success,
    Warning,
    Error,
    Info,
    /// What the user typed into the running program.
    Input,
}

#[derive(Clone, Debug)]
pub struct ConsoleLine {
    pub kind: ConsoleKind,
    pub text: String,
    /// Byte offset where echoed user input starts in `text` (a terminal
    /// prints the prompt and the typed answer on one line).
    pub input_from: Option<usize>,
}

impl ConsoleLine {
    pub fn new(kind: ConsoleKind, text: impl Into<String>) -> Self {
        Self {
            kind,
            text: text.into(),
            input_from: None,
        }
    }
}

/// Bytes to write for one line of typed input. Terminals send Enter as
/// `\r` (the line discipline / ConPTY turn it into a newline); pipes get `\n`.
pub fn input_bytes(text: &str, terminal: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() + 1);
    out.extend_from_slice(text.as_bytes());
    out.push(if terminal { b'\r' } else { b'\n' });
    out
}

/// End-of-input for a terminal: Ctrl+D on Unix, Ctrl+Z Enter on Windows.
pub fn terminal_eof() -> &'static [u8] {
    if cfg!(windows) { b"\x1a\r" } else { b"\x04" }
}

/// Text that has arrived on one stream since its last newline: the part
/// after the last `\r` (progress bars redraw a line), without the line end.
pub fn visible_line(raw: &str) -> &str {
    let line = raw.trim_end_matches(['\n', '\r']);
    line.rsplit('\r').next().unwrap_or(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_current_file_picks_a_runner() {
        let all = |_: &str| true;
        let none = |_: &str| false;
        let l = file_launch_with(Path::new("/p/a b/hello.py"), "print(1)", all).unwrap();
        assert_eq!(l.program, "python3");
        assert_eq!(l.args, ["-u", "/p/a b/hello.py"]);
        assert_eq!(l.cwd, Path::new("/p/a b"));
        // Fallback to the next interpreter that exists.
        let l = file_launch_with(Path::new("x.py"), "", |t| t == "python").unwrap();
        assert_eq!(l.program, "python");
        // #! wins over the extension.
        let l = file_launch_with(Path::new("/p/tool"), "#!/usr/bin/env ruby -w", none).unwrap();
        assert_eq!(
            (l.program.as_str(), l.args.clone()),
            (
                "/usr/bin/env",
                vec!["ruby".into(), "-w".into(), "/p/tool".into()]
            )
        );
        // Compiled: paths are sh positional args, not part of the script.
        let l = file_launch_with(Path::new("/p/$(rm -rf ~)/m.rs"), "", all).unwrap();
        assert_eq!(l.program, "sh");
        assert_eq!(l.args[0], "-c");
        assert!(!l.args[1].contains("rm -rf"), "{}", l.args[1]);
        assert_eq!(l.args[3], "/p/$(rm -rf ~)/m.rs");
        assert!(l.args[4].ends_with("m"));
        // Built in a private per-user folder, not the shared /tmp/daedalus-run.
        assert!(
            !l.args[4].starts_with("/tmp/daedalus-run/"),
            "{}",
            l.args[4]
        );
        let other = file_launch_with(Path::new("/q/m.rs"), "", all).unwrap();
        assert_ne!(other.args[4], l.args[4], "same name, other project");
        // Missing tool and unknown extension: clear messages.
        let e = file_launch_with(Path::new("x.rb"), "", none).unwrap_err();
        assert!(e.contains("needs ruby"), "{e}");
        let e = file_launch_with(Path::new("x.unknownext"), "", all).unwrap_err();
        assert!(e.contains("No runner for .unknownext"), "{e}");
        // Every runner's program list is non-empty.
        for ext in [
            "py", "js", "ts", "rb", "go", "java", "rs", "c", "cpp", "s", "asm", "cs", "kt", "hs",
            "zig", "lua", "sh",
        ] {
            assert!(
                file_launch_with(Path::new(&format!("f.{ext}")), "", all).is_ok(),
                "{ext}"
            );
        }
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("daedalus-run-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn detects_cargo_and_applies_extra_args_at_launch() {
        // Shared code, exercised with every language.
        let _langs = crate::edition::all_languages();
        let d = tmp("cargo");
        std::fs::write(d.join("Cargo.toml"), "[package]\nname = \"maze\"\n").unwrap();
        let r = detect(&d);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].name, "maze");
        let mut cfg = Config::default();
        cfg.build.cargo_args = "--release --features x".into();
        let mut c = r[0].clone();
        c.program_args = "--size 64x48 \"two words\"".into();
        let l = c.launch(&d, &cfg).unwrap();
        assert_eq!(
            l.command_line(),
            "cargo run --color never --release --features x -- --size 64x48 'two words'"
        );
        assert_eq!(l.cwd, d);
        assert_eq!(r[1].launch(&d, &Config::default()).unwrap().args[0], "test");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn detects_gradle_wrapper_and_project_name() {
        // Shared code, exercised with every language.
        let _langs = crate::edition::all_languages();
        let d = tmp("gradle");
        std::fs::write(d.join("build.gradle.kts"), "").unwrap();
        std::fs::write(
            d.join("settings.gradle.kts"),
            "rootProject.name = \"labyrinth-core\"\n",
        )
        .unwrap();
        let mut cfg = Config::default();
        let r = detect(&d);
        assert_eq!(r[0].name, "labyrinth-core");
        assert_eq!(
            r[0].launch(&d, &cfg).unwrap().program,
            "gradle",
            "no wrapper script present"
        );
        std::fs::write(
            d.join(if cfg!(windows) {
                "gradlew.bat"
            } else {
                "gradlew"
            }),
            "",
        )
        .unwrap();
        cfg.build.gradle_offline = true;
        let mut c = r[0].clone();
        c.program_args = "--seed 42".into();
        let l = c.launch(&d, &cfg).unwrap();
        assert!(l.program.ends_with("gradlew") || l.program.ends_with("gradlew.bat"));
        assert_eq!(
            l.args,
            ["run", "--console=plain", "--offline", "--args=--seed 42"]
        );
        assert!(detect(&tmp("empty")).is_empty());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn detects_npm_go_and_uv() {
        // Shared code, exercised with every language.
        let _langs = crate::edition::all_languages();
        let d = tmp("misc");
        std::fs::write(
            d.join("package.json"),
            r#"{"scripts":{"build":"tsc","dev":"vite"}}"#,
        )
        .unwrap();
        std::fs::write(d.join("go.mod"), "module x\n").unwrap();
        std::fs::write(
            d.join("pyproject.toml"),
            "[project]\nname='p'\n[project.scripts]\nmaze = 'maze.__main__:main'\n",
        )
        .unwrap();
        let kinds: Vec<_> = detect(&d)
            .iter()
            .map(|c| (c.kind, c.command.clone()))
            .collect();
        assert_eq!(
            kinds,
            [
                (RunKind::Npm, "dev".into()),
                (RunKind::Go, ".".into()),
                (RunKind::Uv, "maze".into())
            ]
        );
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn shell_config_cwd_and_env() {
        let root = Path::new("/p");
        let mut c = RunConfig::new("script", RunKind::Shell);
        assert!(c.validate().is_some(), "needs an executable");
        c.command = "python3 -u tools/gen.py".into();
        c.program_args = "--out 'a b'".into();
        c.working_dir = "$PROJECT_DIR$/tools".into();
        c.env = "A=1; B = two words\nC=".into();
        assert_eq!(c.validate(), None);
        let l = c.launch(root, &Config::default()).unwrap();
        assert_eq!(l.program, "python3");
        assert_eq!(l.args, ["-u", "tools/gen.py", "--out", "a b"]);
        assert_eq!(l.cwd, Path::new("/p/tools"));
        let keys: Vec<&str> = l.env.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["A", "B", "C"]);
        assert_eq!(l.env[1], ("B".into(), "two words".into()));
        c.env = "A=1; B = two words\nC=".into();
        c.working_dir = "sub".into();
        assert_eq!(c.resolve_cwd(root), Path::new("/p/sub"));
        c.env = "NOVALUE".into();
        assert!(c.validate().unwrap().contains("KEY=value"));
    }

    #[test]
    fn splits_args_like_a_shell() {
        assert_eq!(
            split_args(r#"a "b c" 'd "e"' f\ g "" h"#).unwrap(),
            ["a", "b c", "d \"e\"", "f g", "", "h"]
        );
        assert!(split_args("\"open").is_err());
        assert!(split_args("").unwrap().is_empty());
    }

    #[test]
    fn run_file_round_trips() {
        let d = tmp("file");
        assert_eq!(load(&d).unwrap(), None);
        let mut c = RunConfig::new("MazeApp", RunKind::Gradle);
        c.program_args = "--size 64x48 --seed 42".into();
        let file = RunFile {
            selected: "MazeApp".into(),
            configs: vec![c, RunConfig::new("x", RunKind::Shell)],
        };
        save(&d, &file).unwrap();
        assert_eq!(load(&d).unwrap(), Some(file));
        std::fs::write(run_file_path(&d), "config = 3").unwrap();
        assert!(load(&d).is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn classifies_output() {
        use ConsoleKind::*;
        use OutputStream::*;
        assert_eq!(classify(Stderr, "   Compiling maze v0.1.0"), Dim);
        assert_eq!(classify(Stderr, "error[E0425]: cannot find value"), Error);
        assert_eq!(classify(Stderr, "warning: unused variable"), Warning);
        assert_eq!(classify(Stdout, "> Task :run"), Dim);
        assert_eq!(classify(Stdout, "BUILD SUCCESSFUL in 1s"), Success);
        assert_eq!(classify(Stdout, "Shortest path: 187"), Normal);
        assert_eq!(classify(Stderr, "panicked at main.rs"), Error);
    }

    #[test]
    fn run_input_modes() {
        let root = Path::new("/p");
        let mut c = RunConfig::new("app", RunKind::Shell);
        assert_eq!(c.input(root).unwrap(), RunInput::Terminal);
        c.emulate_terminal = false;
        assert_eq!(c.input(root).unwrap(), RunInput::Pipes);
        c.redirect_input = "$PROJECT_DIR$/tests/in.txt".into();
        assert_eq!(
            c.input(root).unwrap(),
            RunInput::File("/p/tests/in.txt".into())
        );
        c.redirect_input = "in.txt".into();
        assert_eq!(c.input(root).unwrap(), RunInput::File("/p/in.txt".into()));
        // Old run.toml files without the new keys get a terminal.
        let old: RunConfig =
            toml::from_str("name = \"x\"\nkind = \"Shell\"\ncommand = \"ls\"").unwrap();
        assert!(old.emulate_terminal && old.redirect_input.is_empty());
        assert_eq!(input_bytes("hi", true), b"hi\r");
        assert_eq!(input_bytes("hi", false), b"hi\n");
        assert_eq!(visible_line("10%\r55%\r100%\r\n"), "100%");
    }

    #[test]
    fn missing_input_file_is_an_error() {
        let mut c = RunConfig::new("app", RunKind::Shell);
        c.command = "cat".into();
        c.redirect_input = "/nonexistent/daedalus-in.txt".into();
        let e = c.launch(Path::new("/tmp"), &Config::default()).unwrap_err();
        assert!(e.contains("Input file not found"), "{e}");
    }

    #[test]
    fn strips_ansi() {
        assert_eq!(strip_ansi("\x1b[1;31merror\x1b[0m: x"), "error: x");
        assert_eq!(strip_ansi("\x1b]0;t\x07ok"), "ok");
        assert_eq!(strip_ansi("plain"), "plain");
    }
}

#[cfg(test)]
mod macro_and_env_file_tests {
    use super::*;

    #[test]
    fn macros_expand_in_arguments_and_file_macros_need_a_file() {
        let root = Path::new("/work/maze");
        let m = Macros::with_file(Some(PathBuf::from("/work/maze/src/main.rs")));
        assert_eq!(
            m.expand(
                "$FILE_DIR$/$FILE_NAME_WITHOUT_EXTENSION$ in $PROJECT_NAME$",
                root
            )
            .unwrap(),
            "/work/maze/src/main in maze"
        );
        assert_eq!(m.expand("$FILE_NAME$", root).unwrap(), "main.rs");
        let e = Macros::default().expand("run $FILE$", root).unwrap_err();
        assert!(e.contains("$FILE$"), "{e}");
        assert_eq!(
            Macros::default().expand("no macros", root).unwrap(),
            "no macros"
        );
    }

    #[test]
    fn env_file_is_loaded_and_explicit_variables_win() {
        let dir = std::env::temp_dir().join(format!("daedalus-envfile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(".env"),
            "# comment\nexport A=1\nB=\"two words\"\nC='x # y'\nD=plain # note\n",
        )
        .unwrap();
        let mut c = RunConfig::new("app", RunKind::Shell);
        c.env_file = "$PROJECT_DIR$/.env".into();
        c.env = "A=override; E=$PROJECT_NAME$".into();
        let env = c.env_pairs(&dir, &Macros::default()).unwrap();
        let get = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("A"), Some("override"));
        assert_eq!(get("B"), Some("two words"));
        assert_eq!(get("C"), Some("x # y"));
        assert_eq!(get("D"), Some("plain"));
        assert_eq!(get("E"), dir.file_name().and_then(|n| n.to_str()));
        assert_eq!(env.iter().filter(|(k, _)| k == "A").count(), 1);

        c.env_file = "missing.env".into();
        assert!(
            c.env_pairs(&dir, &Macros::default())
                .unwrap_err()
                .contains("missing.env")
        );
        assert!(
            parse_env_file("NOEQUALS")
                .unwrap_err()
                .starts_with("Line 1")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn macros_expand_in_every_launch_field() {
        let dir = std::env::temp_dir().join(format!("daedalus-macros-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/main.in"), "42\n").unwrap();
        let file = dir.join("src/main.rs");
        let m = Macros::with_file(Some(file.clone()));
        let mut c = RunConfig::new("app", RunKind::Shell);
        c.command = "echo $FILE_NAME$".into();
        c.program_args = "$PROJECT_NAME$ $FILE_NAME_WITHOUT_EXTENSION$".into();
        c.working_dir = "$FILE_DIR$".into();
        c.env = "WHERE=$FILE$".into();
        c.redirect_input = "$FILE_DIR$/$FILE_NAME_WITHOUT_EXTENSION$.in".into();
        let l = c.launch_with(&dir, &Config::default(), &m).unwrap();
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(l.program, "echo");
        assert_eq!(l.args, ["main.rs", name.as_str(), "main"]);
        assert_eq!(l.cwd, dir.join("src"));
        assert!(
            l.env
                .contains(&("WHERE".into(), file.to_string_lossy().into_owned()))
        );
        assert_eq!(l.input, RunInput::File(dir.join("src/main.in")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_input_file_macro_without_a_file_is_an_error_not_a_literal_path() {
        let mut c = RunConfig::new("app", RunKind::Shell);
        c.command = "cat".into();
        c.redirect_input = "$FILE_DIR$/in.txt".into();
        let e = c
            .launch_with(Path::new("/tmp"), &Config::default(), &Macros::default())
            .unwrap_err();
        assert!(
            e.starts_with("Input file:") && e.contains("$FILE_DIR$"),
            "{e}"
        );
    }

    #[test]
    fn before_launch_steps_round_trip_through_run_toml() {
        let mut c = RunConfig::new("app", RunKind::Shell);
        c.command = "./app".into();
        c.before_launch = vec![
            BeforeLaunch::Build,
            BeforeLaunch::RunConfig("lint".into()),
            BeforeLaunch::Command("npm test".into()),
        ];
        let file = RunFile {
            selected: "app".into(),
            configs: vec![c.clone()],
        };
        let text = toml::to_string(&file).unwrap();
        let back: RunFile = toml::from_str(&text).unwrap();
        assert_eq!(back.configs[0], c);
        // Files written before these settings still load.
        let old: RunFile =
            toml::from_str("[[config]]\nname = \"x\"\nkind = \"Shell\"\ncommand = \"ls\"\n")
                .unwrap();
        assert!(old.configs[0].before_launch.is_empty() && old.configs[0].env_file.is_empty());
    }
}
