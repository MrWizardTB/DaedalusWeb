//! The debug-adapter process (gdb -i=dap, lldb-dap, debugpy). Protocol
//! logic is in [`daedalus_core::dap::DapClient`]; this moves bytes.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use daedalus_core::dap::{DapClient, DapEvent, DebugLaunch, SourceBreakpoint};
use daedalus_core::lsp::{Decoder, encode};
use serde_json::Value;

pub struct DebugAdapter {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<Value>,
    pub client: DapClient,
    stderr_tail: Arc<Mutex<Vec<String>>>,
}

impl DebugAdapter {
    pub fn start(
        launch: &DebugLaunch,
        breakpoints: Vec<(PathBuf, Vec<SourceBreakpoint>)>,
        repaint: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let mut child = daedalus_core::lsp::tool_command(&launch.adapter)
            .args(&launch.adapter_args)
            .current_dir(&launch.cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Cannot start {}: {e}", launch.adapter.display()))?;
        let stdin = child.stdin.take().ok_or("no stdin")?;
        let mut stdout = child.stdout.take().ok_or("no stdout")?;
        let stderr = child.stderr.take().ok_or("no stderr")?;
        let (tx, rx) = std::sync::mpsc::channel();
        let repaint = Arc::new(repaint);
        let wake = repaint.clone();
        std::thread::Builder::new()
            .name("daedalus-dap-read".into())
            .spawn(move || {
                let mut decoder = Decoder::default();
                let mut buf = [0u8; 16 * 1024];
                loop {
                    match stdout.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            decoder.push(&buf[..n]);
                            while let Some(msg) = decoder.next_message() {
                                if let Ok(v) = msg
                                    && tx.send(v).is_err()
                                {
                                    return;
                                }
                            }
                            wake();
                        }
                    }
                }
                wake();
            })
            .map_err(|e| e.to_string())?;
        let stderr_tail = Arc::new(Mutex::new(Vec::new()));
        let tail = stderr_tail.clone();
        let _ = std::thread::Builder::new()
            .name("daedalus-dap-stderr".into())
            .spawn(move || {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    if let Ok(mut t) = tail.lock() {
                        if t.len() >= 20 {
                            t.remove(0);
                        }
                        t.push(line);
                    }
                }
            });
        let mut a = Self {
            child,
            stdin,
            rx,
            client: DapClient::new(launch, breakpoints),
            stderr_tail,
        };
        let init = a.client.initialize();
        a.send(&init);
        Ok(a)
    }

    pub fn send(&mut self, msg: &Value) {
        let _ = self
            .stdin
            .write_all(&encode(msg))
            .and_then(|_| self.stdin.flush());
    }

    /// Handle what arrived. Returns false once the adapter is gone.
    pub fn poll(&mut self, out: &mut Vec<DapEvent>) -> bool {
        loop {
            match self.rx.try_recv() {
                Ok(msg) => {
                    for ev in self.client.handle(msg) {
                        match ev {
                            DapEvent::Send(m) => self.send(&m),
                            other => out.push(other),
                        }
                    }
                }
                Err(TryRecvError::Empty) => return true,
                Err(TryRecvError::Disconnected) => {
                    let last = self
                        .stderr_tail
                        .lock()
                        .ok()
                        .and_then(|t| t.last().cloned())
                        .unwrap_or_default();
                    if !last.is_empty() {
                        out.push(DapEvent::Output {
                            category: "stderr".into(),
                            text: format!("{last}\n"),
                        });
                    }
                    out.push(DapEvent::Terminated);
                    return false;
                }
            }
        }
    }

    pub fn shutdown(mut self) {
        let m = self.client.disconnect();
        self.send(&m);
        let deadline = Instant::now() + Duration::from_millis(500);
        while Instant::now() < deadline {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use daedalus_core::dap::{AdapterKind, find_adapter};

    /// A real session with gdb's DAP adapter on a small C program:
    /// breakpoint, stack, locals, evaluate, step, continue to exit.
    #[test]
    fn gdb_debugs_a_c_program() {
        let Some((gdb, args)) = find_adapter(AdapterKind::Gdb) else {
            eprintln!("gdb with DAP not installed; skipping");
            return;
        };
        let dir = std::env::temp_dir().join(format!("daedalus-dap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("maze.c");
        std::fs::write(
            &src,
            "#include <stdio.h>\nint carve(int width) {\n    int steps = width * 2;\n    return steps + 1;\n}\nint main(void) {\n    int w = 21;\n    int r = carve(w);\n    printf(\"%d\\n\", r);\n    return 0;\n}\n",
        )
        .unwrap();
        let ok = daedalus_core::lsp::tool_command("gcc")
            .args(["-g", "-O0", "-o", "maze", "maze.c"])
            .current_dir(&dir)
            .status();
        if !ok.is_ok_and(|s| s.success()) {
            eprintln!("gcc unavailable; skipping");
            return;
        }
        let launch = DebugLaunch {
            kind: AdapterKind::Gdb,
            adapter: gdb,
            adapter_args: args,
            program: dir.join("maze"),
            args: vec![],
            cwd: dir.clone(),
            env: vec![],
            name: "maze".into(),
        };
        let bps = vec![(
            src.clone(),
            vec![SourceBreakpoint {
                line: 4,
                condition: None,
            }],
        )];
        let mut a = DebugAdapter::start(&launch, bps, || {}).unwrap();
        let mut events = Vec::new();
        let mut wait_for =
            |a: &mut DebugAdapter, pred: &dyn Fn(&DapEvent) -> bool, what: &str| -> Vec<DapEvent> {
                let deadline = Instant::now() + Duration::from_secs(30);
                loop {
                    let mut out = Vec::new();
                    let alive = a.poll(&mut out);
                    let hit = out.iter().any(pred);
                    events.extend(out.clone());
                    if hit {
                        return out;
                    }
                    assert!(
                        alive || !out.is_empty(),
                        "adapter ended while waiting for {what}: {events:?}"
                    );
                    assert!(
                        Instant::now() < deadline,
                        "timeout waiting for {what}: {events:?}"
                    );
                    std::thread::sleep(Duration::from_millis(20));
                }
            };
        wait_for(
            &mut a,
            &|e| matches!(e, DapEvent::Stopped { .. }),
            "breakpoint stop",
        );
        let frames = wait_for(&mut a, &|e| matches!(e, DapEvent::Frames(_)), "frames");
        let DapEvent::Frames(f) = frames
            .iter()
            .find(|e| matches!(e, DapEvent::Frames(_)))
            .unwrap()
        else {
            unreachable!()
        };
        assert_eq!((f[0].name.as_str(), f[0].line), ("carve", 4), "{f:?}");
        assert_eq!(f[1].name, "main");
        let vars = wait_for(
            &mut a,
            &|e| matches!(e, DapEvent::Variables { vars, .. } if vars.iter().any(|v| v.name == "steps")),
            "locals",
        );
        let v = vars.iter().find_map(|e| match e {
            DapEvent::Variables { vars, .. } => vars.iter().find(|v| v.name == "steps").cloned(),
            _ => None,
        });
        assert_eq!(v.unwrap().value, "42");
        let top = f[0].id;
        let m = a.client.evaluate(1, "width + 1", Some(top), "watch");
        a.send(&m);
        let ev = wait_for(
            &mut a,
            &|e| matches!(e, DapEvent::Evaluated { .. }),
            "evaluate",
        );
        assert!(
            ev.contains(&DapEvent::Evaluated {
                tag: 1,
                result: Ok("22".into())
            }),
            "{ev:?}"
        );
        let m = a.client.continue_();
        a.send(&m);
        wait_for(
            &mut a,
            &|e| matches!(e, DapEvent::Exited(_) | DapEvent::Terminated),
            "exit",
        );
        let out: String = events
            .iter()
            .filter_map(|e| match e {
                DapEvent::Output { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        a.shutdown();
        let _ = std::fs::remove_dir_all(dir);
        eprintln!("program output seen: {:?}", out.contains("43"));
    }

    /// The whole loop as the app runs it: AppState commands → effects →
    /// a real gdb → events back into AppState.
    #[test]
    fn app_state_drives_a_real_gdb_session() {
        use daedalus_core::Language::{C, Cpp, Go, Rust};
        use daedalus_core::debug_state::DebugStatus;
        use daedalus_core::{AppState, Command, DapRequest, DebugAction};
        if !daedalus_core::edition::allows_any(&[C, Cpp, Go, Rust]) {
            // gdb debugs native code only: other editions do not offer it.
            assert!(daedalus_core::plugins::find("dap-gdb").is_none());
            return;
        }
        if find_adapter(AdapterKind::Gdb).is_none() {
            eprintln!("gdb with DAP not installed; skipping");
            return;
        }
        let dir = std::env::temp_dir().join(format!("daedalus-dap-state-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".daedalus")).unwrap();
        std::fs::write(
            dir.join("maze.c"),
            "#include <stdio.h>\nint carve(int width) {\n    int steps = width * 2;\n    return steps + 1;\n}\nint main(void) {\n    int w = 21;\n    int r = carve(w);\n    printf(\"%d\\n\", r);\n    return 0;\n}\n",
        )
        .unwrap();
        if !daedalus_core::lsp::tool_command("gcc")
            .args(["-g", "-O0", "-o", "maze", "maze.c"])
            .current_dir(&dir)
            .status()
            .is_ok_and(|s| s.success())
        {
            return;
        }
        std::fs::write(
            dir.join(".daedalus/run.toml"),
            "selected = \"maze\"\n[[config]]\nname = \"maze\"\nkind = \"Shell\"\ncommand = \"./maze\"\n",
        )
        .unwrap();
        let mut state = AppState::default();
        state.apply(Command::OpenProject(dir.clone()));
        let root = state.project.root.clone().unwrap();
        let src = root.join("maze.c");
        state.apply(Command::Debug(DebugAction::ToggleBreakpoint {
            path: src.clone(),
            line: 3,
        }));
        state.apply(Command::Debug(DebugAction::AddWatch("width + 1".into())));

        let mut adapter: Option<DebugAdapter> = None;
        let mut run = |state: &mut AppState, adapter: &mut Option<DebugAdapter>, cmd: Command| {
            let mut queue = vec![cmd];
            while let Some(c) = queue.pop() {
                for fx in state.apply(c) {
                    match fx {
                        Command::DebugStart {
                            launch,
                            breakpoints,
                            ..
                        } => {
                            *adapter =
                                Some(DebugAdapter::start(&launch, breakpoints, || {}).unwrap());
                        }
                        Command::DapRequest(DapRequest::Stop) => {
                            if let Some(a) = adapter.take() {
                                a.shutdown();
                            }
                        }
                        Command::DapRequest(r) => {
                            let a = adapter.as_mut().unwrap();
                            let m = match r {
                                DapRequest::Continue => a.client.continue_(),
                                DapRequest::Next => a.client.step_over(),
                                DapRequest::Scopes(f) => a.client.scopes(f),
                                DapRequest::Variables(v) => a.client.variables(v),
                                DapRequest::Evaluate {
                                    tag,
                                    expr,
                                    frame,
                                    context,
                                } => a.client.evaluate(tag, &expr, frame, &context),
                                other => panic!("unexpected {other:?}"),
                            };
                            a.send(&m);
                        }
                        _ => {}
                    }
                }
            }
        };
        let pump_until =
            |state: &mut AppState,
             adapter: &mut Option<DebugAdapter>,
             run: &mut dyn FnMut(&mut AppState, &mut Option<DebugAdapter>, Command),
             done: &dyn Fn(&AppState) -> bool,
             what: &str| {
                let deadline = Instant::now() + Duration::from_secs(30);
                while !done(state) {
                    assert!(
                        Instant::now() < deadline,
                        "timeout: {what}: {:?}",
                        state.debug.session
                    );
                    let mut out = Vec::new();
                    if let Some(a) = adapter.as_mut() {
                        a.poll(&mut out);
                    }
                    for ev in out {
                        run(state, adapter, Command::Dap(ev));
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
            };
        run(&mut state, &mut adapter, Command::Debug(DebugAction::Start));
        let paused_with_locals =
            |s: &AppState| {
                s.debug.session.as_ref().is_some_and(|d| {
                    d.paused() && d.vars.values().flatten().any(|v| v.name == "width")
                }) && s.debug.watches[0].value.is_some()
            };
        pump_until(
            &mut state,
            &mut adapter,
            &mut run,
            &paused_with_locals,
            "breakpoint with locals and watch",
        );
        assert_eq!(state.paused_line(&src), Some(3));
        assert_eq!(state.debug.watches[0].value, Some(Ok("22".into())));
        assert_eq!(state.debug.breakpoints[0].verified, Some(true));
        assert_eq!(
            state.active_tab().unwrap().buffer.cursor_line_col().line,
            2,
            "editor at the stop"
        );
        let frames: Vec<String> = state
            .debug
            .session
            .as_ref()
            .unwrap()
            .frames
            .iter()
            .map(|f| f.name.clone())
            .collect();
        assert_eq!(&frames[..2], ["carve", "main"]);

        run(
            &mut state,
            &mut adapter,
            Command::Debug(DebugAction::StepOver),
        );
        pump_until(
            &mut state,
            &mut adapter,
            &mut run,
            &|s: &AppState| s.paused_line(&src) == Some(4),
            "step over to line 4",
        );
        let steps = state
            .debug
            .session
            .as_ref()
            .unwrap()
            .vars
            .values()
            .flatten()
            .find(|v| v.name == "steps")
            .map(|v| v.value.clone());
        // Locals reload after the step.
        pump_until(
            &mut state,
            &mut adapter,
            &mut run,
            &|s: &AppState| {
                s.debug
                    .session
                    .as_ref()
                    .unwrap()
                    .vars
                    .values()
                    .flatten()
                    .any(|v| v.name == "steps" && v.value == "42")
            },
            "steps = 42",
        );
        let _ = steps;

        run(
            &mut state,
            &mut adapter,
            Command::Debug(DebugAction::Continue),
        );
        pump_until(
            &mut state,
            &mut adapter,
            &mut run,
            &|s: &AppState| {
                matches!(
                    s.debug.session.as_ref().unwrap().status,
                    DebugStatus::Ended(_)
                )
            },
            "end",
        );
        let console: Vec<String> = state
            .debug
            .session
            .as_ref()
            .unwrap()
            .console
            .iter()
            .map(|(_, t)| t.clone())
            .collect();
        assert!(
            console.iter().any(|l| l.contains("exit code 0")),
            "{console:?}"
        );
        if let Some(a) = adapter.take() {
            a.shutdown();
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
