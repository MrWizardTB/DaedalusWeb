//! Wires the command bus, keymap and effects to eframe.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

use daedalus_core::config::{self, Config};
use daedalus_core::index::{self, ProjectIndex};
use daedalus_core::state::ServerPhase;
use daedalus_core::{AppState, Command, CommandBus, Language};
use egui::{KeyboardShortcut, ViewportCommand};

use crate::language_server::LanguageServer;
use crate::processes::Processes;
use crate::shift_shift::ShiftShift;
use crate::sysinfo;

pub struct DaedalusApp {
    state: AppState,
    bus: CommandBus,
    keymap: Vec<(KeyboardShortcut, Command)>,
    shift_shift: ShiftShift,
    last_poll: Option<Instant>,
    /// Memory reading in flight (`ps`/`tasklist` can take 100+ ms).
    memory_rx: Option<Receiver<(u64, u64)>>,
    /// `DAEDALUS_WINDOW_SIZE=WxH`: force a window size after startup (layout
    /// checks at 1440×900 / 1280 px when the window manager auto-maximises).
    forced_size: Option<(egui::Vec2, u32)>,
    /// Set once the user confirmed exit, so the close request goes through.
    allow_close: bool,
    /// Where settings are persisted (`None`: no config dir on this system).
    config_path: Option<PathBuf>,
    /// The settings file as this window last read or wrote it: the base of
    /// the merge when another window saved in between.
    config_base: Config,
    /// Zoom factor before the user's UI-zoom setting (`DAEDALUS_PPP`).
    base_zoom: f32,
    applied_zoom_percent: u32,
    /// Theme name and user themes last applied (Settings › Appearance).
    applied_theme: Option<(String, Vec<daedalus_core::themes::ThemeFile>)>,
    /// User themes read before the first frame when the configured theme is
    /// not a built-in, so it shows at once instead of after the background
    /// scan (no flash of Daedalus Dark).
    startup_themes: Vec<daedalus_core::themes::ThemeFile>,
    /// The missing theme already reported (once per name).
    missing_theme_reported: Option<String>,
    /// UI and editor font paths last applied.
    applied_fonts: Option<(String, String)>,
    applied_keymap: Option<std::collections::BTreeMap<String, String>>,
    /// Last keyboard/mouse activity, for Editor › Save files automatically.
    last_activity: Instant,
    was_focused: bool,
    index_job: Option<IndexJob>,
    processes: Processes,
    /// Live Edit server, while one runs (dropping it stops it).
    live: Option<daedalus_core::live_edit::LiveEditServer>,
    /// The project open when the Live Edit server started.
    live_project: Option<PathBuf>,
    /// Which editor text the Live Edit server has been sent.
    live_sync: crate::live_edit_sync::LiveEditSync,
    /// Running language servers, one per server family.
    lsp: std::collections::BTreeMap<Language, LanguageServer>,
    /// Commands sent back by one-off background jobs (project creation,
    /// SDK probing).
    jobs_tx: Sender<Command>,
    jobs_rx: Receiver<Command>,
    /// Large files read and parsed in the background (`Command::LoadFile`).
    loaded_tx: Sender<LoadedFile>,
    loaded_rx: Receiver<LoadedFile>,
    /// Modification times of the folders the Project tree shows, checked
    /// every [`TREE_WATCH_EVERY`] to pick up files made outside the IDE.
    tree_watch: (Instant, Vec<(PathBuf, Option<std::time::SystemTime>)>),
    /// A repository snapshot is being read; `vcs_again` holds a root to
    /// re-read once it lands (saves can ask faster than reads finish).
    vcs_inflight: bool,
    vcs_again: Option<PathBuf>,
    /// The profiler's sampling thread while recording.
    sampler: Option<crate::profiler::Sampler>,
    /// The debug adapter of the current session.
    debugger: Option<crate::debug_adapter::DebugAdapter>,
    /// Adapter to start once the build step succeeds.
    debug_pending: Option<(daedalus_core::dap::DebugLaunch, FileBreakpoints)>,
}

/// A background open: path, caret line, the tab or why it failed.
type LoadedFile = (
    PathBuf,
    Option<usize>,
    std::io::Result<daedalus_core::state::EditorTab>,
);

/// Breakpoints per file, as the adapter receives them.
type FileBreakpoints = Vec<(PathBuf, Vec<daedalus_core::dap::SourceBreakpoint>)>;

const TREE_WATCH_EVERY: Duration = Duration::from_millis(1500);

/// A background project-index build.
struct IndexJob {
    cancel: Arc<AtomicBool>,
    rx: Receiver<ProjectIndex>,
}

