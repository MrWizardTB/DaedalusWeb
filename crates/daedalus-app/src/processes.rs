//! Child processes: the Run process (piped stdout/stderr) and Terminal
//! shells (PTYs). Output arrives over channels and is polled once per frame.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Stdio};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use daedalus_core::Command;
use daedalus_core::run::{Launch, OutputStream};
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};

/// Max bytes forwarded to one terminal per frame (keeps frames short when a
/// program floods the terminal; the rest follows next frame).
const TERMINAL_BYTES_PER_FRAME: usize = 256 * 1024;

enum RunEvent {
    Line(OutputStream, String),
    Exit(Option<i32>),
}

struct RunProcess {
    child: Arc<Mutex<Child>>,
    rx: Receiver<RunEvent>,
    started: Instant,
    stopped: bool,
}

struct TerminalProcess {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn portable_pty::Child + Send + Sync>,
    rx: Receiver<Vec<u8>>,
    /// Bytes received but not yet forwarded.
    pending: Vec<u8>,
    reader_done: bool,
}

#[derive(Default)]
pub struct Processes {
    run: Option<RunProcess>,
    terminals: HashMap<u64, TerminalProcess>,
}

impl Processes {
    // ---- Run -----------------------------------------------------------------

    pub fn start_run(
        &mut self,
        cfg: &Launch,
        repaint: impl Fn() + Send + Sync + 'static,
    ) -> Result<(), String> {
        let mut cmd = daedalus_core::lsp::tool_command(&cfg.program);
        cmd.args(&cfg.args)
            .current_dir(&cfg.cwd)
            .envs(cfg.env.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // Own process group, so Stop also ends what `cargo run` spawned.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Cannot start {}: {e}", cfg.program))?;
        let (tx, rx) = std::sync::mpsc::channel();
        let repaint = Arc::new(repaint);
        if let Some(out) = child.stdout.take() {
            spawn_line_reader(out, OutputStream::Stdout, tx.clone(), repaint.clone());
        }
        if let Some(err) = child.stderr.take() {
            spawn_line_reader(err, OutputStream::Stderr, tx.clone(), repaint.clone());
        }
        let child = Arc::new(Mutex::new(child));
        let waiter = child.clone();
        std::thread::Builder::new()
            .name("daedalus-run-wait".into())
            .spawn(move || {
                loop {
                    // A poisoned lock or a failed wait (child already reaped)
                    // ends the wait too; otherwise this thread polled forever
                    // and the run never finished.
                    let code = match waiter.lock().map(|mut c| c.try_wait()) {
                        Ok(Ok(None)) => {
                            std::thread::sleep(Duration::from_millis(40));
                            continue;
                        }
                        Ok(Ok(Some(st))) => st.code(),
                        Ok(Err(_)) | Err(_) => None,
                    };
                    let _ = tx.send(RunEvent::Exit(code));
                    repaint();
                    return;
                }
            })
            .map_err(|e| e.to_string())?;
        self.run = Some(RunProcess {
            child,
            rx,
            started: Instant::now(),
            stopped: false,
        });
        Ok(())
    }

    /// Process id of the running program, if any.
    pub fn run_pid(&self) -> Option<u32> {
        let run = self.run.as_ref()?;
        let child = run.child.lock().ok()?;
        Some(child.id())
    }

    pub fn stop_run(&mut self) {
        let Some(run) = &mut self.run else {
            return;
        };
        run.stopped = true;
        if let Ok(mut child) = run.child.lock() {
            kill_tree(&mut child);
        }
    }

    /// Output lines and the exit, as commands for the bus.
    pub fn poll_run(&mut self, out: &mut Vec<Command>) {
        let Some(run) = &self.run else {
            return;
        };
        let mut lines = Vec::new();
        let mut exit = None;
        // Drain lines first; the exit event may race ahead of the last lines,
        // so only finish once the channel is empty after seeing it.
        loop {
            match run.rx.try_recv() {
                Ok(RunEvent::Line(s, l)) => lines.push((s, l)),
                Ok(RunEvent::Exit(code)) => exit = Some(code),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    exit = exit.or(Some(None));
                    break;
                }
            }
            if lines.len() >= 5_000 {
                break;
            }
        }
        if !lines.is_empty() {
            out.push(Command::RunOutput(lines));
        }
        if let Some(code) = exit {
            // Give the reader threads a moment to deliver trailing output.
            std::thread::sleep(Duration::from_millis(5));
            let mut tail = Vec::new();
            while let Ok(RunEvent::Line(s, l)) = run.rx.try_recv() {
                tail.push((s, l));
            }
            if !tail.is_empty() {
                out.push(Command::RunOutput(tail));
            }
            out.push(Command::RunFinished {
                code,
                millis: run.started.elapsed().as_millis() as u64,
                stopped: run.stopped,
            });
            self.run = None;
        }
    }

