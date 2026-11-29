//! One language-server process (rust-analyzer, gopls, clangd, …) and its
//! document sync.
//!
//! Protocol logic lives in [`daedalus_core::lsp::LspClient`]; this module
//! moves bytes and mirrors the open editors into the server by diffing
//! `AppState` each frame (open / change / save / close).

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use daedalus_core::lsp::{self, Decoder, LspClient, LspEvent, ServerSpec, ServerState};
use daedalus_core::state::ServerPhase;
use daedalus_core::{AppState, Command, Language};
use serde_json::Value;

/// Typing pauses this long before the server sees the new text.
const CHANGE_DEBOUNCE: Duration = Duration::from_millis(200);

pub struct LanguageServer {
    name: String,
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<Value>,
    client: LspClient,
    stderr_tail: Arc<Mutex<VecDeque<String>>>,
    /// Buffer version and when it was first seen unsent.
    dirty_since: HashMap<PathBuf, (u64, Instant)>,
    /// Buffer version for which didSave was last sent.
    saved: HashMap<PathBuf, u64>,
}

impl LanguageServer {
    pub fn start(
        language: Language,
        spec: &ServerSpec,
        root: PathBuf,
        repaint: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let exe = &spec.program;
        let name = exe
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "language server".into());
        let mut child = daedalus_core::lsp::tool_command(exe)
            .args(&spec.args)
            .current_dir(&root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Cannot start {}: {e}", exe.display()))?;
        let stdin = child.stdin.take().ok_or("no stdin")?;
        let stdout = child.stdout.take().ok_or("no stdout")?;
        let stderr = child.stderr.take().ok_or("no stderr")?;

        let (tx, rx) = std::sync::mpsc::channel();
        let repaint = Arc::new(repaint);
        let wake = repaint.clone();
        std::thread::Builder::new()
            .name("daedalus-lsp-read".into())
            .spawn(move || {
                let mut stdout = stdout;
                let mut decoder = Decoder::default();
                let mut buf = [0u8; 32 * 1024];
                loop {
                    match stdout.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            decoder.push(&buf[..n]);
                            let mut any = false;
                            while let Some(msg) = decoder.next_message() {
                                if let Ok(v) = msg
                                    && tx.send(v).is_err()
                                {
                                    return;
                                }
                                any = true;
                            }
                            if any {
                                wake();
                            }
                        }
                    }
                }
                wake();
            })
            .map_err(|e| e.to_string())?;

        let stderr_tail = Arc::new(Mutex::new(VecDeque::new()));
        let tail = stderr_tail.clone();
        let _ = std::thread::Builder::new()
            .name("daedalus-lsp-stderr".into())
            .spawn(move || {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    if let Ok(mut t) = tail.lock() {
                        if t.len() >= 20 {
                            t.pop_front();
                        }
                        t.push_back(line);
                    }
                }
            });

        let mut server = Self {
            name,
            child,
            stdin,
            rx,
            client: LspClient::new(language, &root),
            stderr_tail,
            dirty_since: HashMap::new(),
            saved: HashMap::new(),
        };
        let init = server.client.initialize(std::process::id());
        server.send(&init);
        Ok(server)
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    fn phase(&self, phase: ServerPhase) -> Command {
        Command::ServerState {
            language: self.client.language,
            name: self.name.clone(),
            phase,
        }
    }

    fn send(&mut self, msg: &Value) {
        let _ = self
            .stdin
            .write_all(&lsp::encode(msg))
            .and_then(|_| self.stdin.flush());
    }

    /// Handle incoming messages. Returns false once the server is gone.
    pub fn poll(&mut self, out: &mut Vec<Command>) -> bool {
        loop {
            match self.rx.try_recv() {
                Ok(msg) => {
                    for ev in self.client.handle(msg) {
                        match ev {
                            LspEvent::Send(m) => self.send(&m),
                            LspEvent::Ready(caps) => {
                                out.push(self.phase(ServerPhase::Running(String::new())));
                                out.push(Command::ServerCaps {
                                    language: self.client.language,
                                    caps,
                                });
                            }
                            LspEvent::Diagnostics { path, items } => {
                                out.push(Command::Diagnostics { path, items })
                            }
                            LspEvent::Status(s) => out.push(self.phase(ServerPhase::Running(s))),
                            LspEvent::Insight { seq, result } => {
                                out.push(Command::InsightResult { seq, result })
                            }
                            LspEvent::Failed(e) => out.push(self.phase(ServerPhase::Stopped(e))),
                            LspEvent::Error(e) => {
                                out.push(Command::LspStatus(format!("{}: {e}", self.name)))
                            }
                        }
                    }
                }
                Err(TryRecvError::Empty) => return true,
                Err(TryRecvError::Disconnected) => {
                    if self.client.state != ServerState::ShuttingDown {
                        let last = self
                            .stderr_tail
                            .lock()
                            .ok()
                            .and_then(|t| t.back().cloned())
                            .unwrap_or_default();
                        out.push(self.phase(ServerPhase::Stopped(if last.is_empty() {
                            "exited".into()
                        } else {
                            format!("exited ({last})")
                        })));
                    }
                    return false;
                }
            }
        }
    }

    /// Mirror open editors into the server. Returns true if a change is
    /// waiting on the debounce (the caller should repaint soon).
    pub fn sync(&mut self, state: &AppState) -> bool {
        if self.client.state != ServerState::Ready {
            return false;
        }
        let root = self.client.root.clone();
        let lang = self.client.language;
        let mut waiting = false;
        let mut live = Vec::new();
        for tab in &state.editors {
            let Some(path) = &tab.path else { continue };
            if tab.language.server_family() != lang || !path.starts_with(&root) {
                continue;
            }
            live.push(path.clone());
            let version = tab.buffer.version();
            if !self.client.is_open(path) {
                let msg = self
                    .client
                    .did_open(path, &tab.buffer.rope().to_string(), version);
                self.send(&msg);
                self.saved.insert(path.clone(), version);
                continue;
            }
            if self.client.synced_version(path) != Some(version) {
                let since = self
                    .dirty_since
                    .entry(path.clone())
                    .or_insert((version, Instant::now()));
                if since.0 != version {
                    *since = (version, Instant::now());
                }
                // Saves flush immediately; typing waits for a pause.
                if !tab.buffer.is_dirty() || since.1.elapsed() >= CHANGE_DEBOUNCE {
                    if let Some(msg) =
                        self.client
                            .did_change(path, &tab.buffer.rope().to_string(), version)
                    {
                        self.send(&msg);
                    }
                    self.dirty_since.remove(path);
                } else {
                    waiting = true;
                }
            }
            // Saved (clean) at a version we have not announced: didSave.
            if !tab.buffer.is_dirty()
                && self.client.synced_version(path) == Some(version)
                && self.saved.get(path) != Some(&version)
            {
                if let Some(msg) = self.client.did_save(path) {
                    self.send(&msg);
                }
                self.saved.insert(path.clone(), version);
            }
        }
        for path in self.client.open_paths() {
            if !live.contains(&path) {
                if let Some(msg) = self.client.did_close(&path) {
                    self.send(&msg);
                }
                self.saved.remove(&path);
                self.dirty_since.remove(&path);
            }
        }
        waiting
    }

    /// Send a code-insight request. The document is synced first (skipping
    /// the typing debounce) so the server sees what the editor shows.
    #[allow(clippy::too_many_arguments)]
    pub fn insight(
        &mut self,
        state: &AppState,
        kind: lsp::InsightKind,
        seq: u64,
        path: &std::path::Path,
        line: usize,
        col: usize,
        line_text: &str,
        trigger: Option<char>,
    ) -> bool {
        if self.client.state != ServerState::Ready {
            return false;
        }
        if let Some(tab) = state
            .editors
            .iter()
            .find(|t| t.path.as_deref() == Some(path))
        {
            let version = tab.buffer.version();
            if !self.client.is_open(path) {
                let msg = self
                    .client
                    .did_open(path, &tab.buffer.rope().to_string(), version);
                self.send(&msg);
                self.saved.insert(path.to_path_buf(), version);
            } else if self.client.synced_version(path) != Some(version)
                && let Some(msg) =
                    self.client
                        .did_change(path, &tab.buffer.rope().to_string(), version)
            {
                self.send(&msg);
                self.dirty_since.remove(path);
            }
        }
        let unit_col = lsp::unit_col(line_text, col, self.client.unit);
        let msg = self
            .client
            .insight_request(kind, seq, path, line, unit_col, trigger);
        self.send(&msg);
        true
    }

    pub fn shutdown(mut self) {
        for msg in self.client.shutdown() {
            self.send(&msg);
        }
        // Give it a moment to exit cleanly, then make sure.
        let deadline = Instant::now() + Duration::from_millis(300);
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
    use daedalus_core::lsp::Severity;
    use daedalus_core::state::EditorTab;

    /// End-to-end with the real rust-analyzer (slow: loads the sysroot and
    /// runs `cargo check`). `cargo test -p daedalus-app -- --ignored`
    #[test]
    #[ignore]
    fn rust_analyzer_publishes_diagnostics_for_an_open_file() {
        if lsp::find_server(Language::Rust).is_none() {
            eprintln!("rust-analyzer not installed; skipping");
            return;
        }
        let root = std::env::temp_dir().join(format!("daedalus-ra-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"ra_probe\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .unwrap();
        let main = root.join("src/main.rs");
        std::fs::write(&main, "fn main() {\n    let x: i32 = \"text\";\n}\n").unwrap();
        let root = root.canonicalize().unwrap();
        let main = main.canonicalize().unwrap();

        let mut state = AppState::default();
        state.project.root = Some(root.clone());
        state.open_tab(EditorTab::open(&main).unwrap());

        let spec = lsp::find_server(Language::Rust).expect("rust-analyzer");
        let mut server = LanguageServer::start(Language::Rust, &spec, root.clone(), || {}).unwrap();
        let deadline = Instant::now() + Duration::from_secs(180);
        let mut found = None;
        while Instant::now() < deadline && found.is_none() {
            let mut out = Vec::new();
            assert!(server.poll(&mut out), "server exited: {out:?}");
            server.sync(&state);
            for c in out {
                if let Command::Diagnostics { path, items } = c
                    && path == main
                    && let Some(d) = items.iter().find(|d| d.severity == Severity::Error)
                {
                    found = Some(d.clone());
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        server.shutdown();
        let _ = std::fs::remove_dir_all(&root);
        let d = found.expect("no error diagnostic from rust-analyzer within 180 s");
        assert_eq!(d.line, 1, "{d:?}");
        eprintln!("rust-analyzer: {:?} {}", d.code, d.message);
    }

    /// Completion, hover and definition from the real rust-analyzer.
    /// `cargo test -p daedalus-app -- --ignored`
    #[test]
    #[ignore]
    fn rust_analyzer_completes_hovers_and_finds_definitions() {
        let Some(spec) = lsp::find_server(Language::Rust) else {
            eprintln!("rust-analyzer not installed; skipping");
            return;
        };
        let root = std::env::temp_dir().join(format!("daedalus-ra-ins-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"ra_ins\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .unwrap();
        let src = "struct Maze { width: usize }\nimpl Maze {\n    fn carve(&self) -> usize { self.width }\n}\nfn main() {\n    let m = Maze { width: 3 };\n    m.\n}\n";
        let main = root.join("src/main.rs");
        std::fs::write(&main, src).unwrap();
        let root = root.canonicalize().unwrap();
        let main = main.canonicalize().unwrap();
        let mut state = AppState::default();
        state.project.root = Some(root.clone());
        state.open_tab(EditorTab::open(&main).unwrap());
        let mut server = LanguageServer::start(Language::Rust, &spec, root.clone(), || {}).unwrap();

        let ask = |server: &mut LanguageServer, kind, seq, line, col: usize| {
            let line_text = src.lines().nth(line).unwrap().to_owned();
            server.insight(&state, kind, seq, &main, line, col, &line_text, None)
        };
        let deadline = Instant::now() + Duration::from_secs(180);
        let (mut labels, mut hover, mut def) = (Vec::<String>::new(), String::new(), None);
        let mut seq = 0;
        while Instant::now() < deadline && (labels.is_empty() || hover.is_empty() || def.is_none())
        {
            let mut out = Vec::new();
            assert!(server.poll(&mut out), "server exited: {out:?}");
            server.sync(&state);
            for c in out {
                if let Command::InsightResult { result, .. } = c {
                    match result {
                        lsp::InsightResult::Completion(items) => {
                            labels = items.into_iter().map(|i| i.label).collect()
                        }
                        lsp::InsightResult::Hover(t) => hover = t,
                        lsp::InsightResult::Definition(l) => def = l.into_iter().next(),
                        lsp::InsightResult::Signature(_) => {}
                    }
                }
            }
            // Re-ask every 2 s until the server has loaded the crate.
            if seq % 40 == 0 {
                if labels.is_empty() {
                    ask(
                        &mut server,
                        lsp::InsightKind::Completion,
                        seq as u64 + 1,
                        6,
                        6,
                    );
                }
                if hover.is_empty() {
                    ask(&mut server, lsp::InsightKind::Hover, seq as u64 + 2, 5, 13);
                }
                if def.is_none() {
                    ask(
                        &mut server,
                        lsp::InsightKind::Definition,
                        seq as u64 + 3,
                        5,
                        13,
                    );
                }
            }
            seq += 1;
            std::thread::sleep(Duration::from_millis(50));
        }
        server.shutdown();
        let _ = std::fs::remove_dir_all(&root);
        eprintln!("completion: {labels:?}\nhover: {hover:?}\ndefinition: {def:?}");
        assert!(labels.iter().any(|l| l.starts_with("carve")), "{labels:?}");
        assert!(labels.iter().any(|l| l == "width"), "{labels:?}");
        assert!(hover.contains("struct Maze"), "{hover:?}");
        assert_eq!(def.map(|d| d.line), Some(0));
    }

    /// (language, file, source, line, col, trigger, expected label prefix)
    type Case<'a> = (
        Language,
        &'a str,
        &'a str,
        usize,
        usize,
        Option<char>,
        &'a str,
    );

    /// Ask each case's server for completion until the expected item shows
    /// up; skips languages whose server is not installed.
    fn complete_cases(root: &std::path::Path, cases: &[Case], wait: Duration) -> usize {
        let root = root.to_path_buf();
        let mut ran = 0;
        let found =
            |labels: &[String], want: &str| labels.iter().any(|l| l.trim_start().starts_with(want));
        for &(lang, file, src, line, col, trigger, want) in cases {
            let Some(spec) = lsp::find_server_in(lang, Some(&root)) else {
                eprintln!("{lang:?} server not installed; skipping");
                continue;
            };
            let path = root.join(file);
            let mut state = AppState::default();
            state.project.root = Some(root.clone());
            state.open_tab(EditorTab::open(&path).unwrap());
            let mut server = LanguageServer::start(lang, &spec, root.clone(), || {}).unwrap();
            let deadline = Instant::now() + wait;
            let (mut labels, mut caps) = (Vec::<String>::new(), None);
            let mut tick = 0u64;
            // Servers may answer early with a partial list while they load
            // the project; keep asking until the expected item shows up.
            while Instant::now() < deadline && !found(&labels, want) {
                let mut out = Vec::new();
                assert!(server.poll(&mut out), "server exited: {out:?}");
                server.sync(&state);
                for c in out {
                    match c {
                        Command::InsightResult {
                            result: lsp::InsightResult::Completion(items),
                            ..
                        } => labels = items.into_iter().map(|i| i.label).collect(),
                        Command::ServerCaps { caps: c, .. } => caps = Some(c),
                        _ => {}
                    }
                }
                if caps.is_some() && tick.is_multiple_of(20) {
                    let line_text = src.lines().nth(line).unwrap().to_owned();
                    server.insight(
                        &state,
                        lsp::InsightKind::Completion,
                        tick + 1,
                        &path,
                        line,
                        col,
                        &line_text,
                        trigger,
                    );
                }
                tick += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            server.shutdown();
            let caps = caps.expect("server announced its capabilities");
            eprintln!(
                "{lang:?} ({}): triggers {:?}, {} items, e.g. {:?}",
                spec.program.display(),
                caps.completion_triggers,
                labels.len(),
                &labels[..labels.len().min(8)]
            );
            assert!(
                found(&labels, want),
                "{want:?} not in {:?}",
                &labels[..labels.len().min(20)]
            );
            ran += 1;
        }
        ran
    }

    /// The servers Install downloads (jdtls, kotlin-language-server,
    /// marksman) and clangd from PyPI answer completion for real.
    /// `DAEDALUS_SERVERS_DIR=… cargo test -p daedalus-app -- --ignored downloaded`
    #[test]
    #[ignore]
    fn downloaded_servers_complete() {
        let root = std::env::temp_dir().join(format!("daedalus-dl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let java = "public class Maze {\n    void walk() {\n        String wall = \"w\";\n        wall.\n    }\n}\n";
        let c = "#include <stdio.h>\nint main(void) {\n    prin\n}\n";
        let md = "# Walls\n\n## Doors\n\nSee [doors](#\n";
        let kt = "fun main() {\n    val wall = \"w\"\n    wall.\n}\n";
        std::fs::write(root.join("Maze.java"), java).unwrap();
        std::fs::write(root.join("main.c"), c).unwrap();
        std::fs::write(root.join("notes.md"), md).unwrap();
        std::fs::write(root.join("Main.kt"), kt).unwrap();
        let root = root.canonicalize().unwrap();
        let cases: [Case; 4] = [
            (Language::Cpp, "main.c", c, 2, 8, None, "printf"),
            (
                Language::Markdown,
                "notes.md",
                md,
                4,
                15,
                Some('#'),
                "Doors",
            ),
            (
                Language::Java,
                "Maze.java",
                java,
                3,
                13,
                Some('.'),
                "length",
            ),
            (Language::Kotlin, "Main.kt", kt, 2, 9, Some('.'), "length"),
        ];
        let ran = complete_cases(&root, &cases, Duration::from_secs(240));
        let _ = std::fs::remove_dir_all(&root);
        eprintln!("{ran} downloaded-server cases ran");
    }

    /// Server-only languages complete through the same path as the rest.
    /// `DAEDALUS_SERVERS_DIR=… cargo test -p daedalus-app -- --ignored extra_languages_complete`
    #[test]
    #[ignore]
    fn extra_languages_complete() {
        let root = std::env::temp_dir().join(format!("daedalus-xc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let docker = "FROM alpine\nRU\n";
        let tex = "\\documentclass{article}\n\\begin{document}\n\\sec\n\\end{document}\n";
        for (f, s) in [("Dockerfile", docker), ("paper.tex", tex)] {
            std::fs::write(root.join(f), s).unwrap();
        }
        let lang = |n| Language::named(n).unwrap();
        let cases: Vec<Case> = vec![
            (lang("Dockerfile"), "Dockerfile", docker, 1, 2, None, "RUN"),
            (lang("LaTeX"), "paper.tex", tex, 2, 4, Some('\\'), "section"),
        ];
        let ran = complete_cases(&root, &cases, Duration::from_secs(60));
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(ran, cases.len(), "a server was not installed");
    }

    /// Every server-only language whose Install works here: install it
    /// into `$DAEDALUS_SERVERS_DIR`, start it, and wait for its answer to
    /// `initialize`. `DAEDALUS_EXTRA_LANGS=Zig,LaTeX` limits the run.
    /// `DAEDALUS_SERVERS_DIR=… cargo test -p daedalus-app -- --ignored extra_servers`
    #[test]
    #[ignore]
    fn extra_servers_install_and_initialize() {
        use daedalus_core::servers;
        if std::env::var_os("DAEDALUS_SERVERS_DIR").is_none() {
            eprintln!("set DAEDALUS_SERVERS_DIR; skipping");
            return;
        }
        let dir = servers::managed_dir().unwrap();
        let only = std::env::var("DAEDALUS_EXTRA_LANGS").ok();
        let root = std::env::temp_dir().join(format!("daedalus-extra-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let (mut ok, mut failed, mut skipped) = (Vec::new(), Vec::new(), Vec::new());
        for lang in Language::every().filter(|l| l.extra().is_some()) {
            let name = lang.display_name();
            if only
                .as_deref()
                .is_some_and(|o| !o.split(',').any(|n| n.eq_ignore_ascii_case(name)))
            {
                continue;
            }
            // A server that runs on a missing toolchain (crystalline
            // without `crystal`) cannot be checked here.
            if let Some(why) = servers::install_blocker(lang) {
                skipped.push(format!("{name}: {why}"));
                continue;
            }
            if lsp::find_server_in(lang, None).is_none() {
                match servers::plan(lang, &dir, lsp::locate_exe) {
                    Err(why) => {
                        skipped.push(format!("{name}: {why}"));
                        continue;
                    }
                    Ok(steps) => {
                        if let Err(e) = servers::run_steps(&steps) {
                            failed.push(format!("{name}: install: {e}"));
                            continue;
                        }
                    }
                }
            }
            let Some(spec) = lsp::find_server_in(lang, None) else {
                failed.push(format!("{name}: installed but not found"));
                continue;
            };
            let mut server = match LanguageServer::start(lang, &spec, root.clone(), || {}) {
                Ok(s) => s,
                Err(e) => {
                    failed.push(format!("{name}: {e}"));
                    continue;
                }
            };
            let deadline = Instant::now() + Duration::from_secs(60);
            let mut ready = false;
            let mut alive = true;
            while alive && !ready && Instant::now() < deadline {
                let mut out = Vec::new();
                alive = server.poll(&mut out);
                ready = out.iter().any(|c| matches!(c, Command::ServerCaps { .. }));
                std::thread::sleep(Duration::from_millis(50));
            }
            let tail = server
                .stderr_tail
                .lock()
                .map(|t| t.back().cloned().unwrap_or_default())
                .unwrap_or_default();
            server.shutdown();
            if ready {
                ok.push(format!("{name} ({})", spec.program.display()));
            } else {
                failed.push(format!("{name}: no initialize answer ({tail})"));
            }
        }
        eprintln!("ready:\n  {}", ok.join("\n  "));
        eprintln!("cannot install here:\n  {}", skipped.join("\n  "));
        eprintln!("failed:\n  {}", failed.join("\n  "));
        assert!(failed.is_empty(), "{failed:#?}");
    }

    /// Real web servers (vscode-langservers-extracted): HTML tags after
    /// `<`, CSS properties and values, and the trigger characters each
    /// server announces. Finds them on PATH or in the IDE's server folder
    /// (`DAEDALUS_SERVERS_DIR`). `cargo test -p daedalus-app -- --ignored`
    #[test]
    #[ignore]
    fn web_servers_complete_html_and_css() {
        let root = std::env::temp_dir().join(format!("daedalus-web-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let html_src = "<!DOCTYPE html>\n<html>\n<body>\n  <di\n  <\n</body>\n</html>\n";
        let css_src = ".wall {\n  col\n}\n";
        let value_src = ".door {\n  display: \n}\n";
        let js_src = "const maze = 'walls';\nmaze.\n";
        let vue_src = "<script setup lang=\"ts\">\nconst walls = 3\n</script>\n<template>\n  <di\n</template>\n";
        std::fs::write(root.join("index.html"), html_src).unwrap();
        std::fs::write(root.join("site.css"), css_src).unwrap();
        std::fs::write(root.join("door.css"), value_src).unwrap();
        std::fs::write(root.join("app.js"), js_src).unwrap();
        std::fs::write(root.join("Maze.vue"), vue_src).unwrap();
        let svelte_src = "<script>\n  let walls = 3;\n</script>\n\n<di\n";
        std::fs::write(root.join("Maze.svelte"), svelte_src).unwrap();
        let root = root.canonicalize().unwrap();
        let cases: [Case; 7] = [
            (Language::Html, "index.html", html_src, 3, 5, None, "div"),
            // Typing `<` (a trigger the server announced) lists the tags.
            (
                Language::Html,
                "index.html",
                html_src,
                4,
                3,
                Some('<'),
                "section",
            ),
            (Language::Css, "site.css", css_src, 1, 5, None, "color"),
            // After `display: ` the values, not the properties.
            (
                Language::Css,
                "door.css",
                value_src,
                1,
                11,
                None,
                "inline-block",
            ),
            // JavaScript goes to typescript-language-server: string methods.
            (
                Language::TypeScript,
                "app.js",
                js_src,
                1,
                5,
                Some('.'),
                "toUpperCase",
            ),
            // Vue templates know HTML tags.
            (Language::Vue, "Maze.vue", vue_src, 4, 5, None, "div"),
            (
                Language::Svelte,
                "Maze.svelte",
                svelte_src,
                4,
                3,
                None,
                "div",
            ),
        ];
        let ran = complete_cases(&root, &cases, Duration::from_secs(60));
        let _ = std::fs::remove_dir_all(&root);
        eprintln!("{ran} web cases ran");
    }
}