impl Drop for IndexJob {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl DaedalusApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        daedalus_ui::theme::install(&cc.egui_ctx);
        // `DAEDALUS_PPP=1`: pin pixels-per-point (layout checks on scaled displays).
        let base_zoom = std::env::var("DAEDALUS_PPP")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
            .map(|ppp| ppp / cc.egui_ctx.native_pixels_per_point().unwrap_or(1.0))
            .unwrap_or(1.0);
        let mut state = AppState::default();
        let config_path = config::config_path();
        match config_path.as_deref().map(Config::load_lenient) {
            Some(Ok((c, reset))) => {
                state.config = c;
                if !reset.is_empty() {
                    // Only those settings went back to defaults; the file as
                    // it was stays beside it.
                    if let Some(p) = &config_path {
                        let _ = std::fs::copy(p, p.with_extension("toml.bak"));
                    }
                    state.report(
                        format!(
                            "Settings reset to defaults (invalid values): {}. \
                             The previous file is config.toml.bak",
                            reset.join(", ")
                        ),
                        true,
                    );
                }
            }
            Some(Err(e)) => {
                // Keep the unreadable file for the user; start from defaults.
                if let Some(p) = &config_path {
                    let _ = std::fs::rename(p, p.with_extension("toml.bak"));
                }
                state.report(
                    format!("Settings file was unreadable ({e}); using defaults"),
                    true,
                );
            }
            None => {}
        }
        let config_base = state.config.clone();
        let theme = &state.config.appearance.theme;
        let startup_themes = if daedalus_ui::theme::BUILT_IN.iter().any(|(n, _)| n == theme) {
            Vec::new()
        } else {
            // Small TOML files only (fonts are still listed in the background).
            let mut problems = Vec::new();
            daedalus_core::themes::themes_dir()
                .map(|d| daedalus_core::themes::scan_themes(&d, &mut problems))
                .unwrap_or_default()
        };
        let (jobs_tx, jobs_rx) = std::sync::mpsc::channel();
        let (loaded_tx, loaded_rx) = std::sync::mpsc::channel();
        Self {
            config_base,
            state,
            bus: CommandBus::new(),
            keymap: daedalus_ui::actions::keymap(),
            shift_shift: ShiftShift::default(),
            last_poll: None,
            memory_rx: None,
            forced_size: forced_size_from_env().map(|s| (s, 0)),
            allow_close: false,
            config_path,
            base_zoom,
            applied_zoom_percent: 0,
            applied_theme: None,
            startup_themes,
            missing_theme_reported: None,
            applied_fonts: None,
            applied_keymap: None,
            last_activity: Instant::now(),
            was_focused: true,
            index_job: None,
            processes: Processes::default(),
            live: None,
            live_project: None,
            live_sync: Default::default(),
            lsp: Default::default(),
            jobs_tx,
            jobs_rx,
            loaded_tx,
            loaded_rx,
            tree_watch: (Instant::now(), Vec::new()),
            vcs_inflight: false,
            vcs_again: None,
            sampler: None,
            debugger: None,
            debug_pending: None,
        }
        .with_startup_path()
    }

    /// `daedalus <dir>` opens a project; `daedalus <file>` opens its folder and the file.
    fn with_startup_path(mut self) -> Self {
        self.open_startup_path();
        // Once a day, if allowed (Settings › Tools › Updates).
        // `DAEDALUS_NO_UPDATE_CHECK=1` turns it off (tests, layout checks).
        if std::env::var_os("DAEDALUS_NO_UPDATE_CHECK").is_none() {
            self.bus.push(Command::CheckForUpdates { manual: false });
        }
        // `DAEDALUS_SHOW=<window title>`: open a window at start-up (layout checks).
        if let Ok(title) = std::env::var("DAEDALUS_SHOW")
            && let Some(w) = daedalus_core::WindowId::ALL
                .into_iter()
                .find(|w| w.title().eq_ignore_ascii_case(&title))
        {
            self.bus.push(Command::ShowWindow(w));
        }
        self
    }

    fn open_startup_path(&mut self) {
        let Some(arg) = std::env::args_os().nth(1) else {
            if self.state.project.name.is_empty() {
                self.bus
                    .push(Command::ShowWindow(daedalus_core::WindowId::Welcome));
            }
            return;
        };
        // `DAEDALUS_RUN=1`: start the run configuration once the project is open.
        let run_now = std::env::var_os("DAEDALUS_RUN").is_some();
        // `file:line` (1-based) opens the file at that line.
        let (path, line) = split_line(std::path::PathBuf::from(arg));
        let path = path.canonicalize().unwrap_or(path);
        if path.is_file() {
            let root = daedalus_core::project::find_root(&path);
            self.bus.push(Command::OpenProject(root));
            self.bus.push(match line {
                Some(line) => Command::OpenFileAt { path, line },
                None => Command::OpenFile(path),
            });
        } else {
            self.bus.push(Command::OpenProject(path));
        }
        if run_now {
            self.bus.push(Command::Run);
        }
    }

    fn apply_forced_size(&mut self, ctx: &egui::Context) {
        let Some((size, frames)) = &mut self.forced_size else {
            return;
        };
        *frames += 1;
        // Give the window manager a few frames to finish mapping the window.
        if *frames == 3 {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
        } else if *frames == 6 {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(*size));
            self.forced_size = None;
        }
        ctx.request_repaint();
    }

    fn handle_input(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        let (shift, other) = ctx.input(|i| {
            let m = i.modifiers;
            let other = m.ctrl || m.alt || m.command || m.mac_cmd || !i.keys_down.is_empty();
            (m.shift, other)
        });
        if self.shift_shift.update(shift, other, now) {
            self.bus.push(Command::ShowWindow(
                daedalus_core::WindowId::SearchEverywhere,
            ));
        }

        // While a dialog or overlay is up, its own widgets own the keyboard.
        let modal = self.state.search_open
            || self.state.dialog.is_some()
            || self.state.open_dialog.is_some()
            || self.state.pending_close.is_some()
            || self.state.pending_quit
            || self.state.file_prompt.is_some()
            || self.state.pending_delete.is_some()
            || self.state.vcs.pending_rollback.is_some()
            || self.state.clone_dialog.is_some()
            || self.state.update.open;
        if modal {
            return;
        }
        // A focused terminal gets Ctrl+letter keys (Ctrl+C, Ctrl+D, Ctrl+R…);
        // shortcuts with Alt or function keys still work.
        // Settings › Keymap is recording a new shortcut: keys go there.
        if daedalus_ui::actions::recording() {
            return;
        }
        let terminal_focused = daedalus_ui::windows::terminal::is_focused(ctx)
            || daedalus_ui::windows::main_window::run_input_focused(ctx);
        let keymap = &self.keymap;
        let bus = &mut self.bus;
        ctx.input_mut(|i| {
            for (shortcut, cmd) in keymap {
                let ctrl_only = shortcut.modifiers.command && !shortcut.modifiers.alt;
                if terminal_focused && ctrl_only {
                    continue;
                }
                if i.consume_shortcut(shortcut) {
                    bus.push(cmd.clone());
                }
            }
        });
    }

    fn apply_zoom(&mut self, ctx: &egui::Context) {
        let pct = self.state.config.appearance.zoom_percent.clamp(50, 250);
        if pct != self.applied_zoom_percent {
            self.applied_zoom_percent = pct;
            ctx.set_zoom_factor(self.base_zoom * pct as f32 / 100.0);
        }
    }

    /// Theme and fonts from the config — or from the Settings draft while
    /// the dialog is open, so choices preview at once (Cancel reverts).
    fn apply_appearance(&mut self, ctx: &egui::Context) {
        let a = self
            .state
            .settings
            .draft
            .as_ref()
            .map_or(&self.state.config.appearance, |d| &d.appearance)
            .clone();
        let user = self
            .state
            .settings
            .appearance
            .as_ref()
            .map(|s| s.themes.clone())
            .unwrap_or_else(|| self.startup_themes.clone());
        if self.applied_theme.is_none() && self.state.settings.appearance.is_none() {
            // User themes and fonts are listed once, in the background.
            self.bus.push(Command::ScanAppearance);
        }
        let theme_key = (a.theme.clone(), user);
        if self.applied_theme.as_ref() != Some(&theme_key) {
            let (palette, bad) = daedalus_ui::theme::resolve(&theme_key.0, &theme_key.1);
            let known = daedalus_ui::theme::BUILT_IN
                .iter()
                .any(|(n, _)| *n == theme_key.0)
                || theme_key.1.iter().any(|t| t.name == theme_key.0);
            if !known && self.missing_theme_reported.as_ref() != Some(&theme_key.0) {
                // Shown for this session only: the setting keeps the name,
                // so the theme comes back once its file is there again.
                let dir = daedalus_core::themes::themes_dir()
                    .map(|d| d.display().to_string())
                    .unwrap_or_else(|| "the themes folder".into());
                self.state.report(
                    format!(
                        "Theme \"{}\" was not found in {dir}; showing Daedalus Dark \
                         until it is back (your setting is kept)",
                        theme_key.0
                    ),
                    true,
                );
                self.missing_theme_reported = Some(theme_key.0.clone());
            }
            if !bad.is_empty() {
                self.state.report(
                    format!(
                        "Theme \"{}\": unknown keys or colours ignored: {}",
                        theme_key.0,
                        bad.join(", ")
                    ),
                    true,
                );
            }
            daedalus_ui::theme::set_palette(ctx, palette);
            self.applied_theme = Some(theme_key);
        }
        let font_key = (a.ui_font.clone(), a.editor_font.clone());
        if self.applied_fonts.as_ref() != Some(&font_key) {
            let mut load = |path: &str, what: &str| -> Option<Vec<u8>> {
                if path.is_empty() {
                    return None;
                }
                match daedalus_core::themes::read_font(std::path::Path::new(path)) {
                    Ok(b) => Some(b),
                    Err(e) => {
                        self.state
                            .report(format!("Cannot use {what} font {path}: {e}"), true);
                        None
                    }
                }
            };
            let fonts = daedalus_ui::theme::UserFonts {
                ui: load(&font_key.0, "interface"),
                editor: load(&font_key.1, "editor"),
            };
            daedalus_ui::theme::install_fonts(ctx, fonts);
            self.applied_fonts = Some(font_key);
        }
    }

    /// Settings › Keymap: rebuild the shortcut table when the user's
    /// bindings change.
    fn apply_keymap(&mut self) {
        let o = &self.state.config.keymap.overrides;
        if self.applied_keymap.as_ref() != Some(o) {
            daedalus_ui::actions::set_overrides(o);
            self.keymap = daedalus_ui::actions::keymap();
            self.applied_keymap = Some(o.clone());
        }
    }

    /// Editor › Save files automatically.
    fn auto_save(&mut self, ctx: &egui::Context) {
        use daedalus_core::config::AutoSave;
        let mode = self.state.config.editor.autosave;
        let (active, focused) = ctx.input(|i| {
            let active = i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Text(_)
                        | egui::Event::Key { .. }
                        | egui::Event::Paste(_)
                        | egui::Event::PointerButton { .. }
                )
            });
            (active, i.viewport().focused.unwrap_or(true))
        });
        let now = Instant::now();
        if active {
            self.last_activity = now;
        }
        let lost_focus = self.was_focused && !focused;
        self.was_focused = focused;
        let pending = self
            .state
            .editors
            .iter()
            .any(|t| t.path.is_some() && t.buffer.is_dirty());
        if !pending {
            return;
        }
        match mode {
            AutoSave::Off => {}
            AutoSave::OnFocusLoss if lost_focus => self.bus.push(Command::AutoSave),
            AutoSave::OnFocusLoss => {}
            AutoSave::AfterDelay => {
                let idle = now.duration_since(self.last_activity);
                if idle >= Duration::from_secs(1) {
                    self.bus.push(Command::AutoSave);
                } else {
                    ctx.request_repaint_after(Duration::from_secs(1) - idle);
                }
            }
        }
    }

    fn poll_processes(&mut self, ctx: &egui::Context) {
        let mut out = Vec::new();
        self.processes.poll_run(&mut out);
        self.processes.poll_terminals(&mut out);
        for c in out {
            self.bus.push(c);
        }
        if self.processes.has_pending_terminal_output() {
            ctx.request_repaint();
        }
    }

    fn poll_lsp(&mut self) {
        let mut out = Vec::new();
        self.lsp.retain(|_, server| server.poll(&mut out));
        for c in out {
            self.bus.push(c);
        }
    }

    fn sync_lsp(&mut self, ctx: &egui::Context) {
        let mut waiting = false;
        for server in self.lsp.values_mut() {
            waiting |= server.sync(&self.state);
        }
        if waiting {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    /// Reload the Project tree when a shown folder gains or loses entries
    /// (a folder's mtime changes then). A different set of folders (the user
    /// expanded one) only resets the baseline.
    fn watch_tree(&mut self) {
        if self.tree_watch.0.elapsed() < TREE_WATCH_EVERY || self.state.project.root.is_none() {
            return;
        }
        let now: Vec<_> = self
            .state
            .tree
            .loaded_dirs()
            .into_iter()
            .map(|d| {
                let t = std::fs::metadata(&d).and_then(|m| m.modified()).ok();
                (d, t)
            })
            .collect();
        let old = std::mem::replace(&mut self.tree_watch, (Instant::now(), now));
        let same_dirs = old.1.len() == self.tree_watch.1.len()
            && old
                .1
                .iter()
                .zip(&self.tree_watch.1)
                .all(|(a, b)| a.0 == b.0);
        if same_dirs && old.1 != self.tree_watch.1 {
            self.bus.push(Command::TreeChangedOnDisk);
        }
    }

    /// Stop servers without blocking the frame (each waits up to 300 ms).
    fn stop_servers(&mut self) {
        for (_, server) in std::mem::take(&mut self.lsp) {
            let _ = std::thread::Builder::new()
                .name("daedalus-lsp-stop".into())
                .spawn(move || server.shutdown());
        }
    }

    fn start_adapter(
        &mut self,
        ctx: &egui::Context,
        launch: &daedalus_core::dap::DebugLaunch,
        bps: FileBreakpoints,
    ) {
        if let Some(old) = self.debugger.take() {
            std::thread::spawn(move || old.shutdown());
        }
        let repaint = ctx.clone();
        match crate::debug_adapter::DebugAdapter::start(launch, bps, move || {
            repaint.request_repaint()
        }) {
            Ok(a) => self.debugger = Some(a),
            Err(e) => {
                self.bus
                    .push(Command::Dap(daedalus_core::dap::DapEvent::Error(e)));
                self.bus
                    .push(Command::Dap(daedalus_core::dap::DapEvent::Terminated));
            }
        }
    }

    fn poll_debugger(&mut self) {
        let Some(a) = &mut self.debugger else { return };
        let mut out = Vec::new();
        let alive = a.poll(&mut out);
        for ev in out {
            self.bus.push(Command::Dap(ev));
        }
        if !alive {
            self.debugger = None;
        }
    }

    fn poll_jobs(&mut self, ctx: &egui::Context) {
        while let Ok((path, line, result)) = self.loaded_rx.try_recv() {
            for effect in self.state.file_loaded(&path, line, result) {
                self.effect(ctx, effect);
            }
        }
        while let Ok(cmd) = self.jobs_rx.try_recv() {
            if let Command::DebugPrepared(r) = &cmd {
                let pending = self.debug_pending.take();
                if let (Ok(_), Some((launch, bps))) = (r, pending) {
                    self.bus.push(cmd);
                    self.start_adapter(ctx, &launch, bps);
                    continue;
                }
            }
            if matches!(cmd, Command::VcsLoaded(_)) {
                self.vcs_inflight = false;
                if let Some(root) = self.vcs_again.take() {
                    self.bus.push(Command::VcsRefresh(root));
                }
            }
            self.bus.push(cmd);
        }
    }

    /// Run `job` on a thread; it reports back through `jobs_tx`.
    fn spawn_job(
        &mut self,
        ctx: &egui::Context,
        name: &str,
        job: impl FnOnce(&dyn Fn(Command)) + Send + 'static,
    ) -> Result<(), String> {
        let tx = self.jobs_tx.clone();
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name(format!("daedalus-{name}"))
            .spawn(move || {
                let send = |c: Command| {
                    let _ = tx.send(c);
                    ctx.request_repaint();
                };
                job(&send);
            })
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn poll_index(&mut self) {
        let Some(job) = &self.index_job else {
            return;
        };
        match job.rx.try_recv() {
            Ok(index) => {
                self.bus.push(Command::IndexReady(Box::new(index)));
                self.index_job = None;
            }
            Err(TryRecvError::Disconnected) => self.index_job = None,
            Err(TryRecvError::Empty) => {}
        }
    }

    fn start_index(&mut self, ctx: &egui::Context, root: PathBuf) {
        // Dropping the previous job cancels it.
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = std::sync::mpsc::channel();
        let flag = cancel.clone();
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("daedalus-index".into())
            .spawn(move || {
                let index = index::build(&root, &flag);
                if !flag.load(Ordering::Relaxed) {
                    let _ = tx.send(index);
                    ctx.request_repaint();
                }
            });
        match spawned {
            Ok(_) => self.index_job = Some(IndexJob { cancel, rx }),
            Err(e) => self
                .state
                .report(format!("Cannot start indexing: {e}"), true),
        }
    }

    fn poll_system(&mut self) {
        if let Some(rx) = &self.memory_rx {
            match rx.try_recv() {
                Ok((used, total)) => {
                    self.state.status.memory_used_mb = used;
                    self.state.status.memory_total_mb = total;
                    self.memory_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.memory_rx = None,
            }
        }
        if self
            .last_poll
            .is_some_and(|t| t.elapsed() < Duration::from_secs(2))
        {
            return;
        }
        self.last_poll = Some(Instant::now());
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("daedalus-memory".into())
            .spawn(move || {
                let _ = tx.send(sysinfo::memory_mb());
            });
        if spawned.is_ok() {
            self.memory_rx = Some(rx);
        }
    }

    fn process_commands(&mut self, ctx: &egui::Context) {
        let mut any = false;
        // Effects may enqueue follow-up commands; bound the loop defensively.
        for _ in 0..8 {
            if self.bus.is_empty() {
                break;
            }
            any = true;
            let cmds: Vec<Command> = self.bus.drain().collect();
            for cmd in cmds {
                for effect in self.state.apply(cmd) {
                    self.effect(ctx, effect);
                }
            }
        }
        if let Some(text) = self.state.clipboard_out.take() {
            ctx.copy_text(text);
        }
        if any {
            ctx.request_repaint();
        }
    }

    /// Commands that need the outside world.
    fn effect(&mut self, ctx: &egui::Context, cmd: Command) {
        match cmd {
            Command::ForceQuit => {
                self.processes.shutdown();
                if let Some(a) = self.debugger.take() {
                    a.shutdown();
                }
                for (_, server) in std::mem::take(&mut self.lsp) {
                    server.shutdown();
                }
                self.allow_close = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Command::PasteFromClipboard => ctx.send_viewport_cmd(ViewportCommand::RequestPaste),
            Command::SaveConfig => {
                if let Some(path) = self.config_path.clone() {
                    // Another window of this IDE may have saved since: keep
                    // its changes and ours instead of the last writer's only.
                    if let Ok((on_disk, _)) = Config::load_lenient(&path)
                        && on_disk != self.config_base
                    {
                        self.state.config = self.state.config.merged(&self.config_base, &on_disk);
                    }
                    match self.state.config.save(&path) {
                        Ok(()) => self.config_base = self.state.config.clone(),
                        Err(e) => self.state.report(
                            format!("Cannot save settings to {}: {e}", path.display()),
                            true,
                        ),
                    }
                }
            }
            Command::RunFormatter {
                tab,
                version,
                tool,
                text,
                file_name,
                dir,
            } => {
                let started = self.spawn_job(ctx, "formatter", move |send| {
                    let result = match daedalus_core::dev_tools::find(tool) {
                        Some(t) => daedalus_core::dev_tools::format_text(
                            t,
                            &text,
                            &file_name,
                            dir.as_deref(),
                            Duration::from_secs(20),
                        ),
                        None => Err(format!("Unknown formatter {tool}")),
                    };
                    send(Command::Formatted {
                        tab,
                        version,
                        tool,
                        result,
                    });
                });
                if let Err(e) = started {
                    self.state.report(e, true);
                }
            }
            Command::ScanAppearance => {
                let started = self.spawn_job(ctx, "appearance", |send| {
                    send(Command::AppearanceScanned(daedalus_core::themes::scan()));
                });
                if let Err(e) = started {
                    self.bus
                        .push(Command::AppearanceScanned(Default::default()));
                    self.state.report(e, true);
                }
            }
            Command::SaveThemeFile(theme) => {
                let result = daedalus_core::themes::themes_dir()
                    .ok_or_else(|| "No settings folder on this system".to_owned())
                    .and_then(|dir| {
                        daedalus_core::themes::save_theme(&dir, &theme).map_err(|e| e.to_string())
                    })
                    .map(|p| format!("Saved {}", p.display()));
                self.bus.push(Command::ThemeFileSaved(result));
            }
            Command::IndexProject(root) => self.start_index(ctx, root),
            Command::StartRun(cfg) => {
                let repaint_ctx = ctx.clone();
                if let Err(e) = self
                    .processes
                    .start_run(&cfg, move || repaint_ctx.request_repaint())
                {
                    self.bus.push(Command::RunNotStarted(e));
                }
            }
            Command::StopRun => self.processes.stop_run(),
            Command::WriteRunInput { bytes, close } => {
                self.processes.write_run_input(&bytes, close)
            }
            Command::FetchUpdate { manual } => {
                let started = self.spawn_job(ctx, "update-check", move |send| {
                    let (slug, version) = daedalus_core::updates::this_product();
                    send(Command::UpdateChecked {
                        manual,
                        result: Box::new(daedalus_core::updates::check(slug, version)),
                    });
                });
                if let Err(e) = started {
                    self.bus.push(Command::UpdateChecked {
                        manual,
                        result: Box::new(Err(e)),
                    });
                }
            }
            Command::InstallUpdate(info) => {
                let Some(dirs) = daedalus_core::edition::Dirs::current() else {
                    self.bus.push(Command::UpdateInstalled(Err(
                        "No cache folder for the download".into(),
                    )));
                    return;
                };
                let work = dirs.cache.join("update").join(&info.version);
                let started = self.spawn_job(ctx, "update-install", move |send| {
                    let result = daedalus_core::updates::install(&info, &work, &|line| {
                        send(Command::UpdateProgress(line.to_owned()))
                    });
                    send(Command::UpdateInstalled(result));
                });
                if let Err(e) = started {
                    self.bus.push(Command::UpdateInstalled(Err(e)));
                }
            }
            Command::RestartApp => {
                // The new program opens the same project, then this one quits.
                let mut cmd = match std::env::current_exe() {
                    Ok(exe) => std::process::Command::new(exe),
                    Err(e) => {
                        self.state.report(format!("Cannot restart: {e}"), true);
                        return;
                    }
                };
                if let Some(root) = &self.state.project.root {
                    cmd.arg(root);
                }
                match cmd
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                {
                    Ok(_) => self.bus.push(Command::ForceQuit),
                    Err(e) => self.state.report(format!("Cannot restart: {e}"), true),
                }
            }
            Command::CreateProject(spec) => {
                let started = self.spawn_job(ctx, "create", move |send| {
                    let result = daedalus_core::new_project::create(&spec, |step| {
                        send(Command::CreateProgress(step.to_owned()))
                    });
                    send(Command::CreateFinished(result));
                });
                if let Err(e) = started {
                    self.bus.push(Command::CreateFinished(Err(e)));
                }
            }
            Command::ScanPlugins => {
                let root = self.state.project.root.clone();
                let started = self.spawn_job(ctx, "plugins", move |send| {
                    send(Command::PluginsScanned(daedalus_core::plugins::scan()));
                    if let Some(root) = root {
                        send(Command::PluginsUsed(daedalus_core::plugins::used_in(&root)));
                    }
                });
                if started.is_err() {
                    self.bus.push(Command::PluginsScanned(Vec::new()));
                }
            }
            Command::ProbeSdks => {
                let started = self.spawn_job(ctx, "sdks", |send| {
                    send(Command::SdksProbed(sysinfo::probe_sdks()))
                });
                if started.is_err() {
                    self.bus.push(Command::SdksProbed(Vec::new()));
                }
            }
            Command::InstallToolchain { tool, shell_path } => {
                let started = self.spawn_job(ctx, "toolchain", move |send| {
                    use daedalus_core::toolchains;
                    let progress = |m: &str| send(Command::ToolchainProgress(m.to_owned()));
                    let mut result =
                        toolchains::vault().and_then(|v| toolchains::install(tool, &v, &progress));
                    if result.is_ok() {
                        daedalus_core::lsp::refresh_tool_path();
                        if shell_path {
                            result = result.map(|m| match toolchains::add_to_shell_path() {
                                Ok(f) => {
                                    format!("{m}. Added to {} (open a new terminal).", f.display())
                                }
                                Err(e) => format!("{m}. Shell PATH not changed: {e}"),
                            });
                        }
                    }
                    send(Command::ToolchainInstalled(result));
                });
                if let Err(e) = started {
                    self.bus.push(Command::ToolchainInstalled(Err(e)));
                }
            }
            Command::StartLanguageServer { language, root } => {
                if self.lsp.contains_key(&language) {
                    return;
                }
                let preferred = self.state.config.lsp.preferred_for(language);
                let Some(spec) = daedalus_core::lsp::find_server_preferring(language, preferred)
                else {
                    self.bus.push(Command::ServerState {
                        language,
                        name: String::new(),
                        phase: ServerPhase::Missing(daedalus_core::lsp::install_hint(language)),
                    });
                    return;
                };
                let repaint_ctx = ctx.clone();
                match LanguageServer::start(language, &spec, root, move || {
                    repaint_ctx.request_repaint()
                }) {
                    Ok(server) => {
                        self.bus.push(Command::ServerState {
                            language,
                            name: server.name().to_owned(),
                            phase: ServerPhase::Starting,
                        });
                        self.lsp.insert(language, server);
                    }
                    Err(e) => self.bus.push(Command::ServerState {
                        language,
                        name: String::new(),
                        phase: ServerPhase::Stopped(e),
                    }),
                }
            }
            Command::StopLanguageServer => self.stop_servers(),
            Command::LspInsight {
                language,
                kind,
                seq,
                path,
                line,
                col,
                line_text,
                trigger,
                new_name,
            } => {
                let sent = self.lsp.get_mut(&language).is_some_and(|server| {
                    server.insight(
                        &self.state,
                        kind,
                        seq,
                        &path,
                        (line, col, &line_text),
                        trigger,
                        new_name.as_deref(),
                    )
                });
                if !sent {
                    // No ready server: answer "nothing" so the editor stops waiting.
                    let result = daedalus_core::lsp::InsightResult::empty(kind);
                    self.bus.push(Command::InsightResult { seq, result });
                }
            }
            Command::WriteFileEdits(files) => {
                // All files or none; the open tabs follow only on success.
                let result = crate::file_edits::apply_all(&files);
                self.bus.push(Command::FileEditsWritten(result));
            }
            Command::VcsRefresh(root) => {
                if self.vcs_inflight {
                    self.vcs_again = Some(root);
                    return;
                }
                self.vcs_inflight = true;
                let started = self.spawn_job(ctx, "vcs", move |send| {
                    // Always answer: without VcsLoaded the in-flight flag
                    // stays set and Version Control never refreshes again.
                    let snap = std::panic::catch_unwind(|| {
                        daedalus_core::vcs::snapshot(&root, daedalus_core::git_ui::LOG_LIMIT)
                    })
                    .unwrap_or_else(|_| Err("reading the repository failed".into()));
                    send(Command::VcsLoaded(Box::new(snap)));
                });
                if let Err(e) = started {
                    self.vcs_inflight = false;
                    self.bus.push(Command::VcsLoaded(Box::new(Err(e))));
                }
            }
            Command::ProfilerAttach => {
                self.sampler = None;
                let Some(pid) = self.processes.run_pid() else {
                    self.bus.push(Command::ProfilerTick(Box::new(
                        daedalus_core::profiler::Tick {
                            ended: Some("No running program".into()),
                            ..Default::default()
                        },
                    )));
                    return;
                };
                let tx = self.jobs_tx.clone();
                let repaint = ctx.clone();
                match crate::profiler::start(pid, move |tick| {
                    let _ = tx.send(Command::ProfilerTick(Box::new(tick)));
                    repaint.request_repaint();
                }) {
                    Ok(s) => self.sampler = Some(s),
                    Err(e) => self
                        .state
                        .report(format!("Cannot start the profiler: {e}"), true),
                }
            }
            Command::ProfilerDetach => self.sampler = None,
            Command::DebugStart {
                prep,
                launch,
                breakpoints,
            } => match prep {
                Some(prep) => {
                    self.debug_pending = Some((*launch, breakpoints));
                    let started = self.spawn_job(ctx, "debug-build", move |send| {
                        send(Command::DebugPrepared(crate::processes::capture(
                            &prep,
                            Duration::from_secs(900),
                        )));
                    });
                    if let Err(e) = started {
                        self.debug_pending = None;
                        self.bus.push(Command::DebugPrepared(Err(e)));
                    }
                }
                None => self.start_adapter(ctx, &launch, breakpoints),
            },
            Command::DapRequest(req) => {
                use daedalus_core::DapRequest as R;
                if matches!(req, R::Stop) {
                    self.debug_pending = None;
                    if let Some(a) = self.debugger.take() {
                        std::thread::spawn(move || a.shutdown());
                    }
                    return;
                }
                let Some(a) = &mut self.debugger else { return };
                let c = &mut a.client;
                let msg = match req {
                    R::Continue => c.continue_(),
                    R::Next => c.step_over(),
                    R::StepIn => c.step_in(),
                    R::StepOut => c.step_out(),
                    R::Pause => c.pause(),
                    R::Scopes(f) => c.scopes(f),
                    R::Variables(r) => c.variables(r),
                    R::Evaluate {
                        tag,
                        expr,
                        frame,
                        context,
                    } => c.evaluate(tag, &expr, frame, &context),
                    R::SetBreakpoints { path, bps } => match c.set_breakpoints(&path, &bps) {
                        Some(m) => m,
                        None => return,
                    },
                    R::Stop => unreachable!("handled above"),
                };
                a.send(&msg);
            }
            Command::GradleLoadTasks(launch) => {
                let started = self.spawn_job(ctx, "gradle-tasks", move |send| {
                    send(Command::GradleTasksLoaded(crate::processes::capture(
                        &launch,
                        Duration::from_secs(180),
                    )));
                });
                if let Err(e) = started {
                    self.bus.push(Command::GradleTasksLoaded(Err(e)));
                }
            }
            Command::DbLoad(target) => {
                let t = target.clone();
                let started = self.spawn_job(ctx, "db-schema", move |send| {
                    let schema = daedalus_core::database::schema(&t);
                    send(Command::DbLoaded {
                        target: t,
                        schema: Box::new(schema),
                    });
                });
                if let Err(e) = started {
                    self.bus.push(Command::DbLoaded {
                        target,
                        schema: Box::new(Err(e)),
                    });
                }
            }
            Command::DbRun { target, sql } => {
                let t = target.clone();
                let started = self.spawn_job(ctx, "db-query", move |send| {
                    let result = daedalus_core::database::run(&t, &sql);
                    send(Command::DbRan {
                        target: t,
                        result: Box::new(result),
                    });
                });
                if let Err(e) = started {
                    self.bus.push(Command::DbRan {
                        target,
                        result: Box::new(Err(e)),
                    });
                }
            }
            Command::VcsCommit {
                root,
                request,
                hooks,
                push,
            } => {
                let started = self.spawn_job(ctx, "commit", move |send| {
                    let r = crate::git_jobs::commit(&root, &request, hooks, push.as_ref());
                    send(Command::VcsCommitted(r));
                });
                if let Err(e) = started {
                    self.bus.push(Command::VcsCommitted(Err(e)));
                }
            }
            Command::RunGit(cli) => {
                let title = cli.title.to_owned();
                let started = self.spawn_job(ctx, "git", move |send| {
                    let (ok, output) = crate::git_jobs::run_git(&cli);
                    send(Command::GitFinished {
                        title: cli.title.to_owned(),
                        ok,
                        output,
                    });
                });
                if let Err(e) = started {
                    self.bus.push(Command::GitFinished {
                        title,
                        ok: false,
                        output: e,
                    });
                }
            }
            Command::StartLive { root, open } => {
                let same = self
                    .live
                    .as_ref()
                    .is_some_and(|l| root.canonicalize().is_ok_and(|r| r == l.root()));
                if !same {
                    self.live = None;
                    self.live_sync.clear();
                    match daedalus_core::live_edit::LiveEditServer::start(&root) {
                        Ok(server) => {
                            self.live = Some(server);
                            self.live_project = self.state.project.root.clone();
                        }
                        Err(e) => {
                            self.state
                                .report(format!("Cannot start Live Edit: {e}"), true);
                            return;
                        }
                    }
                }
                let Some(server) = &self.live else { return };
                let base = server.url_for(None).unwrap_or_default();
                let Some(url) = server.url_for(open.as_deref()) else {
                    self.state
                        .report("That file is outside the Live Edit folder", true);
                    return;
                };
                self.bus.push(Command::LiveStatus(Some(base)));
                self.bus.push(Command::OpenExternally(PathBuf::from(url)));
            }
            Command::StopLive => {
                self.live = None;
                self.live_project = None;
                self.bus.push(Command::LiveStatus(None));
                self.state.report("Live Edit stopped", false);
            }
            Command::OpenExternally(path) => {
                let opener = if cfg!(target_os = "macos") {
                    "open"
                } else if cfg!(windows) {
                    "explorer"
                } else {
                    "xdg-open"
                };
                match std::process::Command::new(opener)
                    .arg(&path)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                {
                    // Reap it so it does not linger as a zombie.
                    Ok(mut child) => {
                        let _ = std::thread::Builder::new()
                            .name("daedalus-open".into())
                            .spawn(move || child.wait());
                    }
                    Err(e) => self.state.report(format!("Cannot run {opener}: {e}"), true),
                }
            }
            Command::OpenInNewWindow(path) => {
                // Only an existing absolute path: the new process takes it as
                // its one argument, never as an option.
                if !path.is_absolute() || !path.exists() {
                    self.state.report(
                        format!("Cannot open {} in a new window", path.display()),
                        true,
                    );
                    return;
                }
                let started = std::env::current_exe().and_then(|exe| {
                    std::process::Command::new(exe)
                        .arg(&path)
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn()
                });
                match started {
                    // Reap it so it does not linger as a zombie.
                    Ok(mut child) => {
                        let _ = std::thread::Builder::new()
                            .name("daedalus-window".into())
                            .spawn(move || child.wait());
                    }
                    Err(e) => self
                        .state
                        .report(format!("Cannot open a new window: {e}"), true),
                }
            }
            Command::SpawnTerminal {
                id,
                shell,
                cwd,
                cols,
                rows,
            } => {
                let repaint_ctx = ctx.clone();
                if let Err(e) =
                    self.processes
                        .spawn_terminal(id, &shell, &cwd, cols, rows, move || {
                            repaint_ctx.request_repaint()
                        })
                {
                    self.bus.push(Command::TerminalExited { id, message: e });
                }
            }
            Command::TerminalInput { id, bytes } => self.processes.write_terminal(id, &bytes),
            Command::TerminalResize { id, cols, rows } => {
                self.processes.resize_terminal(id, cols, rows)
            }
            Command::CloseTerminal(id) => self.processes.close_terminal(id),
            Command::LoadFile { path, line } => {
                let tx = self.loaded_tx.clone();
                let repaint = ctx.clone();
                let job_path = path.clone();
                let spawned = std::thread::Builder::new()
                    .name("daedalus-open".into())
                    .spawn(move || {
                        let tab = daedalus_core::state::EditorTab::open(&job_path);
                        let _ = tx.send((job_path, line, tab));
                        repaint.request_repaint();
                    });
                if let Err(e) = spawned {
                    let err = std::io::Error::other(e.to_string());
                    for effect in self.state.file_loaded(&path, line, Err(err)) {
                        self.effect(ctx, effect);
                    }
                }
            }
            other => {
                // Every remaining command is handled by AppState::apply.
                // Never drop one silently (a lost OpenFile once made files
                // in the tree impossible to open).
                debug_assert!(false, "unhandled command {other:?}");
                let name = format!("{other:?}");
                let name = name.split(['(', ' ', '{']).next().unwrap_or("").to_owned();
                self.state
                    .report(format!("Internal error: nothing handles {name}"), true);
            }
        }
    }

    /// The window's close button goes through the same unsaved-changes prompt.
    fn intercept_close(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested())
            && !self.allow_close
            && self.state.has_unsaved()
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.bus.push(Command::Quit);
        }
    }
}

impl DaedalusApp {
    /// Live Edit: send unsaved editor text to the server once typing pauses.
    fn sync_live_edit(&mut self, ctx: &egui::Context) {
        if self.live.is_some() {
            let enabled = self
                .state
                .config
                .plugins
                .is_enabled(daedalus_core::plugins::LIVE_EDIT);
            if let Some(why) = crate::live_edit_sync::stop_reason(
                enabled,
                self.live_project.as_deref(),
                self.state.project.root.as_deref(),
            ) {
                self.live = None;
                self.live_project = None;
                self.bus.push(Command::LiveStatus(None));
                self.state
                    .report(format!("Live Edit stopped: {why}"), false);
                ctx.request_repaint();
            }
        }
        let Some(server) = &self.live else {
            self.live_sync.clear();
            return;
        };
        let (pushes, wait) = self.live_sync.poll(&self.state.editors, Instant::now());
        for push in pushes {
            match push {
                crate::live_edit_sync::Push::Text(path, text) => {
                    server.set_unsaved(&path, Some(&text));
                }
                crate::live_edit_sync::Push::Saved(path) => {
                    server.set_unsaved(&path, None);
                }
            }
        }
        if let Some(wait) = wait {
            ctx.request_repaint_after(wait);
        }
    }
}

impl eframe::App for DaedalusApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.apply_forced_size(&ctx);
        self.intercept_close(&ctx);
        self.poll_system();
        self.poll_index();
        self.poll_jobs(&ctx);
        self.poll_debugger();
        self.poll_processes(&ctx);
        self.poll_lsp();
        self.watch_tree();
        self.apply_zoom(&ctx);
        self.apply_appearance(&ctx);
        self.apply_keymap();
        self.auto_save(&ctx);
        self.handle_input(&ctx);
        daedalus_ui::show(ui, &self.state, &mut self.bus);
        self.process_commands(&ctx);
        self.sync_lsp(&ctx);
        self.sync_live_edit(&ctx);
        // Keep the memory readout fresh without spinning.
        ctx.request_repaint_after(Duration::from_secs(2));
    }
}