    // ---- Terminals -------------------------------------------------------------

    pub fn spawn_terminal(
        &mut self,
        id: u64,
        shell: &str,
        cwd: &std::path::Path,
        cols: u16,
        rows: u16,
        repaint: impl Fn() + Send + Sync + 'static,
    ) -> Result<(), String> {
        let pty = native_pty_system();
        let pair = pty
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| format!("Cannot open a PTY: {e}"))?;
        let mut cmd = CommandBuilder::new(shell);
        cmd.cwd(cwd);
        cmd.env("PATH", daedalus_core::lsp::tool_path());
        for (k, v) in daedalus_core::lsp::tool_env() {
            cmd.env(k, v);
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", daedalus_core::edition::PRODUCT_NAME);
        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| format!("Cannot start {shell}: {e}"))?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let writer = pair.master.take_writer().map_err(|e| e.to_string())?;
        let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
        std::thread::Builder::new()
            .name(format!("daedalus-pty-{id}"))
            .spawn(move || {
                let mut buf = [0u8; 16 * 1024];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            if tx.send(buf[..n].to_vec()).is_err() {
                                break;
                            }
                            repaint();
                        }
                    }
                }
                repaint();
            })
            .map_err(|e| e.to_string())?;
        self.terminals.insert(
            id,
            TerminalProcess {
                master: pair.master,
                writer,
                child,
                rx,
                pending: Vec::new(),
                reader_done: false,
            },
        );
        Ok(())
    }

    pub fn write_terminal(&mut self, id: u64, bytes: &[u8]) {
        if let Some(t) = self.terminals.get_mut(&id) {
            let _ = t.writer.write_all(bytes).and_then(|_| t.writer.flush());
        }
    }

    pub fn resize_terminal(&mut self, id: u64, cols: u16, rows: u16) {
        if let Some(t) = self.terminals.get(&id) {
            let _ = t.master.resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            });
        }
    }

    pub fn close_terminal(&mut self, id: u64) {
        if let Some(mut t) = self.terminals.remove(&id) {
            let _ = t.child.kill();
        }
    }

    pub fn poll_terminals(&mut self, out: &mut Vec<Command>) {
        let mut finished = Vec::new();
        for (&id, t) in self.terminals.iter_mut() {
            loop {
                match t.rx.try_recv() {
                    Ok(chunk) => {
                        t.pending.extend_from_slice(&chunk);
                        if t.pending.len() >= TERMINAL_BYTES_PER_FRAME {
                            break;
                        }
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        t.reader_done = true;
                        break;
                    }
                }
            }
            if !t.pending.is_empty() {
                let n = t.pending.len().min(TERMINAL_BYTES_PER_FRAME);
                let bytes: Vec<u8> = t.pending.drain(..n).collect();
                out.push(Command::TerminalOutput { id, bytes });
            }
            if t.reader_done && t.pending.is_empty() {
                let code = t.child.try_wait().ok().flatten().map(|s| s.exit_code());
                let message = match code {
                    Some(c) => format!("Process exited with code {c}"),
                    None => "Process exited".into(),
                };
                out.push(Command::TerminalExited { id, message });
                finished.push(id);
            }
        }
        for id in finished {
            self.terminals.remove(&id);
        }
    }

    pub fn has_pending_terminal_output(&self) -> bool {
        self.terminals.values().any(|t| !t.pending.is_empty())
    }

    /// Kill everything (on exit).
    pub fn shutdown(&mut self) {
        self.stop_run();
        for (_, mut t) in self.terminals.drain() {
            let _ = t.child.kill();
        }
    }
}

