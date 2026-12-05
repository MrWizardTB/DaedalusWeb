//! Child processes: the Run process (a pseudo-terminal, or piped
//! stdin/stdout/stderr) and Terminal shells (PTYs). Output arrives over
//! channels and is polled once per frame.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use daedalus_core::Command;
use daedalus_core::run::{Launch, OutputStream, RunInput};
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};

/// Max bytes forwarded to one terminal per frame (keeps frames short when a
/// program floods the terminal; the rest follows next frame).
const TERMINAL_BYTES_PER_FRAME: usize = 256 * 1024;

/// After the run's process exits, how long to wait for its output readers
/// to drain (a grandchild may keep the pipe open; then we stop waiting).
const DRAIN_AFTER_EXIT: Duration = Duration::from_millis(600);

enum RunEvent {
    /// A complete line (without its line end).
    Line(OutputStream, String),
    /// The current line so far, before its newline arrived.
    Partial(OutputStream, String),
    Exit(Option<i32>),
}

/// The run's process: a plain child with pipes, or one in a PTY.
enum RunChild {
    Pipe(Child),
    Pty(Box<dyn portable_pty::Child + Send + Sync>),
}

impl RunChild {
    fn id(&self) -> Option<u32> {
        match self {
            RunChild::Pipe(c) => Some(c.id()),
            RunChild::Pty(c) => c.process_id(),
        }
    }

    /// `Ok(None)` while running.
    fn try_wait(&mut self) -> std::io::Result<Option<Option<i32>>> {
        match self {
            RunChild::Pipe(c) => Ok(c.try_wait()?.map(|st| st.code())),
            RunChild::Pty(c) => Ok(c.try_wait()?.map(|st| {
                // portable-pty reports signals as a non-zero code; a signal
                // ending is "terminated" like for pipes.
                if st.signal().is_some() {
                    None
                } else {
                    Some(st.exit_code() as i32)
                }
            })),
        }
    }

    fn kill(&mut self) {
        if let Some(pid) = self.id() {
            kill_tree_pid(pid);
        }
        match self {
            RunChild::Pipe(c) => {
                let _ = c.kill();
            }
            RunChild::Pty(c) => {
                let _ = c.kill();
            }
        }
    }
}

/// Where typed input goes.
enum RunStdin {
    None,
    Pipe(ChildStdin),
    Pty {
        writer: Box<dyn Write + Send>,
        /// Kept alive for the run: dropping it hangs up the terminal.
        _master: Box<dyn MasterPty + Send>,
    },
}