fn forced_size_from_env() -> Option<egui::Vec2> {
    let v = std::env::var("DAEDALUS_WINDOW_SIZE").ok()?;
    let (w, h) = v.split_once('x')?;
    Some(egui::vec2(w.trim().parse().ok()?, h.trim().parse().ok()?))
}

/// `src/main.rs:42` → (`src/main.rs`, zero-based line 41), when no file is
/// literally named with the suffix.
fn split_line(arg: std::path::PathBuf) -> (std::path::PathBuf, Option<usize>) {
    if arg.exists() {
        return (arg, None);
    }
    let text = arg.to_string_lossy();
    if let Some((file, n)) = text.rsplit_once(':')
        && let Ok(n) = n.parse::<usize>()
        && n > 0
    {
        return (std::path::PathBuf::from(file), Some(n - 1));
    }
    (arg, None)
}

#[cfg(test)]
mod startup_tests {
    use super::split_line;
    use std::path::PathBuf;

    #[test]
    fn file_colon_line() {
        assert_eq!(
            split_line(PathBuf::from("/nope/a.rs:42")),
            (PathBuf::from("/nope/a.rs"), Some(41))
        );
        assert_eq!(split_line(PathBuf::from("/nope/a.rs:x")).1, None);
        assert_eq!(split_line(PathBuf::from("/nope/a.rs:0")).1, None);
    }
}
