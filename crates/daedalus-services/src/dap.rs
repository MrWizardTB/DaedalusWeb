//! Debug Adapter Protocol client (the protocol half; the app layer runs
//! the adapter process). Framing is the same Content-Length format as LSP.
//!
//! Flow: initialize → (launch) → `initialized` event → setBreakpoints per
//! file → configurationDone. gdb's adapter (`gdb -i=dap`) sends
//! `initialized` right after `initialize` and starts the program on
//! `launch`, so for it launch goes last.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

/// Which debug adapter is talking.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdapterKind {
    Gdb,
    LldbDap,
    Debugpy,
}

impl AdapterKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Gdb => "gdb",
            Self::LldbDap => "lldb-dap",
            Self::Debugpy => "debugpy",
        }
    }
}

/// How to start an adapter and what to launch in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DebugLaunch {
    pub kind: AdapterKind,
    /// Adapter executable and its arguments.
    pub adapter: PathBuf,
    pub adapter_args: Vec<String>,
    /// The program being debugged and its arguments.
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
    /// Shown in the toolbar ("MazeApp").
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceBreakpoint {
    /// One-based line.
    pub line: usize,
    pub condition: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub id: i64,
    pub name: String,
    pub path: Option<PathBuf>,
    /// One-based.
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variable {
    pub name: String,
    pub value: String,
    pub ty: String,
    /// > 0 when it has children.
    pub reference: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scope {
    pub name: String,
    pub reference: i64,
    pub expensive: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DapEvent {
    Send(Value),
    /// The adapter accepted the configuration; the program runs.
    Started,
    Stopped {
        reason: String,
        thread: Option<i64>,
        description: Option<String>,
    },
    Continued,
    Threads(Vec<(i64, String)>),
    Frames(Vec<Frame>),
    Scopes {
        frame: i64,
        scopes: Vec<Scope>,
    },
    Variables {
        reference: i64,
        vars: Vec<Variable>,
    },
    Output {
        category: String,
        text: String,
    },
    /// Answer to an evaluate request tagged by the caller.
    Evaluated {
        tag: u64,
        result: Result<String, String>,
    },
    /// Verified lines of one file's breakpoints.
    Breakpoints {
        path: PathBuf,
        lines: Vec<(usize, bool)>,
    },
    /// One breakpoint was resolved later (gdb loads symbols on launch).
    BreakpointChanged {
        path: Option<PathBuf>,
        line: usize,
        verified: bool,
    },
    Exited(Option<i64>),
    Terminated,
    Error(String),
}

#[derive(Clone, Debug)]
enum Pending {
    Initialize,
    Launch,
    ConfigurationDone,
    SetBreakpoints(PathBuf),
    Threads,
    StackTrace,
    Scopes(i64),
    Variables(i64),
    Evaluate(u64),
    Other(String),
}

#[derive(Debug)]
pub struct DapClient {
    pub kind: AdapterKind,
    next_seq: i64,
    pending: HashMap<i64, Pending>,
    launch: Value,
    /// Breakpoints to send on `initialized`.
    breakpoints: Vec<(PathBuf, Vec<SourceBreakpoint>)>,
    launched: bool,
    configured: bool,
    /// Thread that stopped last (stepping acts on it).
    pub thread: Option<i64>,
}

impl DapClient {
    pub fn new(launch: &DebugLaunch, breakpoints: Vec<(PathBuf, Vec<SourceBreakpoint>)>) -> Self {
        let env: serde_json::Map<String, Value> = launch
            .env
            .iter()
            .map(|(k, v)| (k.clone(), Value::String(v.clone())))
            .collect();
        let mut args = json!({
            "program": launch.program,
            "args": launch.args,
            "cwd": launch.cwd,
        });
        if !env.is_empty() {
            args["env"] = Value::Object(env);
        }
        if launch.kind == AdapterKind::Debugpy {
            args["console"] = json!("internalConsole");
            args["justMyCode"] = json!(true);
        }
        Self {
            kind: launch.kind,
            next_seq: 1,
            pending: HashMap::new(),
            launch: args,
            breakpoints,
            launched: false,
            configured: false,
            thread: None,
        }
    }

    fn request(&mut self, command: &str, arguments: Value, what: Pending) -> Value {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.pending.insert(seq, what);
        json!({"seq": seq, "type": "request", "command": command, "arguments": arguments})
    }

    pub fn initialize(&mut self) -> Value {
        self.request(
            "initialize",
            json!({
                "clientID": "daedalus",
                "clientName": crate::edition::PRODUCT_NAME,
                "adapterID": self.kind.name(),
                "linesStartAt1": true,
                "columnsStartAt1": true,
                "pathFormat": "path",
                "supportsVariableType": true,
                "supportsRunInTerminalRequest": false
            }),
            Pending::Initialize,
        )
    }

    fn launch_request(&mut self) -> Value {
        self.launched = true;
        let args = self.launch.clone();
        self.request("launch", args, Pending::Launch)
    }

    fn breakpoints_request(&mut self, path: &Path, bps: &[SourceBreakpoint]) -> Value {
        let list: Vec<Value> = bps
            .iter()
            .map(|b| match &b.condition {
                Some(c) if !c.trim().is_empty() => json!({"line": b.line, "condition": c}),
                _ => json!({"line": b.line}),
            })
            .collect();
        self.request(
            "setBreakpoints",
            json!({"source": {"path": path, "name": path.file_name().map(|n| n.to_string_lossy().into_owned())}, "breakpoints": list}),
            Pending::SetBreakpoints(path.to_path_buf()),
        )
    }

    /// Breakpoints of one file changed while debugging.
    pub fn set_breakpoints(&mut self, path: &Path, bps: &[SourceBreakpoint]) -> Option<Value> {
        if let Some(e) = self.breakpoints.iter_mut().find(|(p, _)| p == path) {
            e.1 = bps.to_vec();
        } else {
            self.breakpoints.push((path.to_path_buf(), bps.to_vec()));
        }
        self.configured.then(|| self.breakpoints_request(path, bps))
    }

    fn thread_args(&self) -> Value {
        json!({"threadId": self.thread.unwrap_or(1)})
    }

    pub fn continue_(&mut self) -> Value {
        let a = self.thread_args();
        self.request("continue", a, Pending::Other("continue".into()))
    }

    pub fn step_over(&mut self) -> Value {
        let a = self.thread_args();
        self.request("next", a, Pending::Other("next".into()))
    }

    pub fn step_in(&mut self) -> Value {
        let a = self.thread_args();
        self.request("stepIn", a, Pending::Other("stepIn".into()))
    }

    pub fn step_out(&mut self) -> Value {
        let a = self.thread_args();
        self.request("stepOut", a, Pending::Other("stepOut".into()))
    }

    pub fn pause(&mut self) -> Value {
        let a = self.thread_args();
        self.request("pause", a, Pending::Other("pause".into()))
    }

    pub fn disconnect(&mut self) -> Value {
        self.request(
            "disconnect",
            json!({"terminateDebuggee": true}),
            Pending::Other("disconnect".into()),
        )
    }

    pub fn scopes(&mut self, frame: i64) -> Value {
        self.request("scopes", json!({"frameId": frame}), Pending::Scopes(frame))
    }

    pub fn variables(&mut self, reference: i64) -> Value {
        self.request(
            "variables",
            json!({"variablesReference": reference}),
            Pending::Variables(reference),
        )
    }

    pub fn evaluate(&mut self, tag: u64, expr: &str, frame: Option<i64>, context: &str) -> Value {
        let mut a = json!({"expression": expr, "context": context});
        if let Some(f) = frame {
            a["frameId"] = json!(f);
        }
        self.request("evaluate", a, Pending::Evaluate(tag))
    }

    fn configure(&mut self, out: &mut Vec<DapEvent>) {
        for (path, bps) in self.breakpoints.clone() {
            let m = self.breakpoints_request(&path, &bps);
            out.push(DapEvent::Send(m));
        }
        // Stop on nothing but breakpoints for exceptions.
        let m = self.request(
            "setExceptionBreakpoints",
            json!({"filters": []}),
            Pending::Other("setExceptionBreakpoints".into()),
        );
        out.push(DapEvent::Send(m));
        let m = self.request("configurationDone", json!({}), Pending::ConfigurationDone);
        out.push(DapEvent::Send(m));
        self.configured = true;
    }

    pub fn handle(&mut self, msg: Value) -> Vec<DapEvent> {
        let mut out = Vec::new();
        match msg.get("type").and_then(Value::as_str) {
            Some("response") => self.response(&msg, &mut out),
            Some("event") => self.event(&msg, &mut out),
            Some("request") => {
                // Reverse requests (runInTerminal, startDebugging): refuse politely.
                let seq = msg.get("seq").cloned().unwrap_or(json!(0));
                let cmd = msg.get("command").cloned().unwrap_or(json!(""));
                out.push(DapEvent::Send(json!({
                    "seq": 0, "type": "response", "request_seq": seq, "command": cmd,
                    "success": false, "message": "not supported"
                })));
            }
            _ => {}
        }
        out
    }

    fn response(&mut self, msg: &Value, out: &mut Vec<DapEvent>) {
        let Some(what) = msg
            .get("request_seq")
            .and_then(Value::as_i64)
            .and_then(|s| self.pending.remove(&s))
        else {
            return;
        };
        let ok = msg.get("success").and_then(Value::as_bool).unwrap_or(false);
        let body = msg.get("body").cloned().unwrap_or(Value::Null);
        let error = || {
            msg.get("message")
                .and_then(Value::as_str)
                .or_else(|| body.pointer("/error/format").and_then(Value::as_str))
                .unwrap_or("request failed")
                .to_owned()
        };
        match what {
            Pending::Initialize => {
                if !ok {
                    out.push(DapEvent::Error(format!("initialize: {}", error())));
                    return;
                }
                // Adapters other than gdb want launch before `initialized`.
                if self.kind != AdapterKind::Gdb {
                    let m = self.launch_request();
                    out.push(DapEvent::Send(m));
                }
            }
            Pending::Launch => {
                if !ok {
                    out.push(DapEvent::Error(format!("launch: {}", error())));
                }
            }
            Pending::ConfigurationDone => {
                if self.kind == AdapterKind::Gdb && !self.launched {
                    let m = self.launch_request();
                    out.push(DapEvent::Send(m));
                }
                out.push(DapEvent::Started);
            }
            Pending::SetBreakpoints(path) => {
                let lines = body
                    .get("breakpoints")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .map(|b| {
                                (
                                    b.get("line").and_then(Value::as_u64).unwrap_or(0) as usize,
                                    b.get("verified").and_then(Value::as_bool).unwrap_or(false),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                out.push(DapEvent::Breakpoints { path, lines });
            }
            Pending::Threads => {
                let threads = body
                    .get("threads")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|t| {
                                Some((
                                    t.get("id")?.as_i64()?,
                                    t.get("name")
                                        .and_then(Value::as_str)
                                        .unwrap_or("")
                                        .to_owned(),
                                ))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                out.push(DapEvent::Threads(threads));
            }
            Pending::StackTrace => {
                let frames: Vec<Frame> = body
                    .get("stackFrames")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|f| {
                                Some(Frame {
                                    id: f.get("id")?.as_i64()?,
                                    name: f
                                        .get("name")
                                        .and_then(Value::as_str)
                                        .unwrap_or("?")
                                        .to_owned(),
                                    path: f
                                        .pointer("/source/path")
                                        .and_then(Value::as_str)
                                        .map(PathBuf::from),
                                    line: f.get("line").and_then(Value::as_u64).unwrap_or(0)
                                        as usize,
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                // Top frame's variables right away.
                if let Some(top) = frames.first() {
                    let m = self.scopes(top.id);
                    out.push(DapEvent::Send(m));
                }
                out.push(DapEvent::Frames(frames));
            }
            Pending::Scopes(frame) => {
                let scopes: Vec<Scope> = body
                    .get("scopes")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|s| {
                                Some(Scope {
                                    name: s
                                        .get("name")
                                        .and_then(Value::as_str)
                                        .unwrap_or("")
                                        .to_owned(),
                                    reference: s.get("variablesReference")?.as_i64()?,
                                    expensive: s
                                        .get("expensive")
                                        .and_then(Value::as_bool)
                                        .unwrap_or(false),
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                for s in scopes.iter().filter(|s| !s.expensive && s.reference > 0) {
                    let m = self.variables(s.reference);
                    out.push(DapEvent::Send(m));
                }
                out.push(DapEvent::Scopes { frame, scopes });
            }
            Pending::Variables(reference) => {
                let vars = body
                    .get("variables")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .map(|v| Variable {
                                name: v
                                    .get("name")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_owned(),
                                value: v
                                    .get("value")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_owned(),
                                ty: v
                                    .get("type")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_owned(),
                                reference: v
                                    .get("variablesReference")
                                    .and_then(Value::as_i64)
                                    .unwrap_or(0),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                out.push(DapEvent::Variables { reference, vars });
            }
            Pending::Evaluate(tag) => {
                let result = if ok {
                    Ok(body
                        .get("result")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned())
                } else {
                    Err(error())
                };
                out.push(DapEvent::Evaluated { tag, result });
            }
            Pending::Other(cmd) => {
                if !ok && cmd != "disconnect" {
                    out.push(DapEvent::Error(format!("{cmd}: {}", error())));
                }
            }
        }
    }

    fn event(&mut self, msg: &Value, out: &mut Vec<DapEvent>) {
        let body = msg.get("body").cloned().unwrap_or(Value::Null);
        match msg.get("event").and_then(Value::as_str).unwrap_or("") {
            "initialized" => self.configure(out),
            "stopped" => {
                let thread = body.get("threadId").and_then(Value::as_i64);
                if thread.is_some() {
                    self.thread = thread;
                }
                let m = self.request(
                    "stackTrace",
                    json!({"threadId": self.thread.unwrap_or(1), "startFrame": 0, "levels": 64}),
                    Pending::StackTrace,
                );
                out.push(DapEvent::Send(m));
                let m = self.request("threads", Value::Null, Pending::Threads);
                out.push(DapEvent::Send(m));
                out.push(DapEvent::Stopped {
                    reason: body
                        .get("reason")
                        .and_then(Value::as_str)
                        .unwrap_or("pause")
                        .to_owned(),
                    thread,
                    description: body
                        .get("description")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                });
            }
            "continued" => out.push(DapEvent::Continued),
            "breakpoint" => {
                let bp = body.get("breakpoint").cloned().unwrap_or(Value::Null);
                out.push(DapEvent::BreakpointChanged {
                    path: bp
                        .pointer("/source/path")
                        .and_then(Value::as_str)
                        .map(PathBuf::from),
                    line: bp.get("line").and_then(Value::as_u64).unwrap_or(0) as usize,
                    verified: bp.get("verified").and_then(Value::as_bool).unwrap_or(false),
                });
            }
            "output" => {
                let category = body
                    .get("category")
                    .and_then(Value::as_str)
                    .unwrap_or("console")
                    .to_owned();
                if category == "telemetry" {
                    return;
                }
                let text = body
                    .get("output")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                out.push(DapEvent::Output { category, text });
            }
            "exited" => out.push(DapEvent::Exited(
                body.get("exitCode").and_then(Value::as_i64),
            )),
            "terminated" => out.push(DapEvent::Terminated),
            _ => {}
        }
    }
}

/// gdb's adapter when gdb ≥ 14 is installed (it has `-i=dap`).
pub fn find_adapter(kind: AdapterKind) -> Option<(PathBuf, Vec<String>)> {
    find_adapter_in(kind, None)
}

/// Python interpreters to try, the project's own first: its virtual
/// environment (`.venv`, `venv`, `env`; uv makes `.venv`), the active
/// `VIRTUAL_ENV` / `CONDA_PREFIX`, then `PATH` (pyenv shims are there),
/// and the `py -3` launcher on Windows. Each comes with the arguments that
/// go before a script. The Windows Store stub (`…\WindowsApps\python3.exe`,
/// which only opens the Store) is skipped.
pub fn python_candidates(root: Option<&Path>) -> Vec<(PathBuf, Vec<String>)> {
    let in_env = |env: &Path| {
        if cfg!(windows) {
            env.join("Scripts").join("python.exe")
        } else {
            env.join("bin").join("python")
        }
    };
    let mut found: Vec<PathBuf> = Vec::new();
    if let Some(r) = root {
        found.extend([".venv", "venv", "env"].map(|e| in_env(&r.join(e))));
    }
    if let Some(v) = std::env::var_os("VIRTUAL_ENV") {
        found.push(in_env(Path::new(&v)));
    }
    if let Some(c) = std::env::var_os("CONDA_PREFIX") {
        let c = PathBuf::from(c);
        found.push(if cfg!(windows) {
            c.join("python.exe")
        } else {
            c.join("bin").join("python")
        });
    }
    let mut out: Vec<(PathBuf, Vec<String>)> = Vec::new();
    for p in found.into_iter().filter(|p| p.is_file()) {
        if !out.iter().any(|(q, _)| *q == p) {
            out.push((p, Vec::new()));
        }
    }
    for name in ["python3", "python"] {
        if let Some(p) = crate::lsp::which(name).map(PathBuf::from)
            && !p.to_string_lossy().contains("WindowsApps")
            && !out.iter().any(|(q, _)| *q == p)
        {
            out.push((p, Vec::new()));
        }
    }
    if cfg!(windows)
        && let Some(py) = crate::lsp::which("py")
    {
        out.push((PathBuf::from(py), vec!["-3".into()]));
    }
    out
}

/// `lldb-dap` on `PATH`, else (macOS) the one Xcode ships, which is not on
/// `PATH`: `xcrun -f lldb-dap`.
fn lldb_dap() -> Option<PathBuf> {
    let which = |exe: &str| crate::lsp::which(exe).map(PathBuf::from);
    which("lldb-dap")
        .or_else(|| which("lldb-vscode"))
        .or_else(|| {
            if !cfg!(target_os = "macos") {
                return None;
            }
            let out = std::process::Command::new("xcrun")
                .args(["-f", "lldb-dap"])
                .stderr(std::process::Stdio::null())
                .output()
                .ok()?;
            let p = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
            (out.status.success() && p.is_file()).then_some(p)
        })
}

/// The adapter for `kind`, looking in the project at `root` first where
/// that matters (Python: the project's interpreter must have debugpy).
pub fn find_adapter_in(kind: AdapterKind, root: Option<&Path>) -> Option<(PathBuf, Vec<String>)> {
    if kind == AdapterKind::LldbDap {
        return lldb_dap().map(|p| (p, Vec::new()));
    }
    if kind == AdapterKind::Debugpy {
        return python_candidates(root).into_iter().find_map(|(py, pre)| {
            let ok = crate::lsp::tool_command(&py)
                .args(&pre)
                .args(["-c", "import debugpy"])
                .output()
                .ok()?
                .status
                .success();
            let mut args = pre;
            args.extend(["-m".into(), "debugpy.adapter".into()]);
            ok.then_some((py, args))
        });
    }
    let which = |exe: &str| crate::lsp::which(exe).map(PathBuf::from);
    match kind {
        AdapterKind::Gdb => {
            let gdb = which("gdb")?;
            let out = crate::lsp::tool_command(&gdb)
                .arg("--version")
                .output()
                .ok()?;
            let first = String::from_utf8_lossy(&out.stdout)
                .lines()
                .next()
                .unwrap_or("")
                .to_owned();
            let major: u32 = first
                .split_whitespace()
                .rev()
                .find_map(|w| w.split('.').next()?.parse().ok())
                .unwrap_or(0);
            (major >= 14).then(|| (gdb, vec!["-q".into(), "-i=dap".into()]))
        }
        // Handled above.
        AdapterKind::LldbDap | AdapterKind::Debugpy => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_projects_venv_comes_before_path() {
        let root = std::env::temp_dir().join(format!("daedalus-venv-{}", std::process::id()));
        let py = if cfg!(windows) {
            root.join(".venv").join("Scripts").join("python.exe")
        } else {
            root.join(".venv").join("bin").join("python")
        };
        std::fs::create_dir_all(py.parent().unwrap()).unwrap();
        std::fs::write(&py, "").unwrap();
        let c = python_candidates(Some(&root));
        assert_eq!(
            c.first().map(|(p, a)| (p, a.len())),
            Some((&py, 0)),
            "{c:?}"
        );
        assert!(
            !c.iter()
                .any(|(p, _)| p.to_string_lossy().contains("WindowsApps"))
        );
        let _ = std::fs::remove_dir_all(root);
    }

    fn launch(kind: AdapterKind) -> DebugLaunch {
        DebugLaunch {
            kind,
            adapter: "gdb".into(),
            adapter_args: vec![],
            program: "/p/target/debug/maze".into(),
            args: vec!["--size".into(), "8".into()],
            cwd: "/p".into(),
            env: vec![],
            name: "maze".into(),
        }
    }

    fn sends(ev: &[DapEvent]) -> Vec<String> {
        ev.iter()
            .filter_map(|e| match e {
                DapEvent::Send(m) => m["command"].as_str().map(str::to_owned),
                _ => None,
            })
            .collect()
    }

    fn reply(req: &Value, body: Value) -> Value {
        json!({"type": "response", "request_seq": req["seq"], "success": true, "command": req["command"], "body": body})
    }

    #[test]
    fn gdb_flow_sets_breakpoints_before_launch_then_inspects_a_stop() {
        let bp = vec![(
            "/p/src/main.rs".into(),
            vec![SourceBreakpoint {
                line: 27,
                condition: Some("width > 64".into()),
            }],
        )];
        let mut c = DapClient::new(&launch(AdapterKind::Gdb), bp);
        let init = c.initialize();
        assert!(
            sends(&c.handle(reply(&init, json!({})))).is_empty(),
            "gdb: no launch yet"
        );
        let ev = c.handle(json!({"type": "event", "event": "initialized"}));
        assert_eq!(
            sends(&ev),
            [
                "setBreakpoints",
                "setExceptionBreakpoints",
                "configurationDone"
            ]
        );
        let DapEvent::Send(set) = &ev[0] else {
            panic!()
        };
        assert_eq!(
            set["arguments"]["breakpoints"][0],
            json!({"line": 27, "condition": "width > 64"})
        );
        let DapEvent::Send(done) = &ev[2] else {
            panic!()
        };
        let ev = c.handle(reply(done, Value::Null));
        assert_eq!(sends(&ev), ["launch"]);
        let DapEvent::Send(l) = &ev[0] else { panic!() };
        assert_eq!(l["arguments"]["program"], "/p/target/debug/maze");
        assert!(ev.contains(&DapEvent::Started));

        // A stop asks for the stack, then scopes, then variables.
        let ev = c.handle(json!({"type": "event", "event": "stopped", "body": {"reason": "breakpoint", "threadId": 1}}));
        assert_eq!(sends(&ev), ["stackTrace", "threads"]);
        let DapEvent::Send(st) = &ev[0] else { panic!() };
        let ev = c.handle(reply(
            st,
            json!({"stackFrames": [
            {"id": 1000, "name": "maze::solve", "line": 27, "source": {"path": "/p/src/main.rs"}},
            {"id": 1001, "name": "maze::main", "line": 14, "source": {"path": "/p/src/main.rs"}}]}),
        ));
        assert_eq!(sends(&ev), ["scopes"]);
        assert!(matches!(&ev[1], DapEvent::Frames(f) if f.len() == 2 && f[0].line == 27));
        let DapEvent::Send(sc) = &ev[0] else { panic!() };
        let ev = c.handle(reply(
            sc,
            json!({"scopes": [
            {"name": "Locals", "variablesReference": 5, "expensive": false},
            {"name": "Registers", "variablesReference": 6, "expensive": true}]}),
        ));
        assert_eq!(
            sends(&ev),
            ["variables"],
            "expensive scopes wait for a click"
        );
        let DapEvent::Send(v) = &ev[0] else { panic!() };
        let ev = c.handle(reply(v, json!({"variables": [{"name": "queue", "value": "size = 3", "type": "VecDeque<Cell>", "variablesReference": 9}]})));
        assert_eq!(
            ev,
            [DapEvent::Variables {
                reference: 5,
                vars: vec![Variable {
                    name: "queue".into(),
                    value: "size = 3".into(),
                    ty: "VecDeque<Cell>".into(),
                    reference: 9
                }]
            }]
        );

        let ev_req = c.evaluate(3, "queue.len()", Some(1000), "watch");
        let ev = c.handle(reply(&ev_req, json!({"result": "3"})));
        assert_eq!(
            ev,
            [DapEvent::Evaluated {
                tag: 3,
                result: Ok("3".into())
            }]
        );
        let next = c.step_over();
        assert_eq!(next["arguments"]["threadId"], 1);
    }

    #[test]
    fn other_adapters_launch_after_initialize() {
        let mut c = DapClient::new(&launch(AdapterKind::Debugpy), vec![]);
        let init = c.initialize();
        assert_eq!(sends(&c.handle(reply(&init, json!({})))), ["launch"]);
        let ev = c.handle(json!({"type": "event", "event": "output", "body": {"category": "stdout", "output": "hi\n"}}));
        assert_eq!(
            ev,
            [DapEvent::Output {
                category: "stdout".into(),
                text: "hi\n".into()
            }]
        );
        let ev = c.handle(json!({"type": "request", "seq": 4, "command": "runInTerminal"}));
        assert!(matches!(&ev[0], DapEvent::Send(m) if m["success"] == false));
    }
}