struct RunProcess {
    child: Arc<Mutex<RunChild>>,
    stdin: RunStdin,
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
        let (tx, rx) = std::sync::mpsc::channel();
        let repaint: Arc<dyn Fn() + Send + Sync> = Arc::new(repaint);
        // Readers still running; the exit is reported once they are done.
        let readers = Arc::new(AtomicUsize::new(0));
        let (child, stdin) = match &cfg.input {
            RunInput::Terminal => start_pty(cfg, &tx, &repaint, &readers)?,
            RunInput::Pipes | RunInput::File(_) => start_piped(cfg, &tx, &repaint, &readers)?,
        };
        let child = Arc::new(Mutex::new(child));
        let waiter = child.clone();
        std::thread::Builder::new()
            .name("daedalus-run-wait".into())
            .spawn(move || {
                let code = loop {
                    // A poisoned lock or a failed wait (child already reaped)
                    // ends the wait too; otherwise this thread polled forever
                    // and the run never finished.
                    match waiter.lock().map(|mut c| c.try_wait()) {
                        Ok(Ok(None)) => std::thread::sleep(Duration::from_millis(40)),
                        Ok(Ok(Some(code))) => break code,
                        Ok(Err(_)) | Err(_) => break None,
                    }
                };
                // Let the readers deliver the last output before the exit line.
                let deadline = Instant::now() + DRAIN_AFTER_EXIT;
                while readers.load(Ordering::Acquire) > 0 && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(10));
                }
                let _ = tx.send(RunEvent::Exit(code));
                repaint();
            })
            .map_err(|e| e.to_string())?;
        self.run = Some(RunProcess {
            child,
            stdin,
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
        child.id()
    }

    /// Typed input for the running program; `close` ends its input (pipes).
    pub fn write_run_input(&mut self, bytes: &[u8], close: bool) {
        let Some(run) = &mut self.run else {
            return;
        };
        let ok = match &mut run.stdin {
            RunStdin::None => true,
            RunStdin::Pipe(w) => w.write_all(bytes).and_then(|_| w.flush()).is_ok(),
            RunStdin::Pty { writer, .. } => {
                writer.write_all(bytes).and_then(|_| writer.flush()).is_ok()
            }
        };
        if (close || !ok) && matches!(run.stdin, RunStdin::Pipe(_)) {
            run.stdin = RunStdin::None;
        }
    }

    pub fn stop_run(&mut self) {
        let Some(run) = &mut self.run else {
            return;
        };
        run.stopped = true;
        if let Ok(mut child) = run.child.lock() {
            child.kill();
        }
    }

    /// Output lines and the exit, as commands for the bus, in arrival order.
    pub fn poll_run(&mut self, out: &mut Vec<Command>) {
        let Some(run) = &self.run else {
            return;
        };
        let mut lines = Vec::new();
        let mut exit = None;
        let mut seen = 0;
        loop {
            match run.rx.try_recv() {
                Ok(RunEvent::Line(s, l)) => lines.push((s, l)),
                Ok(RunEvent::Partial(s, l)) => {
                    if !lines.is_empty() {
                        out.push(Command::RunOutput(std::mem::take(&mut lines)));
                    }
                    out.push(Command::RunPartial(s, l));
                }
                Ok(RunEvent::Exit(code)) => exit = Some(code),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    exit = exit.or(Some(None));
                    break;
                }
            }
            seen += 1;
            if seen >= 5_000 {
                break;
            }
        }
        if !lines.is_empty() {
            out.push(Command::RunOutput(lines));
        }
        if let Some(code) = exit {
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
    kill_tree_pid(child.id());
    let _ = child.kill();
}

/// Signal the process group / tree led by `pid` (the caller then kills
/// `pid` itself).
fn kill_tree_pid(pid: u32) {
    #[cfg(unix)]
    signal_group(pid);
    #[cfg(windows)]
    {
        // Before `kill`: taskkill finds the tree through the live parent.
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = daedalus_core::lsp::tool_command("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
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
        .map_err(|e| daedalus_core::lsp::start_error(&launch.program, e))?;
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

/// Start `cfg` with piped stdout/stderr and a writable (or file-fed) stdin.
fn start_piped(
    cfg: &Launch,
    tx: &Sender<RunEvent>,
    repaint: &Arc<dyn Fn() + Send + Sync>,
    readers: &Arc<AtomicUsize>,
) -> Result<(RunChild, RunStdin), String> {
    let batch = match &cfg.input {
        RunInput::File(path) => {
            Some(std::fs::read(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?)
        }
        _ => None,
    };
    let mut cmd = daedalus_core::lsp::tool_command(&cfg.program);
    cmd.args(&cfg.args)
        .current_dir(&cfg.cwd)
        .envs(cfg.env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Own process group, so Stop also ends what `cargo run` spawned.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    let mut child = cmd
        .spawn()
        .map_err(|e| daedalus_core::lsp::start_error(&cfg.program, e))?;
    if let Some(out) = child.stdout.take() {
        spawn_reader(
            out,
            OutputStream::Stdout,
            tx.clone(),
            repaint.clone(),
            readers,
        );
    }
    if let Some(err) = child.stderr.take() {
        spawn_reader(
            err,
            OutputStream::Stderr,
            tx.clone(),
            repaint.clone(),
            readers,
        );
    }
    let stdin = child.stdin.take();
    let stdin = match (batch, stdin) {
        // Batch input from its own thread: a program that writes before it
        // reads must not deadlock against a full pipe. Dropping the handle
        // afterwards is the end of input.
        (Some(bytes), Some(mut w)) => {
            let _ = std::thread::Builder::new()
                .name("daedalus-run-in".into())
                .spawn(move || {
                    let _ = w.write_all(&bytes);
                });
            RunStdin::None
        }
        (None, Some(w)) => RunStdin::Pipe(w),
        (_, None) => RunStdin::None,
    };
    Ok((RunChild::Pipe(child), stdin))
}

/// Start `cfg` in a pseudo-terminal: the program sees a TTY, so C stdio
/// flushes per line, prompts appear at once and input is echoed in order.
fn start_pty(
    cfg: &Launch,
    tx: &Sender<RunEvent>,
    repaint: &Arc<dyn Fn() + Send + Sync>,
    readers: &Arc<AtomicUsize>,
) -> Result<(RunChild, RunStdin), String> {
    let pair = native_pty_system()
        .openpty(PtySize {
            rows: 50,
            cols: 200,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| format!("Cannot open a PTY: {e}"))?;
    // Resolve like `tool_command` does: the toolchain PATH, not the IDE's.
    let program = if cfg.program.contains(['/', '\\']) {
        cfg.program.clone()
    } else {
        daedalus_core::lsp::locate_exe(&cfg.program)
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| cfg.program.clone())
    };
    let mut cmd = CommandBuilder::new(&program);
    cmd.args(&cfg.args);
    cmd.cwd(&cfg.cwd);
    cmd.env("PATH", daedalus_core::lsp::tool_path());
    for (k, v) in daedalus_core::lsp::tool_env() {
        cmd.env(k, v);
    }
    // No cursor tricks or colours: the console shows plain lines.
    cmd.env("TERM", "dumb");
    for (k, v) in &cfg.env {
        cmd.env(k, v);
    }
    // The child leads a new session, so its pid is its process group and
    // Stop ends the whole tree.
    let child = pair
        .slave
        .spawn_command(cmd)
        .map_err(|e| daedalus_core::lsp::start_error(&cfg.program, e))?;
    drop(pair.slave);
    let reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
    let writer = pair.master.take_writer().map_err(|e| e.to_string())?;
    spawn_reader(
        reader,
        OutputStream::Stdout,
        tx.clone(),
        repaint.clone(),
        readers,
    );
    Ok((
        RunChild::Pty(child),
        RunStdin::Pty {
            writer,
            _master: pair.master,
        },
    ))
}

/// Read `stream` in chunks and split it into lines. Text after the last
/// newline is sent as a `Partial` right away, so a prompt such as
/// `input("Name: ")` shows before the user answers it.
fn spawn_reader(
    stream: impl Read + Send + 'static,
    which: OutputStream,
    tx: Sender<RunEvent>,
    repaint: Arc<dyn Fn() + Send + Sync>,
    readers: &Arc<AtomicUsize>,
) {
    readers.fetch_add(1, Ordering::AcqRel);
    let done = readers.clone();
    let spawned = std::thread::Builder::new()
        .name("daedalus-run-out".into())
        .spawn(move || {
            read_lines(stream, which, &tx, &*repaint);
            done.fetch_sub(1, Ordering::AcqRel);
        });
    if spawned.is_err() {
        readers.fetch_sub(1, Ordering::AcqRel);
    }
}

fn read_lines(
    mut stream: impl Read,
    which: OutputStream,
    tx: &Sender<RunEvent>,
    repaint: &(dyn Fn() + Send + Sync),
) {
    let mut buf = [0u8; 16 * 1024];
    let mut line: Vec<u8> = Vec::new();
    loop {
        let n = match stream.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        let mut rest = &buf[..n];
        while let Some(i) = rest.iter().position(|&b| b == b'\n') {
            line.extend_from_slice(&rest[..i]);
            let text = String::from_utf8_lossy(&line);
            let text = daedalus_core::run::visible_line(&text).to_owned();
            line.clear();
            if tx.send(RunEvent::Line(which, text)).is_err() {
                return;
            }
            rest = &rest[i + 1..];
        }
        line.extend_from_slice(rest);
        if !line.is_empty() {
            // A multi-byte character may be split across reads: hold back
            // an incomplete tail until the next chunk.
            let valid = match std::str::from_utf8(&line) {
                Ok(s) => s.len(),
                Err(e) if e.error_len().is_none() => e.valid_up_to(),
                Err(_) => line.len(),
            };
            let text = String::from_utf8_lossy(&line[..valid]);
            let text = daedalus_core::run::visible_line(&text).to_owned();
            if tx.send(RunEvent::Partial(which, text)).is_err() {
                return;
            }
        }
        repaint();
    }
    if !line.is_empty() {
        let text = String::from_utf8_lossy(&line);
        let text = daedalus_core::run::visible_line(&text).to_owned();
        let _ = tx.send(RunEvent::Line(which, text));
    }
    repaint();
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
            input: RunInput::Pipes,
        }
    }

    fn with_input(program: &str, args: &[&str], input: RunInput) -> Launch {
        Launch {
            input,
            ..cfg(program, args)
        }
    }

    /// Poll until `pred` holds for the commands seen so far.
    fn poll_until(p: &mut Processes, all: &mut Vec<Command>, pred: impl Fn(&[Command]) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            p.poll_run(all);
            if pred(all) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("condition not reached: {all:?}");
    }

    /// Feed run commands through a real `RunState`, the way the app does.
    /// `typed`: (number of commands seen when the text was sent, text).
    fn console(cmds: &[Command], input: &RunInput, typed: &[(usize, &str)]) -> Vec<String> {
        let mut st = daedalus_core::state::RunState::default();
        st.reset_io(input);
        for (i, c) in cmds.iter().enumerate() {
            for (_, t) in typed.iter().filter(|(at, _)| *at == i) {
                st.typed(t);
            }
            match c {
                Command::RunOutput(l) => {
                    for (s, t) in l {
                        st.output(*s, t, true);
                    }
                }
                Command::RunPartial(s, t) => st.output(*s, t, false),
                _ => {}
            }
        }
        st.console.iter().map(|l| l.text.clone()).collect()
    }

    #[test]
    fn prompt_without_newline_shows_before_input() {
        for input in [RunInput::Pipes, RunInput::Terminal] {
            let mut p = Processes::default();
            p.start_run(
                &with_input(
                    "sh",
                    &["-c", "printf 'Name: '; read n; echo \"Hi $n\""],
                    input.clone(),
                ),
                || {},
            )
            .unwrap();
            let mut all = Vec::new();
            poll_until(&mut p, &mut all, |c| {
                c.iter()
                    .any(|c| matches!(c, Command::RunPartial(_, t) if t == "Name: "))
            });
            let bytes = daedalus_core::run::input_bytes("Ada", input == RunInput::Terminal);
            let sent_at = all.len();
            p.write_run_input(&bytes, false);
            poll_until(&mut p, &mut all, |c| {
                c.iter().any(|c| matches!(c, Command::RunFinished { .. }))
            });
            let lines = console(&all, &input, &[(sent_at, "Ada")]);
            let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
            if input == RunInput::Terminal {
                // The terminal echo completes the prompt line in place.
                assert_eq!(lines, ["Name: Ada", "Hi Ada"], "{input:?}");
            } else {
                // Prompt, the typed line, then the output: in order, no repeat.
                assert_eq!(lines, ["Name: ", "Ada", "Hi Ada"], "{input:?}");
            }
        }
    }

    #[test]
    fn eof_closes_piped_input() {
        let mut p = Processes::default();
        p.start_run(&cfg("sh", &["-c", "cat; echo done"]), || {})
            .unwrap();
        p.write_run_input(b"a\nb\n", true);
        let cmds = run_to_end(&mut p);
        let lines = console(&cmds, &RunInput::Pipes, &[]);
        assert_eq!(lines, ["a", "b", "done"]);
    }

    #[test]
    fn terminal_eof_ends_input() {
        let mut p = Processes::default();
        p.start_run(
            &with_input(
                "sh",
                &["-c", "cat >/dev/null; echo done"],
                RunInput::Terminal,
            ),
            || {},
        )
        .unwrap();
        std::thread::sleep(Duration::from_millis(200));
        p.write_run_input(daedalus_core::run::terminal_eof(), false);
        let cmds = run_to_end(&mut p);
        let lines = console(&cmds, &RunInput::Terminal, &[]);
        assert!(lines.iter().any(|l| l == "done"), "{lines:?}");
    }

    #[test]
    fn batch_input_comes_from_a_file() {
        let dir = std::env::temp_dir().join(format!("daedalus-batch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("in.txt");
        std::fs::write(&file, "3\n4\n").unwrap();
        let mut p = Processes::default();
        p.start_run(
            &with_input(
                "sh",
                &["-c", "read a; read b; echo $((a+b)); echo oops >&2"],
                RunInput::File(file),
            ),
            || {},
        )
        .unwrap();
        let cmds = run_to_end(&mut p);
        let _ = std::fs::remove_dir_all(&dir);
        let lines: Vec<_> = cmds
            .iter()
            .filter_map(|c| match c {
                Command::RunOutput(l) => Some(l.clone()),
                _ => None,
            })
            .flatten()
            .collect();
        assert!(
            lines.contains(&(OutputStream::Stdout, "7".into())),
            "{lines:?}"
        );
        assert!(lines.contains(&(OutputStream::Stderr, "oops".into())));
    }

    #[test]
    fn terminal_run_reports_exit_code_and_output() {
        let mut p = Processes::default();
        p.start_run(
            &with_input("sh", &["-c", "echo one; exit 4"], RunInput::Terminal),
            || {},
        )
        .unwrap();
        let cmds = run_to_end(&mut p);
        let lines = console(&cmds, &RunInput::Terminal, &[]);
        assert!(lines.iter().any(|l| l == "one"), "{lines:?}");
        assert!(matches!(
            cmds.last(),
            Some(Command::RunFinished { code: Some(4), .. })
        ));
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
