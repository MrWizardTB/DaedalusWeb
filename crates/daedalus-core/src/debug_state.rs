//! Debugger state on [`AppState`]: breakpoints (saved per project), what
//! to debug for each run configuration, the session (frames, variables,
//! watches, console) and the commands of the Debug tool window.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::command::{Command, DapRequest, DebugAction, WindowId};
use crate::config::Config;
use crate::dap::{AdapterKind, DapEvent, DebugLaunch, Frame, Scope, SourceBreakpoint, Variable};
use crate::run::{Launch, RunConfig, RunKind, split_args};
use crate::state::AppState;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Breakpoint {
    pub path: PathBuf,
    /// One-based.
    pub line: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// What the adapter said (None until a session confirms it).
    #[serde(skip)]
    pub verified: Option<bool>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct BreakpointFile {
    #[serde(default, rename = "breakpoint")]
    breakpoints: Vec<Breakpoint>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DebugStatus {
    Building,
    Starting,
    Running,
    Paused { reason: String },
    Ended(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Watch {
    pub expr: String,
    pub value: Option<Result<String, String>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum EvalTarget {
    Watch(String),
    Console,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DebugSession {
    pub name: String,
    pub adapter: AdapterKind,
    pub status: DebugStatus,
    pub frames: Vec<Frame>,
    pub selected_frame: usize,
    pub scopes: Vec<Scope>,
    pub vars: HashMap<i64, Vec<Variable>>,
    pub expanded: BTreeSet<i64>,
    pub threads: Vec<(i64, String)>,
    /// (category, text) lines: program output and evaluations.
    pub console: Vec<(String, String)>,
    pub eval_input: String,
    next_tag: u64,
    evals: HashMap<u64, EvalTarget>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DebugState {
    pub session: Option<DebugSession>,
    pub breakpoints: Vec<Breakpoint>,
    pub watches: Vec<Watch>,
}

impl DebugSession {
    /// File and one-based line the selected frame is at.
    pub fn location(&self) -> Option<(&Path, usize)> {
        let f = self.frames.get(self.selected_frame)?;
        Some((f.path.as_deref()?, f.line))
    }

    pub fn paused(&self) -> bool {
        matches!(self.status, DebugStatus::Paused { .. })
    }

    fn push(&mut self, category: &str, text: impl Into<String>) {
        let text = text.into();
        for line in text.trim_end_matches('\n').split('\n') {
            self.console.push((category.to_owned(), line.to_owned()));
        }
        if self.console.len() > 5000 {
            self.console.drain(..1000);
        }
    }
}

fn file_path(root: &Path) -> PathBuf {
    crate::edition::project_file(root, "breakpoints.toml").1
}

/// Cargo package (or [[bin]]) name for `cargo build` output.
fn cargo_binary(root: &Path, cfg: &RunConfig) -> Option<String> {
    let words = split_args(&cfg.command).ok()?;
    let flag = |f: &str| {
        words
            .iter()
            .position(|w| w == f)
            .and_then(|i| words.get(i + 1))
            .cloned()
    };
    if let Some(bin) = flag("--bin") {
        return Some(bin);
    }
    if let Some(pkg) = flag("-p").or_else(|| flag("--package")) {
        return Some(pkg);
    }
    let text = std::fs::read_to_string(root.join("Cargo.toml")).ok()?;
    let value: toml::Value = toml::from_str(&text).ok()?;
    if let Some(bin) = value
        .get("bin")
        .and_then(|b| b.as_array())
        .and_then(|a| a.first())
        .and_then(|b| b.get("name"))
        .and_then(|n| n.as_str())
    {
        return Some(bin.to_owned());
    }
    value
        .get("package")
        .and_then(|p| p.get("name"))
        .and_then(|n| n.as_str())
        .map(str::to_owned)
}

fn adapter_id(kind: AdapterKind) -> &'static str {
    match kind {
        AdapterKind::Gdb => "dap-gdb",
        AdapterKind::LldbDap => "dap-lldb",
        AdapterKind::Debugpy => "dap-debugpy",
    }
}

/// The adapter for `kind`; `root` is the project, where Python looks for
/// its interpreter (`.venv` first).
fn adapter(
    kind: AdapterKind,
    config: &Config,
    root: Option<&Path>,
) -> Result<(PathBuf, Vec<String>), String> {
    // The catalog holds only this edition's plugins (no gdb in Java).
    if crate::plugins::find(adapter_id(kind)).is_none() {
        return Err(format!(
            "The {} debugger is not part of {}",
            kind.name(),
            crate::edition::PRODUCT_NAME
        ));
    }
    if !config.plugins.is_enabled(adapter_id(kind)) {
        return Err(format!(
            "The {} debug adapter is disabled (Tools › Plugins)",
            kind.name()
        ));
    }
    crate::dap::find_adapter_in(kind, root).ok_or_else(|| match kind {
        AdapterKind::Gdb => {
            "Debugging native programs needs gdb 14 or newer (apt install gdb), or lldb-dap"
                .to_owned()
        }
        AdapterKind::LldbDap => "lldb-dap not found".to_owned(),
        AdapterKind::Debugpy => "Debugging Python needs debugpy in the project's interpreter: \
             python -m pip install debugpy (inside the project's .venv if it has one)"
            .to_owned(),
    })
}

fn native_adapter(config: &Config) -> Result<(AdapterKind, PathBuf, Vec<String>), String> {
    adapter(AdapterKind::Gdb, config, None)
        .map(|(p, a)| (AdapterKind::Gdb, p, a))
        .or_else(|e| {
            adapter(AdapterKind::LldbDap, config, None)
                .map(|(p, a)| (AdapterKind::LldbDap, p, a))
                .map_err(|_| e)
        })
}

/// What Debug starts for `cfg`: an optional build step, then the adapter.
pub fn debug_plan(
    root: &Path,
    cfg: &RunConfig,
    config: &Config,
    macros: &crate::run::Macros,
) -> Result<(Option<Launch>, DebugLaunch), String> {
    let cwd = cfg.resolve_cwd_with(root, macros);
    let env = cfg.env_pairs(root, macros)?;
    let program_args = macros.expand_all(split_args(&cfg.program_args)?, root)?;
    match cfg.kind {
        RunKind::Cargo => {
            let bin = cargo_binary(root, cfg)
                .ok_or("Cannot tell which binary to debug (add --bin to the configuration)")?;
            let mut build = RunConfig::new("cargo build", RunKind::Cargo);
            build.command = "build".into();
            let prep = build.launch(root, config)?;
            let (kind, adapter, adapter_args) = native_adapter(config)?;
            Ok((
                Some(prep),
                DebugLaunch {
                    kind,
                    adapter,
                    adapter_args,
                    program: root.join("target").join("debug").join(&bin),
                    args: program_args,
                    cwd,
                    env,
                    name: cfg.name.clone(),
                },
            ))
        }
        RunKind::Go => {
            let out = crate::edition::project_dir(root).join("debug").join("main");
            let prep = Launch {
                name: "go build".into(),
                program: "go".into(),
                args: vec![
                    "build".into(),
                    "-gcflags=all=-N -l".into(),
                    "-o".into(),
                    out.display().to_string(),
                    ".".into(),
                ],
                cwd: root.to_path_buf(),
                env: Vec::new(),
                ..Default::default()
            };
            let (kind, adapter, adapter_args) = native_adapter(config)?;
            Ok((
                Some(prep),
                DebugLaunch {
                    kind,
                    adapter,
                    adapter_args,
                    program: out,
                    args: program_args,
                    cwd,
                    env,
                    name: cfg.name.clone(),
                },
            ))
        }
        RunKind::Uv | RunKind::Shell
            if cfg.command.trim_end().ends_with(".py") || cfg.kind == RunKind::Uv =>
        {
            let words = split_args(&cfg.command)?;
            let script = words
                .iter()
                .find(|w| w.ends_with(".py"))
                .cloned()
                .ok_or("Name the Python script to debug in the configuration (…/main.py)")?;
            let (adapter, adapter_args) = adapter(AdapterKind::Debugpy, config, Some(root))?;
            Ok((
                None,
                DebugLaunch {
                    kind: AdapterKind::Debugpy,
                    adapter,
                    adapter_args,
                    program: root.join(script),
                    args: program_args,
                    cwd,
                    env,
                    name: cfg.name.clone(),
                },
            ))
        }
        RunKind::Shell => {
            let words = split_args(&cfg.command)?;
            let prog = words
                .first()
                .cloned()
                .ok_or("The configuration has no command")?;
            let mut p = PathBuf::from(&prog);
            if p.is_relative() {
                p = cwd.join(p);
            }
            let (kind, adapter, adapter_args) = native_adapter(config)?;
            let mut args: Vec<String> = words[1..].to_vec();
            args.extend(program_args);
            Ok((
                None,
                DebugLaunch {
                    kind,
                    adapter,
                    adapter_args,
                    program: p,
                    args,
                    cwd,
                    env,
                    name: cfg.name.clone(),
                },
            ))
        }
        // placeholder: JVM debugging needs a JDWP debug adapter (java-debug), not bundled yet
        RunKind::Gradle | RunKind::Maven => Err(
            "Debugging Java/Kotlin needs a JDWP debug adapter, which Daedalus does not bundle yet"
                .into(),
        ),
        RunKind::Npm => {
            Err("Debugging Node needs js-debug, which Daedalus does not bundle yet".into())
        }
        RunKind::Uv => unreachable!("matched above"),
    }
}

impl AppState {
    pub(crate) fn load_breakpoints(&mut self) {
        let root = self.project.root.clone();
        self.debug.breakpoints = root
            .as_deref()
            .and_then(|r| {
                std::fs::read_to_string(crate::edition::project_file(r, "breakpoints.toml").0).ok()
            })
            .and_then(|t| toml::from_str::<BreakpointFile>(&t).ok())
            .map(|f| f.breakpoints)
            .unwrap_or_default();
    }

    fn save_breakpoints(&mut self) {
        let Some(root) = self.project.root.clone() else {
            return;
        };
        let path = file_path(&root);
        let result = if self.debug.breakpoints.is_empty() {
            if path.exists() {
                std::fs::remove_file(&path)
            } else {
                Ok(())
            }
        } else {
            let text = toml::to_string_pretty(&BreakpointFile {
                breakpoints: self.debug.breakpoints.clone(),
            })
            .unwrap_or_default();
            std::fs::create_dir_all(path.parent().expect("parent"))
                .and_then(|_| std::fs::write(&path, text))
        };
        if let Err(e) = result {
            self.report(format!("Cannot save breakpoints: {e}"), true);
        }
    }

    fn source_breakpoints(&self, path: &Path) -> Vec<SourceBreakpoint> {
        self.debug
            .breakpoints
            .iter()
            .filter(|b| b.enabled && b.path == path)
            .map(|b| SourceBreakpoint {
                line: b.line,
                condition: b.condition.clone(),
            })
            .collect()
    }

    fn all_source_breakpoints(&self) -> Vec<(PathBuf, Vec<SourceBreakpoint>)> {
        let files: BTreeSet<PathBuf> = self
            .debug
            .breakpoints
            .iter()
            .map(|b| b.path.clone())
            .collect();
        files
            .into_iter()
            .map(|p| {
                let b = self.source_breakpoints(&p);
                (p, b)
            })
            .collect()
    }

    /// Breakpoints of a file changed: tell a live session.
    fn breakpoints_changed(&mut self, path: &Path) {
        self.save_breakpoints();
        if self
            .debug
            .session
            .as_ref()
            .is_some_and(|s| !matches!(s.status, DebugStatus::Ended(_) | DebugStatus::Building))
        {
            let bps = self.source_breakpoints(path);
            self.effects
                .push(Command::DapRequest(DapRequest::SetBreakpoints {
                    path: path.to_path_buf(),
                    bps,
                }));
        }
    }

    fn dap(&mut self, r: DapRequest) {
        self.effects.push(Command::DapRequest(r));
    }

    fn live(&self) -> bool {
        self.debug.session.as_ref().is_some_and(|s| {
            matches!(
                s.status,
                DebugStatus::Running | DebugStatus::Paused { .. } | DebugStatus::Starting
            )
        })
    }

    pub(crate) fn debug_action(&mut self, action: DebugAction) {
        match action {
            DebugAction::Start => self.start_debug(),
            DebugAction::Continue => {
                if self
                    .debug
                    .session
                    .as_ref()
                    .is_some_and(DebugSession::paused)
                {
                    self.dap(DapRequest::Continue);
                } else if !self.live() {
                    self.start_debug();
                }
            }
            DebugAction::Pause if self.live() => self.dap(DapRequest::Pause),
            DebugAction::StepOver if self.paused() => self.dap(DapRequest::Next),
            DebugAction::StepInto if self.paused() => self.dap(DapRequest::StepIn),
            DebugAction::StepOut if self.paused() => self.dap(DapRequest::StepOut),
            DebugAction::Pause
            | DebugAction::StepOver
            | DebugAction::StepInto
            | DebugAction::StepOut => {}
            DebugAction::Stop => {
                if let Some(s) = &mut self.debug.session {
                    if !matches!(s.status, DebugStatus::Ended(_)) {
                        s.status = DebugStatus::Ended("Stopped".into());
                        s.frames.clear();
                    }
                    self.effects.push(Command::DapRequest(DapRequest::Stop));
                }
            }
            DebugAction::ToggleBreakpoint { path, line } => {
                if let Some(i) = self
                    .debug
                    .breakpoints
                    .iter()
                    .position(|b| b.path == path && b.line == line)
                {
                    self.debug.breakpoints.remove(i);
                } else {
                    self.debug.breakpoints.push(Breakpoint {
                        path: path.clone(),
                        line,
                        condition: None,
                        enabled: true,
                        verified: None,
                    });
                }
                self.breakpoints_changed(&path);
            }
            DebugAction::ToggleAtCaret => {
                let Some(tab) = self.active_tab() else { return };
                let Some(path) = tab.path.clone() else { return };
                let line = tab.buffer.cursor_line_col().line + 1;
                self.debug_action(DebugAction::ToggleBreakpoint { path, line });
            }
            DebugAction::ToggleEnabled(i) => {
                if let Some(b) = self.debug.breakpoints.get_mut(i) {
                    b.enabled = !b.enabled;
                    let p = b.path.clone();
                    self.breakpoints_changed(&p);
                }
            }
            DebugAction::SetCondition(i, cond) => {
                if let Some(b) = self.debug.breakpoints.get_mut(i) {
                    let c = cond.trim().to_owned();
                    b.condition = (!c.is_empty()).then_some(c);
                    let p = b.path.clone();
                    self.breakpoints_changed(&p);
                }
            }
            DebugAction::RemoveBreakpoint(i) => {
                if i < self.debug.breakpoints.len() {
                    let b = self.debug.breakpoints.remove(i);
                    self.breakpoints_changed(&b.path);
                }
            }
            DebugAction::OpenBreakpoint(i) => {
                if let Some(b) = self.debug.breakpoints.get(i).cloned() {
                    self.jump_to_line(&b.path, b.line);
                }
            }
            DebugAction::SelectFrame(i) => {
                let Some(s) = &mut self.debug.session else {
                    return;
                };
                let Some(f) = s.frames.get(i).cloned() else {
                    return;
                };
                s.selected_frame = i;
                s.scopes.clear();
                s.vars.clear();
                s.expanded.clear();
                self.dap(DapRequest::Scopes(f.id));
                self.refresh_watches();
                if let Some(p) = f.path {
                    self.jump_to_line(&p, f.line);
                }
            }
            DebugAction::ToggleVar(r) => {
                let Some(s) = &mut self.debug.session else {
                    return;
                };
                if !s.expanded.remove(&r) {
                    s.expanded.insert(r);
                    if !s.vars.contains_key(&r) {
                        self.dap(DapRequest::Variables(r));
                    }
                }
            }
            DebugAction::AddWatch(expr) => {
                let expr = expr.trim().to_owned();
                if !expr.is_empty() && !self.debug.watches.iter().any(|w| w.expr == expr) {
                    self.debug.watches.push(Watch { expr, value: None });
                    self.refresh_watches();
                }
            }
            DebugAction::RemoveWatch(i) => {
                if i < self.debug.watches.len() {
                    self.debug.watches.remove(i);
                }
            }
            DebugAction::SetEvalInput(t) => {
                if let Some(s) = &mut self.debug.session {
                    s.eval_input = t;
                }
            }
            DebugAction::Evaluate => {
                let frame = self.selected_frame_id();
                let Some(s) = &mut self.debug.session else {
                    return;
                };
                let expr = std::mem::take(&mut s.eval_input);
                if expr.trim().is_empty() {
                    return;
                }
                s.push("input", format!("> {expr}"));
                s.next_tag += 1;
                let tag = s.next_tag;
                s.evals.insert(tag, EvalTarget::Console);
                self.dap(DapRequest::Evaluate {
                    tag,
                    expr,
                    frame,
                    context: "repl".into(),
                });
            }
        }
    }

    fn paused(&self) -> bool {
        self.debug
            .session
            .as_ref()
            .is_some_and(DebugSession::paused)
    }

    fn selected_frame_id(&self) -> Option<i64> {
        let s = self.debug.session.as_ref()?;
        s.frames.get(s.selected_frame).map(|f| f.id)
    }

    fn refresh_watches(&mut self) {
        let frame = self.selected_frame_id();
        if !self.paused() {
            return;
        }
        let exprs: Vec<String> = self.debug.watches.iter().map(|w| w.expr.clone()).collect();
        for expr in exprs {
            let Some(s) = &mut self.debug.session else {
                return;
            };
            s.next_tag += 1;
            let tag = s.next_tag;
            s.evals.insert(tag, EvalTarget::Watch(expr.clone()));
            self.dap(DapRequest::Evaluate {
                tag,
                expr,
                frame,
                context: "watch".into(),
            });
        }
    }

    fn jump_to_line(&mut self, path: &Path, line: usize) {
        let cmd = Command::JumpToDiagnostic {
            path: path.to_path_buf(),
            line: line.saturating_sub(1),
            col: 0,
            unit: crate::lsp::ColumnUnit::Utf8,
        };
        if let Some(e) = self.apply_inner(cmd) {
            self.effects.push(e);
        }
    }

    /// Run › Debug: the selected configuration's before-launch steps in
    /// the Run console, then the debugger.
    fn start_debug(&mut self) {
        if self.live() {
            self.report("A debug session is already running", true);
            return;
        }
        let Some(root) = self.project.root.clone() else {
            self.report("Open a project to debug it", true);
            return;
        };
        let Some(cfg) = self
            .run
            .configs
            .get(self.run.selected)
            .or(self.run.configs.first())
            .cloned()
        else {
            self.start_debug_now();
            return;
        };
        if cfg.before_launch.is_empty() {
            self.start_debug_now();
            return;
        }
        match self.before_launch_steps(&root, &cfg) {
            Ok(mut steps) => {
                if cfg.save_before_launch && !self.save_all_pub() {
                    return;
                }
                steps.push(crate::state::Queued::Debug);
                self.run_queue(steps);
            }
            Err(e) => self.report(format!("Cannot debug {}: {e}", cfg.name), true),
        }
    }

    /// Start the debugger for the selected configuration now (its
    /// before-launch steps already ran, or it has none).
    pub(crate) fn start_debug_now(&mut self) {
        if self.live() {
            self.report("A debug session is already running", true);
            return;
        }
        let Some(root) = self.project.root.clone() else {
            self.report("Open a project to debug it", true);
            return;
        };
        let Some(cfg) = self
            .run
            .configs
            .get(self.run.selected)
            .or(self.run.configs.first())
            .cloned()
        else {
            self.report(
                "Nothing to debug: add a configuration in Run › Edit Configurations…",
                true,
            );
            return;
        };
        let (prep, launch) = match debug_plan(&root, &cfg, &self.config, &self.launch_macros()) {
            Ok(p) => p,
            Err(e) => {
                self.report(e, true);
                return;
            }
        };
        if cfg.save_before_launch && !self.save_all_pub() {
            return;
        }
        let mut s = DebugSession {
            name: cfg.name.clone(),
            adapter: launch.kind,
            status: if prep.is_some() {
                DebugStatus::Building
            } else {
                DebugStatus::Starting
            },
            frames: Vec::new(),
            selected_frame: 0,
            scopes: Vec::new(),
            vars: HashMap::new(),
            expanded: BTreeSet::new(),
            threads: Vec::new(),
            console: Vec::new(),
            eval_input: String::new(),
            next_tag: 0,
            evals: HashMap::new(),
        };
        if let Some(p) = &prep {
            s.push("dim", format!("$ {}", p.command_line()));
        }
        s.push(
            "dim",
            format!(
                "Debugging {} with {}",
                launch.program.display(),
                launch.kind.name()
            ),
        );
        self.debug.session = Some(s);
        for b in &mut self.debug.breakpoints {
            b.verified = None;
        }
        self.layout.bottom = Some(WindowId::Debugger);
        let breakpoints = self.all_source_breakpoints();
        self.effects.push(Command::DebugStart {
            prep,
            launch: Box::new(launch),
            breakpoints,
        });
    }

    /// The build step before debugging finished.
    pub(crate) fn debug_prepared(&mut self, result: Result<String, String>) {
        let Some(s) = &mut self.debug.session else {
            return;
        };
        match result {
            Ok(out) => {
                let tail: Vec<&str> = out.lines().rev().take(3).collect();
                for l in tail.into_iter().rev() {
                    s.push("dim", l);
                }
                s.status = DebugStatus::Starting;
            }
            Err(e) => {
                s.push("stderr", format!("Build failed: {e}"));
                s.status = DebugStatus::Ended("Build failed".into());
            }
        }
    }

    pub(crate) fn dap_event(&mut self, ev: DapEvent) {
        let Some(s) = &mut self.debug.session else {
            return;
        };
        match ev {
            DapEvent::Send(_) => {}
            DapEvent::Started => s.status = DebugStatus::Running,
            DapEvent::Stopped {
                reason,
                description,
                ..
            } => {
                s.status = DebugStatus::Paused {
                    reason: description.unwrap_or(reason),
                };
                s.frames.clear();
                s.scopes.clear();
                s.vars.clear();
                s.expanded.clear();
                s.selected_frame = 0;
            }
            DapEvent::Continued => {
                s.status = DebugStatus::Running;
                s.frames.clear();
            }
            DapEvent::Threads(t) => s.threads = t,
            DapEvent::Frames(frames) => {
                let first = frames.first().cloned();
                let at_breakpoint = matches!(&s.status, DebugStatus::Paused { reason } if reason.contains("breakpoint"));
                if at_breakpoint
                    && let Some(Frame {
                        path: Some(p),
                        line,
                        ..
                    }) = &first
                {
                    for b in self
                        .debug
                        .breakpoints
                        .iter_mut()
                        .filter(|b| &b.path == p && b.line == *line)
                    {
                        b.verified = Some(true);
                    }
                }
                s.frames = frames;
                if let Some(Frame {
                    path: Some(p),
                    line,
                    ..
                }) = first
                {
                    let label = format!(
                        "{}:{line}",
                        p.file_name().unwrap_or_default().to_string_lossy()
                    );
                    s.push("dim", format!("Paused at {label}"));
                    self.jump_to_line(&p, line);
                }
                self.refresh_watches();
            }
            DapEvent::Scopes { scopes, .. } => s.scopes = scopes,
            DapEvent::Variables { reference, vars } => {
                s.vars.insert(reference, vars);
            }
            DapEvent::Output { category, text } => s.push(&category, text),
            DapEvent::Evaluated { tag, result } => match s.evals.remove(&tag) {
                Some(EvalTarget::Console) => match result {
                    Ok(v) => s.push("result", v),
                    Err(e) => s.push("stderr", e),
                },
                Some(EvalTarget::Watch(expr)) => {
                    if let Some(w) = self.debug.watches.iter_mut().find(|w| w.expr == expr) {
                        w.value = Some(result);
                    }
                }
                None => {}
            },
            DapEvent::Breakpoints { path, lines } => {
                for b in self
                    .debug
                    .breakpoints
                    .iter_mut()
                    .filter(|b| b.path == path && b.enabled)
                {
                    b.verified = Some(lines.iter().any(|(l, v)| *l == b.line && *v));
                }
            }
            DapEvent::BreakpointChanged {
                path,
                line,
                verified,
            } => {
                for b in self.debug.breakpoints.iter_mut() {
                    if b.line == line && path.as_ref().is_none_or(|p| *p == b.path) {
                        b.verified = Some(verified);
                    }
                }
            }
            DapEvent::Exited(code) => {
                s.push(
                    "dim",
                    format!(
                        "Process finished with exit code {}",
                        code.map_or("?".into(), |c| c.to_string())
                    ),
                );
            }
            DapEvent::Terminated => {
                if !matches!(s.status, DebugStatus::Ended(_)) {
                    s.status = DebugStatus::Ended("Finished".into());
                }
                s.frames.clear();
                self.effects.push(Command::DapRequest(DapRequest::Stop));
            }
            DapEvent::Error(e) => s.push("stderr", e),
        }
    }

    /// Breakpoint lines of a file, for the gutter: (line, enabled, verified).
    pub fn breakpoint_lines(&self, path: &Path) -> Vec<(usize, bool, Option<bool>)> {
        self.debug
            .breakpoints
            .iter()
            .filter(|b| b.path == path)
            .map(|b| (b.line, b.enabled, b.verified))
            .collect()
    }

    /// The line the debugger is paused on in `path` (one-based).
    pub fn paused_line(&self, path: &Path) -> Option<usize> {
        let s = self.debug.session.as_ref().filter(|s| s.paused())?;
        let (p, l) = s.location()?;
        (p == path).then_some(l)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_for_cargo_shell_and_jvm() {
        // Shared code, exercised with every language.
        let _langs = crate::edition::all_languages();
        let d = std::env::temp_dir().join(format!("daedalus-dbgplan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("Cargo.toml"), "[package]\nname = \"maze-app\"\n").unwrap();
        let cfg = RunConfig::new("maze", RunKind::Cargo);
        match debug_plan(&d, &cfg, &Config::default(), &Default::default()) {
            Ok((Some(prep), l)) => {
                assert!(prep.args.iter().any(|a| a == "build"));
                assert_eq!(l.program, d.join("target/debug/maze-app"));
            }
            Ok(_) => panic!("cargo builds first"),
            Err(e) => assert!(e.contains("gdb"), "{e}"),
        }
        let mut shell = RunConfig::new("bin", RunKind::Shell);
        shell.command = "./build/maze --size 8".into();
        if let Ok((None, l)) = debug_plan(&d, &shell, &Config::default(), &Default::default()) {
            assert_eq!(l.program, d.join("./build/maze"));
            assert_eq!(l.args, ["--size", "8"]);
        }
        let gradle = RunConfig::new("app", RunKind::Gradle);
        assert!(
            debug_plan(&d, &gradle, &Config::default(), &Default::default())
                .unwrap_err()
                .contains("JDWP")
        );
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn session_events_breakpoints_and_watches() {
        let d = std::env::temp_dir().join(format!("daedalus-dbgsess-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let src = d.join("maze.c");
        std::fs::write(
            &src,
            "int main(void) {\n    int w = 21;\n    return w;\n}\n",
        )
        .unwrap();
        let mut s = AppState::default();
        s.apply(Command::OpenProject(d.clone()));
        let root = s.project.root.clone().unwrap();
        let src = root.join("maze.c");
        s.apply(Command::Debug(DebugAction::ToggleBreakpoint {
            path: src.clone(),
            line: 3,
        }));
        assert_eq!(s.breakpoint_lines(&src), [(3, true, None)]);
        assert!(file_path(&root).is_file(), "saved");
        s.apply(Command::Debug(DebugAction::AddWatch("w * 2".into())));

        // A session as the app would drive it.
        s.debug.session = Some(DebugSession {
            name: "maze".into(),
            adapter: AdapterKind::Gdb,
            status: DebugStatus::Running,
            frames: vec![],
            selected_frame: 0,
            scopes: vec![],
            vars: HashMap::new(),
            expanded: BTreeSet::new(),
            threads: vec![],
            console: vec![],
            eval_input: String::new(),
            next_tag: 0,
            evals: HashMap::new(),
        });
        s.apply(Command::Dap(DapEvent::Breakpoints {
            path: src.clone(),
            lines: vec![(3, true)],
        }));
        assert_eq!(s.breakpoint_lines(&src), [(3, true, Some(true))]);
        s.apply(Command::Dap(DapEvent::Stopped {
            reason: "breakpoint".into(),
            thread: Some(1),
            description: None,
        }));
        let fx = s.apply(Command::Dap(DapEvent::Frames(vec![Frame {
            id: 7,
            name: "main".into(),
            path: Some(src.clone()),
            line: 3,
        }])));
        assert_eq!(s.paused_line(&src), Some(3));
        assert_eq!(
            s.active_tab().unwrap().buffer.cursor_line_col().line,
            2,
            "editor shows the stop"
        );
        let Some(Command::DapRequest(DapRequest::Evaluate {
            tag, expr, frame, ..
        })) = fx
            .iter()
            .find(|c| matches!(c, Command::DapRequest(DapRequest::Evaluate { .. })))
            .cloned()
        else {
            panic!("watches are evaluated on stop: {fx:?}");
        };
        assert_eq!((expr.as_str(), frame), ("w * 2", Some(7)));
        s.apply(Command::Dap(DapEvent::Evaluated {
            tag,
            result: Ok("42".into()),
        }));
        assert_eq!(s.debug.watches[0].value, Some(Ok("42".into())));

        // Step over is sent only while paused; console evaluate echoes.
        let fx = s.apply(Command::Debug(DebugAction::StepOver));
        assert!(fx.contains(&Command::DapRequest(DapRequest::Next)));
        s.apply(Command::Debug(DebugAction::SetEvalInput("w".into())));
        let fx = s.apply(Command::Debug(DebugAction::Evaluate));
        let Some(Command::DapRequest(DapRequest::Evaluate { tag, .. })) = fx.into_iter().next()
        else {
            panic!()
        };
        s.apply(Command::Dap(DapEvent::Evaluated {
            tag,
            result: Ok("21".into()),
        }));
        let console: Vec<&str> = s
            .debug
            .session
            .as_ref()
            .unwrap()
            .console
            .iter()
            .map(|(_, t)| t.as_str())
            .collect();
        assert!(
            console.contains(&"> w") && console.contains(&"21"),
            "{console:?}"
        );

        // A breakpoint toggled mid-session is sent at once.
        let fx = s.apply(Command::Debug(DebugAction::ToggleBreakpoint {
            path: src.clone(),
            line: 2,
        }));
        assert!(fx.iter().any(|c| matches!(c, Command::DapRequest(DapRequest::SetBreakpoints { bps, .. }) if bps.len() == 2)));
        s.apply(Command::Dap(DapEvent::Terminated));
        assert!(matches!(
            s.debug.session.as_ref().unwrap().status,
            DebugStatus::Ended(_)
        ));
        assert_eq!(s.paused_line(&src), None);
        let _ = std::fs::remove_dir_all(d);
    }
}