/// Closing the window without unsaved changes skips `ForceQuit`; dropping
/// the app still ends the running program and the terminal shells.
impl Drop for Processes {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Kill `child` and what it started: the process group on Unix (the child
/// leads its own, see `start_run`), the process tree on Windows.
fn kill_tree(child: &mut Child) {
    #[cfg(unix)]
    signal_group(child.id());
    #[cfg(windows)]
    {
        // Before `kill`: taskkill finds the tree through the live parent.
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = daedalus_core::lsp::tool_command("taskkill")
            .args(["/T", "/F", "/PID", &child.id().to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
    let _ = child.kill();
}

/// Run `launch` to completion and return its combined output; Err when it
/// cannot start, fails, or outlives `timeout` (then it is killed).
pub fn capture(launch: &Launch, timeout: Duration) -> Result<String, String> {
    let mut cmd = daedalus_core::lsp::tool_command(&launch.program);
    cmd.args(&launch.args)
        .current_dir(&launch.cwd)
        .envs(launch.env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Own group, so a timeout also ends what the tool started.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Cannot start {}: {e}", launch.program))?;
    let mut out = child.stdout.take().ok_or("no stdout")?;
    let mut err = child.stderr.take().ok_or("no stderr")?;
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = out.read_to_string(&mut s);
        s
    });
    let err_reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = err.read_to_string(&mut s);
        s
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        if let Ok(Some(st)) = child.try_wait() {
            break Some(st);
        }
        if Instant::now() > deadline {
            kill_tree(&mut child);
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let mut text = reader.join().unwrap_or_default();
    text.push_str(&err_reader.join().unwrap_or_default());
    match status {
        Some(st) if st.success() => Ok(text),
        Some(_) => Err(text
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("failed")
            .to_owned()),
        None => Err(format!(
            "{} timed out after {} s",
            launch.program,
            timeout.as_secs()
        )),
    }
}

/// Process group of `pid` ("self" for this process): field 5 of
/// `/proc/<pid>/stat` on Linux, `ps -o pgid=` where there is no /proc
/// (macOS, the BSDs).
#[cfg(unix)]
fn process_group_of(pid: &str) -> Option<u32> {
    if let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        // The command name may contain spaces; fields resume after the last ')'.
        let rest = stat.get(stat.rfind(')')? + 1..)?;
        return rest.split_whitespace().nth(2)?.parse().ok();
    }
    let pid = if pid == "self" {
        std::process::id().to_string()
    } else {
        pid.to_owned()
    };
    let out = daedalus_core::lsp::tool_command("ps")
        .args(["-o", "pgid=", "-p", &pid])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

/// Arguments for `kill` that signal process group `pgid`, or `None` when that
/// would be unsafe. procps-ng 4.0.4 parses `kill -TERM -<pgid>` as
/// `kill(-1, SIGTERM)` (every process the user owns, which logs the desktop
/// out), so the signal goes through `-s` and the group after `--`.
#[cfg(unix)]
fn group_kill_args(pgid: u32, own_group: Option<u32>) -> Option<Vec<String>> {
    if pgid <= 1 || Some(pgid) == own_group {
        return None;
    }
    Some(vec![
        "-s".into(),
        "TERM".into(),
        "--".into(),
        format!("-{pgid}"),
    ])
}

/// SIGTERM the group led by `pid` (cargo and the program it started). Only
/// signals when `pid` really leads its own group, never our group or -1.
#[cfg(unix)]
fn signal_group(pid: u32) {
    if process_group_of(&pid.to_string()) != Some(pid) {
        return;
    }
    let Some(args) = group_kill_args(pid, process_group_of("self")) else {
        return;
    };
    let _ = daedalus_core::lsp::tool_command("kill")
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn spawn_line_reader(
    stream: impl Read + Send + 'static,
    which: OutputStream,
    tx: Sender<RunEvent>,
    repaint: Arc<impl Fn() + Send + Sync + 'static>,
) {
    let _ = std::thread::Builder::new()
        .name("daedalus-run-out".into())
        .spawn(move || {
            let mut reader = BufReader::new(stream);
            let mut buf = Vec::new();
            loop {
                buf.clear();
                match reader.read_until(b'\n', &mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let line = String::from_utf8_lossy(&buf);
                        let line = line.trim_end_matches(['\n', '\r']);
                        // Progress bars redraw with \r: keep the final state.
                        let line = line.rsplit('\r').next().unwrap_or(line).to_owned();
                        if tx.send(RunEvent::Line(which, line)).is_err() {
                            break;
                        }
                        repaint();
                    }
                }
            }
        });
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn cfg(program: &str, args: &[&str]) -> Launch {
        Launch {
            name: "t".into(),
            program: program.into(),
            args: args.iter().map(|s| s.to_string()).collect(),
            cwd: std::env::temp_dir(),
            env: vec![],
        }
    }

    fn run_to_end(p: &mut Processes) -> Vec<Command> {
        let mut all = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            let mut out = Vec::new();
            p.poll_run(&mut out);
            let done = out.iter().any(|c| matches!(c, Command::RunFinished { .. }));
            all.extend(out);
            if done {
                return all;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("process did not finish: {} commands", all.len());
    }

    #[test]
    fn run_streams_stdout_and_stderr_and_exit_code() {
        let mut p = Processes::default();
        p.start_run(&cfg("sh", &["-c", "echo out; echo err >&2; exit 3"]), || {})
            .unwrap();
        let cmds = run_to_end(&mut p);
        let lines: Vec<_> = cmds
            .iter()
            .filter_map(|c| match c {
                Command::RunOutput(l) => Some(l.clone()),
                _ => None,
            })
            .flatten()
            .collect();
        assert!(lines.contains(&(OutputStream::Stdout, "out".into())));
        assert!(lines.contains(&(OutputStream::Stderr, "err".into())));
        assert!(matches!(
            cmds.last(),
            Some(Command::RunFinished {
                code: Some(3),
                stopped: false,
                ..
            })
        ));
    }

    #[test]
    #[cfg(unix)]
    fn group_kill_never_targets_everything() {
        assert_eq!(
            group_kill_args(4242, Some(7)).unwrap(),
            ["-s", "TERM", "--", "-4242"]
        );
        assert!(group_kill_args(0, None).is_none());
        assert!(group_kill_args(1, None).is_none());
        assert!(group_kill_args(7, Some(7)).is_none(), "never our own group");
        assert!(process_group_of("self").is_some());
    }

    #[test]
    fn stop_kills_the_process_group() {
        let mut p = Processes::default();
        p.start_run(&cfg("sh", &["-c", "sleep 30 & sleep 30"]), || {})
            .unwrap();
        std::thread::sleep(Duration::from_millis(100));
        p.stop_run();
        let cmds = run_to_end(&mut p);
        assert!(matches!(
            cmds.last(),
            Some(Command::RunFinished { stopped: true, .. })
        ));
    }

    #[test]
    fn capture_collects_output_and_times_out() {
        let ok = capture(
            &cfg("sh", &["-c", "echo build; echo warn >&2"]),
            Duration::from_secs(10),
        )
        .unwrap();
        assert!(ok.contains("build") && ok.contains("warn"));
        let failed = capture(
            &cfg("sh", &["-c", "echo nope; exit 3"]),
            Duration::from_secs(10),
        );
        assert_eq!(failed, Err("nope".into()));
        let slow = capture(&cfg("sleep", &["5"]), Duration::from_millis(200));
        assert!(slow.unwrap_err().contains("timed out"));
    }

    #[test]
    fn missing_program_is_an_error() {
        let mut p = Processes::default();
        assert!(
            p.start_run(&cfg("definitely-not-a-program-xyz", &[]), || {})
                .is_err()
        );
    }

    #[test]
    fn terminal_round_trip_through_a_pty() {
        let mut p = Processes::default();
        p.spawn_terminal(1, "/bin/sh", &std::env::temp_dir(), 80, 24, || {})
            .unwrap();
        p.write_terminal(1, b"echo dae$((1+1))lus\rexit\r");
        let mut screen = daedalus_core::terminal::Screen::new(80, 24);
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut exited = false;
        while Instant::now() < deadline && !exited {
            let mut out = Vec::new();
            p.poll_terminals(&mut out);
            for c in out {
                match c {
                    Command::TerminalOutput { bytes, .. } => screen.feed(&bytes),
                    Command::TerminalExited { .. } => exited = true,
                    _ => {}
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(exited, "shell did not exit");
        let text: Vec<String> = (0..screen.total_lines())
            .map(|i| screen.line_text(i))
            .collect();
        // Typed-ahead input is echoed before the prompt prints the result.
        assert!(text.iter().any(|l| l.ends_with("dae2lus")), "{text:?}");
    }
}
