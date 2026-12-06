//! [`AppState`]: the single source of truth every window renders from.
//!
//! Windows are stateless views: they read `AppState` and push [`Command`]s.
//! [`AppState::apply`] is the reducer for commands that only touch state;
//! commands needing the outside world (file dialogs, processes, clipboard,
//! quitting) are handed back to the app layer.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::buffer::{LineCol, TextBuffer};
use crate::command::{
    BrowsePurpose, Command, EditorAction, FileAction, Placement, RunConfigAction, StructureAction,
    StructurePage, WindowId, WizardAction,
};
use crate::config::{Config, unix_now};
use crate::file_ops;
use crate::index::{ProjectIndex, SymbolKind};
use crate::language::Language;
use crate::lexical::Lexer;
use crate::lsp::{Diagnostic, Severity};
use crate::new_project::{self, Progress, ProgressState, WizardState};
use crate::project::{NodeId, NodeKind, ProjectTree};
use crate::run::{self, RunConfig};
use crate::search::{Candidate, Category, Target};
use crate::settings::{self as settings_reg, SettingsPage};
use crate::structure::{self, ProjectModel, Sdk};
use crate::syntax::Syntax;
use crate::terminal::Screen;
use crate::welcome::WelcomeState;

/// Files larger than this are refused (the editor is not a hex viewer).
pub const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// Larger files are read and parsed off the UI thread (`Command::LoadFile`).
pub const SYNC_OPEN_BYTES: u64 = 1024 * 1024;

#[derive(Debug)]
pub struct EditorTab {
    pub title: String,
    pub path: Option<PathBuf>,
    pub buffer: TextBuffer,
    pub language: Language,
    /// Parse tree for highlighting; `None` for languages without a grammar.
    pub syntax: Option<Syntax>,
    /// Keyword/string/comment colouring for languages without a grammar.
    pub lexer: Option<Lexer>,
}

impl EditorTab {
    pub fn new(title: impl Into<String>, path: Option<PathBuf>, mut buffer: TextBuffer) -> Self {
        let title = title.into();
        let mut language = path
            .as_deref()
            .map(Language::from_path)
            .unwrap_or_else(|| Language::from_path(title.as_ref()));
        // Extensionless scripts: trust the `#!` line.
        if language == Language::PlainText && buffer.len_lines() > 0 {
            let first = buffer.line(0).to_string();
            if let Some(l) = Language::from_shebang(first.trim_end()) {
                language = l;
            }
        }
        let syntax = Syntax::new(language, &mut buffer);
        let lexer = Lexer::new(language, &buffer);
        Self {
            title,
            path,
            buffer,
            language,
            syntax,
            lexer,
        }
    }

    /// Read a file from disk.
    pub fn open(path: &Path) -> io::Result<Self> {
        let meta = std::fs::metadata(path)?;
        // Devices and pipes (`/dev/zero`, a FIFO) report no size and never end.
        if !meta.is_file() {
            return Err(io::Error::other("not a regular file"));
        }
        if meta.len() > MAX_FILE_BYTES {
            return Err(io::Error::other(format!(
                "file is too large ({} MB)",
                meta.len() / (1024 * 1024)
            )));
        }
        let mut bytes = Vec::with_capacity(meta.len() as usize);
        // The file may grow after `metadata`: read at most the limit.
        std::fs::File::open(path)?
            .take(MAX_FILE_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err(io::Error::other("file is too large"));
        }
        if bytes[..bytes.len().min(8192)].contains(&0) {
            return Err(io::Error::other("binary file"));
        }
        let buffer = TextBuffer::from_reader(bytes.as_slice())
            .map_err(|_| io::Error::other("file is not valid UTF-8"))?;
        let title = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        Ok(Self::new(title, Some(path.to_path_buf()), buffer))
    }

    /// Write the buffer to its path atomically (temp file + rename).
    pub fn save(&mut self) -> io::Result<()> {
        let Some(path) = self.path.clone() else {
            return Err(io::Error::other("this tab has no file on disk"));
        };
        // Write through a symlink to its target, so the link itself survives.
        let path = std::fs::canonicalize(&path).unwrap_or(path);
        let dir = path.parent().unwrap_or(Path::new("."));
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let tmp = dir.join(format!(".{name}.daedalus-tmp"));
        let result = (|| {
            let file = std::fs::File::create(&tmp)?;
            let mut out = io::BufWriter::new(file);
            self.buffer.write_to(&mut out)?;
            // Flush explicitly: a BufWriter dropped unflushed hides write
            // errors (disk full), and the short file would replace the original.
            let file = out.into_inner().map_err(io::IntoInnerError::into_error)?;
            file.sync_all()?;
            if let Ok(meta) = std::fs::metadata(&path) {
                std::fs::set_permissions(&tmp, meta.permissions())?;
            }
            std::fs::rename(&tmp, &path)
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        result?;
        self.buffer.mark_saved();
        Ok(())
    }

    /// Feed buffer edits to the parse tree.
    pub fn sync_syntax(&mut self) {
        match &mut self.syntax {
            Some(s) => s.update(&mut self.buffer),
            None => {
                let edits = self.buffer.take_edits();
                if let (Some(lexer), Some(row)) =
                    (&mut self.lexer, edits.iter().map(|e| e.start.row).min())
                {
                    lexer.rescan(self.buffer.rope(), row);
                }
            }
        }
    }
}

pub use crate::run::{ConsoleKind, ConsoleLine};

#[derive(Clone, Debug, Default, PartialEq)]
pub enum RunStatus {
    #[default]
    Idle,
    Running,
    Finished {
        secs: f32,
        success: bool,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProblemsScope {
    #[default]
    CurrentFile,
    Project,
}

#[derive(Clone, Debug, Default)]
pub struct ProblemsState {
    /// Diagnostics per file, as last published by the language server.
    pub by_file: BTreeMap<PathBuf, Vec<Diagnostic>>,
    pub scope: ProblemsScope,
    /// Severities filtered out of the list.
    pub hidden: BTreeSet<Severity>,
}

impl ProblemsState {
    /// Files in scope (current file only, or all).
    pub fn files<'a>(
        &'a self,
        current: Option<&'a Path>,
    ) -> impl Iterator<Item = (&'a PathBuf, &'a Vec<Diagnostic>)> + 'a {
        let scope = self.scope;
        self.by_file
            .iter()
            .filter(move |(p, _)| scope == ProblemsScope::Project || Some(p.as_path()) == current)
    }

    /// (errors, warnings, info) in scope, ignoring the severity filter.
    pub fn counts(&self, current: Option<&Path>) -> (usize, usize, usize) {
        let mut c = (0, 0, 0);
        for (_, items) in self.files(current) {
            for d in items {
                match d.severity {
                    Severity::Error => c.0 += 1,
                    Severity::Warning => c.1 += 1,
                    Severity::Info => c.2 += 1,
                }
            }
        }
        c
    }

    /// Visible diagnostics, grouped by file, most severe first within a file.
    pub fn visible<'a>(
        &'a self,
        current: Option<&'a Path>,
    ) -> Vec<(&'a PathBuf, Vec<&'a Diagnostic>)> {
        self.files(current)
            .map(|(p, items)| {
                let mut v: Vec<&Diagnostic> = items
                    .iter()
                    .filter(|d| !self.hidden.contains(&d.severity))
                    .collect();
                v.sort_by_key(|d| (d.severity, d.line, d.col));
                (p, v)
            })
            .filter(|(_, v)| !v.is_empty())
            .collect()
    }
}

/// Lines kept in the Run console.
pub const CONSOLE_LIMIT: usize = 50_000;

#[derive(Clone, Debug, Default)]
pub struct RunState {
    pub config_name: String,
    pub status: RunStatus,
    pub console: Vec<ConsoleLine>,
    /// Configurations of the open project (stored or detected).
    pub configs: Vec<RunConfig>,
    pub selected: usize,
    /// `configs` came from `.daedalus/run.toml` (else detected).
    pub stored: bool,
    /// Start the selected configuration again once the current run ends.
    pub pending_restart: bool,
    /// The running program reads typed input (not batch input, not after EOF).
    pub accepts_input: bool,
    /// The run is in a pseudo-terminal, which echoes what is typed.
    pub terminal: bool,
    /// Input sent this run, oldest first (↑/↓ in the input box).
    pub input_history: Vec<String>,
    /// The last console line is still open on this stream (no newline yet).
    open: Option<run::OutputStream>,
    /// Byte length of that open line's full text.
    open_len: usize,
    /// Per stream (stdout, stderr): bytes of the current line already shown
    /// in an earlier console line that another stream's output closed.
    shown: [usize; 2],
    /// Typed lines whose terminal echo has not arrived yet.
    pending_echo: std::collections::VecDeque<String>,
    /// Steps still to run after the current one succeeds (Build › Rebuild,
    /// before-launch steps); cleared when a step fails or is stopped.
    pub queue: std::collections::VecDeque<Queued>,
}

/// A step waiting in [`RunState::queue`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Queued {
    /// A process in the Run console.
    Launch {
        name: String,
        launch: run::Launch,
        show_run: bool,
    },
    /// Start debugging the selected configuration (after its before-launch
    /// steps).
    Debug,
}

/// Run/Debug Configurations dialog draft.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunDialog {
    pub configs: Vec<RunConfig>,
    pub selected: usize,
}

impl RunDialog {
    pub fn current(&self) -> Option<&RunConfig> {
        self.configs.get(self.selected)
    }
}

/// Project Structure dialog state.
#[derive(Clone, Debug, Default)]
pub struct StructureUi {
    pub page: StructurePage,
    pub model: Option<ProjectModel>,
    /// Draft of the editable project name / language level.
    pub name: String,
    pub level: String,
    /// `None` until probed (once per session).
    pub sdks: Option<Vec<Sdk>>,
    pub probing: bool,
    /// Toolchain being installed from the SDKs page, its progress lines and
    /// the last install's result (text, ok).
    pub installing: Option<crate::toolchains::Tool>,
    pub install_log: Vec<String>,
    pub install_result: Option<(String, bool)>,
    /// Also put the vault on the user's shell PATH (off by default).
    pub shell_path: bool,
    /// Result of the last Apply.
    pub message: Option<(String, bool)>,
}

impl StructureUi {
    pub fn dirty(&self) -> bool {
        self.model
            .as_ref()
            .is_some_and(|m| m.name != self.name || m.language_level != self.level)
    }
}

impl RunState {
    pub fn push_line(&mut self, line: ConsoleLine) {
        self.close_open();
        if self.console.len() >= CONSOLE_LIMIT {
            self.console.drain(..CONSOLE_LIMIT / 10);
        }
        self.console.push(line);
    }

    /// A new run starts: forget the previous run's open line and input.
    pub fn reset_io(&mut self, input: &run::RunInput) {
        self.open = None;
        self.open_len = 0;
        self.shown = [0, 0];
        self.pending_echo.clear();
        self.input_history.clear();
        self.terminal = *input == run::RunInput::Terminal;
        self.accepts_input = input.interactive();
    }

    /// Output on `stream`: `raw` is the whole current line so far; when
    /// `complete` it ended with a newline. An open line on the same stream
    /// is updated in place, so a prompt shows before its newline arrives.
    pub fn output(&mut self, stream: run::OutputStream, raw: &str, complete: bool) {
        let full = run::strip_ansi(run::visible_line(raw));
        let i = stream_index(stream);
        let text = full.get(self.shown[i]..).unwrap_or(&full).to_owned();
        let mut line = ConsoleLine::new(run::classify(stream, &text), text);
        if complete
            && self.terminal
            && let Some(echo) = self.pending_echo.pop_front()
            && !echo.is_empty()
            && line.text.ends_with(&echo)
        {
            line.input_from = Some(line.text.len() - echo.len());
            if line.kind == ConsoleKind::Error && line.input_from == Some(0) {
                line.kind = ConsoleKind::Normal;
            }
        }
        if self.open == Some(stream) && !self.console.is_empty() {
            let last = self.console.len() - 1;
            self.console[last] = line;
        } else {
            self.push_line(line);
        }
        if complete {
            self.open = None;
            self.shown[i] = 0;
        } else {
            self.open = Some(stream);
            self.open_len = full.len();
        }
    }

    /// Typed input: echoed here for pipes, by the terminal itself otherwise.
    pub fn typed(&mut self, text: &str) {
        self.input_history.push(text.to_owned());
        if self.terminal {
            if self.pending_echo.len() >= 16 {
                self.pending_echo.pop_front();
            }
            self.pending_echo.push_back(text.to_owned());
        } else {
            self.push_line(ConsoleLine::new(ConsoleKind::Input, text));
        }
    }

    /// Freeze the open line: what it showed is not repeated when its stream
    /// completes the line later.
    fn close_open(&mut self) {
        if let Some(o) = self.open.take() {
            self.shown[stream_index(o)] = self.open_len;
        }
    }
}

fn stream_index(s: run::OutputStream) -> usize {
    match s {
        run::OutputStream::Stdout => 0,
        run::OutputStream::Stderr => 1,
    }
}

#[derive(Clone, Debug)]
pub struct TerminalSession {
    pub id: u64,
    /// Tab label, e.g. "zsh: labyrinth-core".
    pub title: String,
    pub screen: Screen,
    /// Set when the shell has exited (message shown in the tab body).
    pub exited: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct TerminalsState {
    pub sessions: Vec<TerminalSession>,
    pub active: usize,
    next_id: u64,
}

impl TerminalsState {
    pub fn get_mut(&mut self, id: u64) -> Option<&mut TerminalSession> {
        self.sessions.iter_mut().find(|t| t.id == id)
    }

    pub fn active(&self) -> Option<&TerminalSession> {
        self.sessions.get(self.active)
    }
}

/// Shell to start: an explicit request, then Settings › Tools, then `$SHELL`,
/// then the first of zsh / bash / sh found on `PATH`.
pub fn resolve_shell(requested: Option<&str>, configured: &str) -> String {
    if let Some(r) = requested {
        return which(r).unwrap_or_else(|| r.to_owned());
    }
    if !configured.trim().is_empty() {
        return configured.trim().to_owned();
    }
    if cfg!(windows) {
        return std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into());
    }
    if let Ok(sh) = std::env::var("SHELL")
        && !sh.is_empty()
    {
        return sh;
    }
    ["zsh", "bash", "sh"]
        .iter()
        .find_map(|s| which(s))
        .unwrap_or_else(|| "/bin/sh".into())
}

pub use crate::lsp::which;

#[derive(Clone, Debug, Default)]
pub struct ProjectInfo {
    pub name: String,
    pub root: Option<PathBuf>,
}

#[derive(Clone, Debug)]
pub struct LayoutState {
    pub left: Option<WindowId>,
    pub bottom: Option<WindowId>,
    pub right: Option<WindowId>,
    pub bottom_maximized: bool,
}

impl Default for LayoutState {
    fn default() -> Self {
        Self {
            left: Some(WindowId::Project),
            bottom: Some(WindowId::Run),
            right: None,
            bottom_maximized: false,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct StatusInfo {
    pub branch: String,
    pub activity: String,
    /// `activity` describes a failure.
    pub error: bool,
    /// Resident memory of the IDE process, in MiB.
    pub memory_used_mb: u64,
    pub memory_total_mb: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilePromptKind {
    NewFile,
    NewDirectory,
    Rename,
}

/// Files put on the tree's clipboard by Cut / Copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileClipboard {
    pub paths: Vec<PathBuf>,
    /// Cut: Paste moves instead of copying.
    pub cut: bool,
}

/// The New File / New Directory / Rename prompt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilePrompt {
    pub kind: FilePromptKind,
    /// Typed New entry: the name gets this kind's extension and template.
    pub new_kind: Option<file_ops::NewKind>,
    /// File › New › template: its name (extension and text come from it).
    pub template: Option<String>,
    /// That template's extension.
    pub template_ext: Option<String>,
    /// Folder the new item goes in, or the path being renamed.
    pub target: PathBuf,
    pub value: String,
    pub error: Option<String>,
}

impl FilePrompt {
    pub fn title(&self) -> std::borrow::Cow<'static, str> {
        if let Some(t) = &self.template {
            return t.clone().into();
        }
        if let Some(k) = self.new_kind {
            return k.label().into();
        }
        match self.kind {
            FilePromptKind::NewFile => "New File",
            FilePromptKind::NewDirectory => "New Directory",
            FilePromptKind::Rename => "Rename",
        }
        .into()
    }

    /// Live validation shown under the field while typing.
    pub fn problem(&self) -> Option<String> {
        if let Some(e) = &self.error {
            return Some(e.clone());
        }
        let nested = self.kind != FilePromptKind::Rename;
        if self.value.trim().is_empty() {
            return None;
        }
        if let Err(e) = file_ops::validate_name(&self.value, nested) {
            return Some(e);
        }
        let base = match self.kind {
            FilePromptKind::Rename => self.target.parent().unwrap_or(&self.target),
            _ => &self.target,
        };
        let name = self.file_name();
        let to = base.join(&name);
        (to != self.target && to.exists()).then(|| format!("'{name}' already exists"))
    }

    /// The name that will be created: the typed text plus any extension.
    pub fn file_name(&self) -> String {
        if let Some(ext) = &self.template_ext {
            let t = crate::file_templates::FileTemplate {
                name: String::new(),
                extension: ext.clone(),
                body: String::new(),
                origin: crate::file_templates::Origin::Custom,
            };
            return t.file_name(&self.value);
        }
        match self.new_kind {
            Some(k) => k.file_name(&self.value),
            None => self.value.trim().to_owned(),
        }
    }
}

/// Structure tool window: filter text and display toggles.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StructureView {
    pub filter: String,
    /// Alphabetical instead of source order.
    pub sort_alpha: bool,
    pub hide_fields: bool,
}

/// One language server, as the status bar and Problems window show it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerPhase {
    Starting,
    /// Running; the text is progress ("Indexing 3/10") or empty when idle.
    Running(String),
    /// No server binary found; the text says what to install.
    Missing(String),
    /// Exited or failed to start.
    Stopped(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerInfo {
    /// Binary name ("rust-analyzer"), empty until known.
    pub name: String,
    pub phase: ServerPhase,
    pub caps: crate::lsp::ServerCaps,
}

impl ServerInfo {
    /// One-line summary for the status bar.
    pub fn summary(&self, lang: Language) -> String {
        let who = if self.name.is_empty() {
            lang.display_name().to_owned()
        } else {
            self.name.clone()
        };
        match &self.phase {
            ServerPhase::Starting => format!("{who}: starting"),
            ServerPhase::Running(p) if p.is_empty() => format!("{who}: ready"),
            ServerPhase::Running(p) => format!("{who}: {p}"),
            ServerPhase::Missing(hint) => {
                format!("No {} language server ({hint})", lang.display_name())
            }
            ServerPhase::Stopped(why) => format!("{who}: {why}"),
        }
    }
}

/// Languages whose server the project itself calls for, from build files.
pub fn project_languages(root: &Path) -> Vec<Language> {
    let has = |f: &str| root.join(f).exists();
    let mut out = Vec::new();
    if has("Cargo.toml") {
        out.push(Language::Rust);
    }
    let gradle_kts = has("build.gradle.kts") || has("settings.gradle.kts");
    if gradle_kts || has("src/main/kotlin") {
        out.push(Language::Kotlin);
    }
    if has("pom.xml") || ((has("build.gradle") || gradle_kts) && has("src/main/java")) {
        out.push(Language::Java);
    }
    if has("package.json") || has("tsconfig.json") {
        out.push(Language::TypeScript);
    }
    if has("pyproject.toml") || has("requirements.txt") || has("setup.py") {
        out.push(Language::Python);
    }
    if has("go.mod") {
        out.push(Language::Go);
    }
    if has("CMakeLists.txt") || has("compile_commands.json") || has("meson.build") {
        out.push(Language::Cpp);
    }
    out
}

#[derive(Debug, Default)]
pub struct AppState {
    pub project: ProjectInfo,
    pub tree: ProjectTree,
    pub selected_node: Option<NodeId>,
    pub editors: Vec<EditorTab>,
    pub active_editor: Option<usize>,
    pub layout: LayoutState,
    /// Open modal dialog, if any.
    pub dialog: Option<WindowId>,
    pub search_open: bool,
    pub welcome: bool,
    pub run: RunState,
    pub status: StatusInfo,
    /// Text the app layer should put on the system clipboard.
    pub clipboard_out: Option<String>,
    /// New File / New Directory / Rename prompt while it is open.
    pub file_prompt: Option<FilePrompt>,
    /// Path waiting for the "Delete …?" confirmation.
    pub pending_delete: Option<PathBuf>,
    /// Files cut or copied in the Project tree, waiting for Paste.
    pub file_clipboard: Option<FileClipboard>,
    /// Git tool window: repository snapshot and commit draft.
    pub vcs: crate::git_ui::VcsState,
    /// Clone from VCS dialog while it is open.
    pub clone_dialog: Option<crate::git_ui::CloneDialog>,
    /// The update window (Help › Check for Updates…, startup check).
    pub update: crate::update_state::UpdateUi,
    /// The editor's find bar.
    pub find: crate::text_ops::FindState,
    /// The Website tool window's site.
    pub website: crate::website_state::WebsiteUi,
    /// Live Edit: the running server's root URL.
    pub live_url: Option<String>,
    /// The Diff window's content while it is open.
    pub diff: Option<crate::git_ui::DiffView>,
    pub structure_view: StructureView,
    /// Debugger: breakpoints, watches and the session.
    pub debug: crate::debug_state::DebugState,
    /// Plugins window: scan results and filters.
    pub plugins: crate::plugins::PluginsView,
    /// Profiler recording of the running program.
    pub profile: crate::profiler::ProfileState,
    /// Gradle tool window.
    pub gradle: crate::gradle::GradleState,
    /// Maven tool window.
    pub maven: crate::maven::MavenState,
    /// Database tool window.
    pub db: crate::db_ui::DatabaseState,
    /// Bookmarks of the open project (`.daedalus/bookmarks.toml`).
    pub bookmarks: Vec<crate::bookmarks::Bookmark>,
    /// Code insight popups of the active editor.
    pub completion: Option<crate::intellisense::CompletionState>,
    pub hover: Option<crate::intellisense::HoverState>,
    pub signature: Option<crate::intellisense::SignatureState>,
    pub(crate) insight_seq: u64,
    pub(crate) pending_definition: Option<u64>,
    /// Find Usages results (the Usages window).
    pub usages: Option<crate::insight_state::UsagesState>,
    /// Rename Symbol dialog.
    pub rename: Option<crate::insight_state::RenameState>,
    /// A rename whose closed files are being written: its open-tab edits
    /// wait for `FileEditsWritten`, so tabs and disk change together.
    pub(crate) rename_pending: Option<crate::insight_state::PendingRename>,
    /// Uses of the name under the caret, highlighted in the editor.
    pub highlights: Option<crate::insight_state::HighlightState>,
    /// Folder browser (File › Open, wizard Browse…) is showing.
    pub open_dialog: Option<BrowsePurpose>,
    /// Tab waiting for a save / discard answer before closing.
    pub pending_close: Option<usize>,
    /// Exit waiting for a save / discard answer.
    pub pending_quit: bool,
    /// Applied user settings.
    pub config: Config,
    /// Settings dialog: selected page and the draft being edited.
    pub settings: SettingsUi,
    /// Search index of the open project.
    pub index: ProjectIndex,
    pub indexing: bool,
    /// Shell sessions in the Terminal tool window.
    pub terminals: TerminalsState,
    pub problems: ProblemsState,
    /// Language-server progress ("" when idle or no server).
    pub lsp_status: String,
    /// Language servers for the open project, by server family.
    pub servers: BTreeMap<Language, ServerInfo>,
    pub welcome_ui: WelcomeState,
    /// New Project wizard draft while it is open.
    pub wizard: Option<WizardState>,
    /// Run/Debug Configurations draft while it is open.
    pub run_dialog: Option<RunDialog>,
    pub structure: StructureUi,
    /// Effects queued by the command being applied.
    pub(crate) effects: Vec<Command>,
    /// Files being opened in the background.
    pub(crate) loading_files: Vec<PathBuf>,
}

#[derive(Clone, Debug, Default)]
pub struct SettingsUi {
    pub page: SettingsPage,
    pub draft: Option<Config>,
    /// User themes and fonts found on disk (`None` until scanned).
    pub appearance: Option<crate::themes::AppearanceScan>,
    pub scanning_appearance: bool,
    /// Result of the last theme export.
    pub theme_note: Option<(String, bool)>,
}

impl AppState {
    pub fn active_tab(&self) -> Option<&EditorTab> {
        self.editors.get(self.active_editor?)
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut EditorTab> {
        self.editors.get_mut(self.active_editor?)
    }

    pub fn is_window_open(&self, w: WindowId) -> bool {
        match w.placement() {
            Placement::Screen => self.welcome,
            Placement::Dialog => self.dialog == Some(w),
            Placement::Overlay => self.search_open,
            Placement::Left => self.layout.left == Some(w),
            Placement::Bottom => self.layout.bottom == Some(w),
            Placement::Right => self.layout.right == Some(w),
        }
    }

    pub fn open_tab(&mut self, tab: EditorTab) {
        if let Some(i) = self
            .editors
            .iter()
            .position(|t| tab.path.is_some() && t.path == tab.path)
        {
            self.active_editor = Some(i);
            return;
        }
        self.editors.push(tab);
        self.active_editor = Some(self.editors.len() - 1);
    }

    /// Live Edit for `file` (an HTML page) or the project's web root.
    /// Without a file: the active tab when it is an HTML page, else the project.
    fn live_edit(&mut self, file: Option<PathBuf>) -> Option<Command> {
        if !self.config.plugins.is_enabled(crate::plugins::LIVE_EDIT) {
            self.report("Live Edit is off: turn it on in Plugins (Daedalus)", true);
            return None;
        }
        let file = file.or_else(|| {
            let path = self.active_tab()?.path.clone()?;
            let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
            matches!(ext.as_str(), "html" | "htm" | "xhtml").then_some(path)
        });
        let project = self.project.root.clone();
        let (root, open) = match (file, project) {
            (Some(f), Some(p)) if f.starts_with(&p) => {
                // The web root when the page is in it, so `/style.css` links work.
                let web = crate::live_edit::web_root(&p);
                (if f.starts_with(&web) { web } else { p }, Some(f))
            }
            (Some(f), _) => (f.parent()?.to_path_buf(), Some(f)),
            (None, Some(p)) => (crate::live_edit::web_root(&p), None),
            (None, None) => {
                self.report("Open a project or an HTML file to use Live Edit", true);
                return None;
            }
        };
        Some(Command::StartLive { root, open })
    }

    pub fn report(&mut self, message: impl Into<String>, error: bool) {
        self.status.activity = message.into();
        self.status.error = error;
    }

    pub fn has_unsaved(&self) -> bool {
        self.editors.iter().any(|t| t.buffer.is_dirty())
    }

    /// Open a project directory: scan its tree and close all tabs.
    pub fn open_project(&mut self, path: &Path) -> io::Result<()> {
        let tree = ProjectTree::scan(path)?;
        let root_node = tree.node(tree.roots[0]);
        self.project = ProjectInfo {
            name: root_node.name.clone(),
            root: root_node.path.clone(),
        };
        self.tree = tree;
        self.selected_node = None;
        self.editors.clear();
        self.active_editor = None;
        self.pending_close = None;
        self.welcome = false;
        self.open_dialog = None;
        let (configs, selected, stored) = match run::load(path) {
            Ok(Some(file)) => {
                let sel = file
                    .configs
                    .iter()
                    .position(|c| c.name == file.selected)
                    .unwrap_or(0);
                (file.configs, sel, true)
            }
            Ok(None) => (run::detect(path), 0, false),
            Err(e) => {
                self.report(format!("Ignoring run configurations: {e}"), true);
                (run::detect(path), 0, false)
            }
        };
        self.run = RunState {
            config_name: configs
                .get(selected)
                .map(|c| c.name.clone())
                .unwrap_or_else(|| self.project.name.clone()),
            configs,
            selected,
            stored,
            ..RunState::default()
        };
        self.structure.model = None;
        self.status.branch = self
            .project
            .root
            .as_deref()
            .and_then(read_git_branch)
            .unwrap_or_default();
        let name = self.project.name.clone();
        self.problems.by_file.clear();
        self.lsp_status.clear();
        self.servers.clear();
        self.vcs = Default::default();
        self.diff = None;
        self.load_bookmarks();
        self.debug = Default::default();
        self.load_breakpoints();
        self.db = Default::default();
        self.gradle = Default::default();
        self.maven = Default::default();
        self.refresh_vcs();
        if let Some(root) = self.project.root.clone() {
            self.effects.push(Command::StopLanguageServer);
            for lang in project_languages(&root) {
                self.request_server(lang);
            }
            self.config.touch_recent(&root, &name, unix_now());
            self.index = ProjectIndex::default();
            self.indexing = true;
            self.effects.push(Command::SaveConfig);
            self.effects.push(Command::IndexProject(root));
        }
        if !self.status.error {
            self.report(format!("Opened {name} · Indexing…"), false);
        }
        Ok(())
    }

    /// Back to the Welcome screen with no project. Refuses while tabs have
    /// unsaved changes.
    fn close_project(&mut self) {
        if self.has_unsaved() {
            self.report(
                "Save or close modified tabs before closing the project",
                true,
            );
            return;
        }
        if self.run.status == RunStatus::Running {
            self.effects.push(Command::StopRun);
        }
        if self.project.root.is_some() {
            self.effects.push(Command::StopLanguageServer);
        }
        self.project = ProjectInfo::default();
        self.tree = ProjectTree::default();
        self.selected_node = None;
        self.editors.clear();
        self.active_editor = None;
        self.run = RunState::default();
        self.problems.by_file.clear();
        self.lsp_status.clear();
        self.servers.clear();
        self.vcs = Default::default();
        self.diff = None;
        self.bookmarks.clear();
        self.db = Default::default();
        self.gradle = Default::default();
        self.maven = Default::default();
        self.debug = Default::default();
        self.index = ProjectIndex::default();
        self.indexing = false;
        self.loading_files.clear();
        self.status.branch.clear();
        self.structure.model = None;
        self.dialog = None;
        self.report("", false);
        self.show_window(WindowId::Welcome);
    }

    pub fn open_file(&mut self, path: &Path) {
        self.open_file_at(path, None);
    }

    /// Open `path` (or switch to its tab) and put the caret on zero-based
    /// `line`. Files over [`SYNC_OPEN_BYTES`] load in the background.
    pub(crate) fn open_file_at(&mut self, path: &Path, line: Option<usize>) {
        if let Some(i) = self
            .editors
            .iter()
            .position(|t| t.path.as_deref() == Some(path))
        {
            self.active_editor = Some(i);
            self.caret_to_line(line);
            return;
        }
        if self.loading_files.iter().any(|p| p == path) {
            return;
        }
        let large = std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() > SYNC_OPEN_BYTES);
        if large {
            self.loading_files.push(path.to_path_buf());
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            self.report(format!("Opening {name}…"), false);
            self.effects.push(Command::LoadFile {
                path: path.to_path_buf(),
                line,
            });
            return;
        }
        self.finish_open(path, line, EditorTab::open(path));
    }

    /// A background open (`Command::LoadFile`) finished; returns the
    /// effects to run, like [`AppState::apply`].
    pub fn file_loaded(
        &mut self,
        path: &Path,
        line: Option<usize>,
        result: io::Result<EditorTab>,
    ) -> Vec<Command> {
        let before = self.loading_files.len();
        self.loading_files.retain(|p| p != path);
        // The project was closed while this file loaded: drop the tab.
        if self.loading_files.len() == before {
            return std::mem::take(&mut self.effects);
        }
        if result.is_ok() {
            self.report("", false);
        }
        self.finish_open(path, line, result);
        self.request_servers_for_tabs();
        std::mem::take(&mut self.effects)
    }

    fn finish_open(&mut self, path: &Path, line: Option<usize>, result: io::Result<EditorTab>) {
        match result {
            Ok(tab) => {
                self.open_tab(tab);
                self.selected_node = self.tree.reveal(path).or(self.selected_node);
                self.caret_to_line(line);
            }
            Err(e) => self.report(format!("Cannot open {}: {e}", path.display()), true),
        }
    }

    fn caret_to_line(&mut self, line: Option<usize>) {
        if let (Some(line), Some(tab)) = (line, self.active_tab_mut()) {
            let idx = tab.buffer.char_idx(LineCol { line, col: 0 });
            tab.buffer.set_cursor(idx, false);
            tab.buffer.move_line_start(false);
        }
    }

    pub(crate) fn save_tab(&mut self, i: usize) -> bool {
        let ed = &self.config.editor;
        let (trim, newline) = (ed.trim_trailing_whitespace, ed.ensure_final_newline);
        let Some(tab) = self.editors.get_mut(i) else {
            return false;
        };
        // Two trailing spaces are a line break in Markdown: never strip them there.
        let trim = trim && tab.language != Language::Markdown;
        if (trim || newline) && tab.buffer.tidy_for_save(trim, newline) {
            tab.sync_syntax();
        }
        let title = tab.title.clone();
        match tab.save() {
            Ok(()) => {
                self.report(format!("Saved {title}"), false);
                true
            }
            Err(e) => {
                self.report(format!("Cannot save {title}: {e}"), true);
                false
            }
        }
    }

    fn save_all(&mut self) -> bool {
        let mut ok = true;
        let mut saved = 0;
        for i in 0..self.editors.len() {
            if self.editors[i].buffer.is_dirty() {
                ok &= self.save_tab(i);
                saved += 1;
            }
        }
        if ok && saved > 1 {
            self.report(format!("Saved {saved} files"), false);
        }
        ok
    }

    /// Apply a command. Returns the effects that need the app layer
    /// (processes, clipboard, files outside the project, window management).
    pub fn apply(&mut self, cmd: Command) -> Vec<Command> {
        if let Some(effect) = self.apply_inner(cmd) {
            self.effects.push(effect);
        }
        if let Some(tab) = self.active_tab_mut() {
            tab.sync_syntax();
        }
        self.request_servers_for_tabs();
        std::mem::take(&mut self.effects)
    }

    /// Ask the app layer to start the server for `lang`'s family, once per
    /// project (a missing server is reported once, not on every file).
    fn request_server(&mut self, lang: Language) {
        let family = lang.server_family();
        let Some(root) = self.project.root.clone() else {
            return;
        };
        if crate::server_registry::ordered(family, None).is_empty()
            || self.servers.contains_key(&family)
        {
            return;
        }
        if crate::plugins::lsp_plugin(family).is_some_and(|p| !self.config.plugins.is_enabled(p.id))
        {
            return;
        }
        self.servers.insert(
            family,
            ServerInfo {
                name: String::new(),
                phase: ServerPhase::Starting,
                caps: Default::default(),
            },
        );
        self.effects.push(Command::StartLanguageServer {
            language: family,
            root,
        });
    }

    /// Files opened from the project start their language's server.
    fn request_servers_for_tabs(&mut self) {
        let Some(root) = self.project.root.as_deref() else {
            return;
        };
        let wanted: Vec<Language> = self
            .editors
            .iter()
            .filter(|t| t.path.as_deref().is_some_and(|p| p.starts_with(root)))
            .map(|t| t.language.server_family())
            .filter(|l| !self.servers.contains_key(l))
            .collect();
        for lang in wanted {
            self.request_server(lang);
        }
    }

    /// Status-bar text: busy servers first, then problems, else all ready.
    fn refresh_lsp_status(&mut self) {
        let mut busy = None;
        let mut other = None;
        for (lang, info) in &self.servers {
            match &info.phase {
                ServerPhase::Starting => busy = busy.or(Some(info.summary(*lang))),
                ServerPhase::Running(p) if !p.is_empty() => {
                    busy = busy.or(Some(info.summary(*lang)))
                }
                ServerPhase::Running(_) => {}
                ServerPhase::Missing(_) | ServerPhase::Stopped(_) => {
                    other = other.or(Some(info.summary(*lang)))
                }
            }
        }
        self.lsp_status = busy.or(other).unwrap_or_else(|| {
            let names: Vec<&str> = self
                .servers
                .values()
                .filter(|i| !i.name.is_empty())
                .map(|i| i.name.as_str())
                .collect();
            if names.is_empty() {
                String::new()
            } else {
                format!("{}: ready", names.join(", "))
            }
        });
    }

    /// Search Everywhere candidates from the project index and settings
    /// (the UI adds its menu actions).
    pub fn search_candidates(&self) -> Vec<Candidate> {
        let root = &self.index.root;
        let mut out = Vec::new();
        for file in &self.index.symbols {
            let shown = file.path.display().to_string();
            for sym in &file.symbols {
                let (category, badge, label) = match sym.kind {
                    SymbolKind::Class => (Category::Classes, 'C', sym.name.clone()),
                    SymbolKind::Function => (Category::Symbols, 'f', sym.name.clone()),
                };
                let kind = if sym.kind == SymbolKind::Class {
                    "Class"
                } else {
                    "Function"
                };
                let detail = match &sym.container {
                    Some(c) => format!("{kind} · {c} · {shown}:{}", sym.line + 1),
                    None => format!("{kind} · {shown}:{}", sym.line + 1),
                };
                out.push(Candidate {
                    category,
                    badge,
                    label,
                    detail,
                    target: Target::Location {
                        path: root.join(&file.path),
                        line: sym.line,
                    },
                });
            }
        }
        for rel in &self.index.files {
            let name = rel
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let dir = rel
                .parent()
                .map(|p| p.display().to_string())
                .filter(|d| !d.is_empty())
                .unwrap_or_else(|| "project root".into());
            out.push(Candidate {
                category: Category::Files,
                badge: 'F',
                label: name,
                detail: format!("File · {dir}"),
                target: Target::File(root.join(rel)),
            });
        }
        for d in settings_reg::DEFS {
            let crumb = d.page.breadcrumb();
            let trail = if crumb.is_empty() {
                d.page.title().to_owned()
            } else {
                format!("{crumb} › {}", d.page.title())
            };
            out.push(Candidate {
                category: Category::Settings,
                badge: 'P',
                label: d.label.to_owned(),
                detail: format!("Settings · {trail}"),
                target: Target::Settings(d.page),
            });
        }
        for page in SettingsPage::ALL {
            out.push(Candidate {
                category: Category::Settings,
                badge: 'P',
                label: format!("Preferences › {}", page.title()),
                detail: "Settings".into(),
                target: Target::Settings(page),
            });
        }
        out
    }

    pub(crate) fn apply_inner(&mut self, cmd: Command) -> Option<Command> {
        match cmd {
            Command::OpenProjectDialog => self.open_dialog = Some(BrowsePurpose::OpenProject),
            Command::BrowseFolder(p) => self.open_dialog = Some(p),
            Command::CloseOpenDialog => self.open_dialog = None,
            Command::OpenProject(path) => {
                if let Err(e) = self.open_project(&path) {
                    self.report(format!("Cannot open {}: {e}", path.display()), true);
                }
            }
            Command::OpenFile(path) => self.open_file(&path),
            Command::OpenFileAt { path, line } => self.open_file_at(&path, Some(line)),
            Command::ShowSettingsPage(page) => {
                self.show_window(WindowId::Settings);
                self.settings.page = page;
            }
            Command::SelectSettingsPage(page) => self.settings.page = page,
            Command::SetSetting { id, value } => {
                if let Some(draft) = &mut self.settings.draft {
                    draft.set(id, value);
                }
            }
            Command::SetPreferredServer { language, exe } => {
                if let Some(draft) = &mut self.settings.draft {
                    let key = language.server_family().display_name().to_owned();
                    match exe {
                        Some(e) => draft.lsp.preferred.insert(key, e),
                        None => draft.lsp.preferred.remove(&key),
                    };
                }
            }
            Command::SaveFileTemplate { old_name, template } => {
                if let Some(draft) = &mut self.settings.draft {
                    crate::file_templates::upsert(&mut draft.file_templates, &old_name, template);
                }
            }
            Command::RemoveFileTemplate(name) => {
                if let Some(draft) = &mut self.settings.draft {
                    crate::file_templates::remove(&mut draft.file_templates, &name);
                }
            }
            Command::NewFromTemplate(name) => self.new_from_template(&name),
            Command::ScanAppearance => {
                if self.settings.scanning_appearance {
                    return None;
                }
                self.settings.scanning_appearance = true;
                return Some(Command::ScanAppearance);
            }
            Command::AppearanceScanned(scan) => {
                self.settings.scanning_appearance = false;
                self.settings.appearance = Some(scan);
            }
            Command::SaveThemeFile(_) => return Some(cmd),
            Command::ThemeFileSaved(result) => {
                self.settings.theme_note = Some(match result {
                    Ok(m) => (m, true),
                    Err(e) => (e, false),
                });
                self.settings.scanning_appearance = true;
                return Some(Command::ScanAppearance);
            }
            Command::SetKeybinding { action, chord } => {
                if let Some(draft) = &mut self.settings.draft {
                    match chord {
                        Some(c) => draft.keymap.overrides.insert(action, c),
                        None => draft.keymap.overrides.remove(&action),
                    };
                }
            }
            Command::ResetKeymap => {
                if let Some(draft) = &mut self.settings.draft {
                    draft.keymap.overrides.clear();
                }
            }
            Command::ReformatFile => return self.reformat_file(),
            Command::RunFormatter { .. } => return Some(cmd),
            Command::Formatted {
                tab,
                version,
                tool,
                result,
            } => {
                let name = crate::dev_tools::find(tool).map_or(tool, |t| t.name);
                match result {
                    Ok(text) => match self.editors.get_mut(tab) {
                        Some(t) if t.buffer.version() == version => {
                            let before = t.buffer.version();
                            t.buffer.replace_all(&text);
                            let changed = t.buffer.version() != before;
                            t.sync_syntax();
                            let msg = if changed {
                                format!("Reformatted with {name} (Ctrl+Z undoes it)")
                            } else {
                                format!("Already formatted ({name})")
                            };
                            self.report(msg, false);
                        }
                        _ => self.report("File changed while formatting; try again", true),
                    },
                    Err(e) => self.report(e, true),
                }
            }
            Command::LintProject => self.run_dev_tool(crate::dev_tools::ToolKind::Linter),
            Command::TestProject => self.run_dev_tool(crate::dev_tools::ToolKind::TestRunner),
            Command::AutoSave => {
                for i in 0..self.editors.len() {
                    let t = &self.editors[i];
                    if t.path.is_some() && t.buffer.is_dirty() {
                        self.save_tab(i);
                    }
                }
            }
            Command::ApplySettings | Command::SettingsOk => {
                if let Some(draft) = &self.settings.draft
                    && *draft != self.config
                {
                    if draft.lsp != self.config.lsp {
                        // Restart servers so the new choice is used.
                        self.servers.clear();
                        self.effects.push(Command::StopLanguageServer);
                    }
                    self.config = draft.clone();
                    self.effects.push(Command::SaveConfig);
                }
                if cmd == Command::SettingsOk {
                    self.close_window(WindowId::Settings);
                }
            }
            Command::IndexReady(index) => {
                if Some(&index.root) == self.project.root.as_ref() {
                    let truncated = index.truncated;
                    self.index = *index;
                    self.indexing = false;
                    let msg = if truncated {
                        "Indexing finished (file limit reached)"
                    } else {
                        "Indexing finished"
                    };
                    self.report(msg, false);
                }
            }
            Command::Save => {
                let saved = self.active_editor.is_some_and(|i| {
                    let dirty = self.editors[i].buffer.is_dirty();
                    self.save_tab(i) && dirty
                });
                self.refresh_vcs();
                if saved {
                    self.rerun_on_save();
                }
            }
            Command::SaveAll => {
                let dirty = self.editors.iter().any(|t| t.buffer.is_dirty());
                if self.save_all() && dirty {
                    self.rerun_on_save();
                }
                self.refresh_vcs();
            }
            Command::Quit => {
                if self.has_unsaved() {
                    self.pending_quit = true;
                } else {
                    return Some(Command::ForceQuit);
                }
            }
            Command::ConfirmQuit { save } => {
                self.pending_quit = false;
                if !save || self.save_all() {
                    return Some(Command::ForceQuit);
                }
            }
            Command::ConfirmCloseTab { save } => {
                if let Some(i) = self.pending_close.take()
                    && (!save || self.save_tab(i))
                {
                    self.close_tab(i);
                }
            }
            Command::CancelPendingClose => {
                self.pending_close = None;
                self.pending_quit = false;
            }
            Command::ActivateTab(i) if i < self.editors.len() => self.active_editor = Some(i),
            Command::ActivateTab(_) => {}
            Command::CloseTab(i) => self.request_close(i),
            Command::CloseActiveTab => {
                if let Some(i) = self.active_editor {
                    self.request_close(i);
                }
            }
            Command::NextTab | Command::PrevTab => {
                let n = self.editors.len();
                if let (Some(i), true) = (self.active_editor, n > 0) {
                    let step = if cmd == Command::NextTab { 1 } else { n - 1 };
                    self.active_editor = Some((i + step) % n);
                }
            }
            Command::Edit(action) => self.edit(action),
            Command::Copy | Command::Cut => {
                let cut = cmd == Command::Cut;
                if let Some(tab) = self.active_tab_mut()
                    && let Some(text) = tab.buffer.selected_text()
                {
                    if cut {
                        tab.buffer.delete_selection();
                    }
                    self.clipboard_out = Some(text);
                }
            }
            Command::Paste(text) => self.edit(EditorAction::Insert(text)),
            Command::ToggleNode(id) => {
                self.tree.toggle(id);
                self.apply_vcs_badges();
            }
            Command::SelectNode(id) => self.selected_node = Some(id),
            Command::Files(action) => return self.file_action(action),
            Command::FilePromptInput(v) => {
                if let Some(p) = &mut self.file_prompt {
                    p.value = v;
                    p.error = None;
                }
            }
            Command::FilePromptConfirm => self.confirm_file_prompt(),
            Command::FilePromptCancel => self.file_prompt = None,
            Command::ConfirmDelete(yes) => {
                if let Some(path) = self.pending_delete.take()
                    && yes
                {
                    self.delete_path(&path);
                }
            }
            Command::LiveEdit(file) => return self.live_edit(file),
            Command::LiveStatus(url) => {
                if let Some(u) = &url {
                    self.report(
                        format!("Live Edit at {u}: the browser follows your edits, no save needed"),
                        false,
                    );
                }
                self.live_url = url;
            }
            Command::TreeChangedOnDisk => {
                self.reload_tree();
                self.refresh_vcs();
            }
            Command::Vcs(a) => self.vcs_action(a),
            Command::Insight(a) => self.insight_action(a),
            Command::Bookmark(a) => self.bookmark_action(a),
            Command::NewScratch(i) => self.new_scratch(i),
            Command::Db(a) => self.db_action(a),
            Command::Gradle(a) => self.gradle_action(a),
            Command::Profiler(a) => self.profiler_action(a),
            Command::Plugin(a) => self.plugin_action(a),
            Command::Website(a) => self.website_action(a),
            Command::Find(a) => self.find_action(a),
            Command::Lines(op) => self.line_op(op),
            Command::Maven(a) => self.maven_action(a),
            Command::PluginsScanned(found) => self.plugins_scanned(found),
            Command::PluginsUsed(used) => self.plugins_used(used),
            Command::Debug(a) => self.debug_action(a),
            Command::DebugPrepared(r) => self.debug_prepared(r),
            Command::Dap(ev) => self.dap_event(ev),
            Command::ProfilerTick(t) => {
                if self.profile.recording {
                    self.profile.add(*t);
                }
            }
            Command::GradleTasksLoaded(r) => self.gradle_tasks_loaded(r),
            Command::DbLoaded { target, schema } => self.db_loaded(target, *schema),
            Command::DbRan { target, result } => self.db_ran(target, *result),
            Command::StructureView(a) => match a {
                crate::command::StructureViewAction::SetFilter(f) => self.structure_view.filter = f,
                crate::command::StructureViewAction::ToggleSort => {
                    self.structure_view.sort_alpha = !self.structure_view.sort_alpha
                }
                crate::command::StructureViewAction::ToggleFields => {
                    self.structure_view.hide_fields = !self.structure_view.hide_fields
                }
                crate::command::StructureViewAction::Jump(line) => {
                    if let Some(tab) = self.active_tab_mut() {
                        let line = line.min(tab.buffer.len_lines().saturating_sub(1));
                        let idx = tab.buffer.char_idx(LineCol { line, col: 0 });
                        tab.buffer.set_cursor(idx, false);
                    }
                }
            },
            Command::InsightResult { seq, result } => self.insight_result(seq, result),
            Command::RenameSymbolInput(v) => self.rename_input(v),
            Command::FileEditsWritten(result) => self.rename_written(result),
            Command::Diff(a) => self.diff_action(a),
            Command::CompareWithHead => {
                self.diff_active_tab();
            }
            Command::VcsLoaded(r) => self.vcs_loaded(*r),
            Command::VcsCommitted(r) => self.vcs_committed(r),
            Command::GitFinished { title, ok, output } => self.git_finished(title, ok, output),
            Command::OpenNode(id) => {
                self.selected_node = Some(id);
                let node = self.tree.node(id);
                match (node.kind, node.path.clone()) {
                    // Opened here: the app layer has no handler for
                    // OpenFile, so returning it as an effect lost it.
                    (NodeKind::File, Some(path)) => self.open_file(&path),
                    (NodeKind::File, None) => {}
                    _ => self.tree.toggle(id),
                }
            }
            Command::ShowWindow(w) if !w.in_edition() => {}
            Command::ShowWindow(w) => {
                self.show_window(w);
                if w == WindowId::Terminal && self.terminals.sessions.is_empty() {
                    self.new_terminal(None, None);
                }
                if w == WindowId::Plugins && self.plugins.detected.is_none() {
                    self.scan_plugins();
                }
            }
            Command::ToggleWindow(w) => {
                if self.is_window_open(w) {
                    self.close_window(w);
                } else {
                    return self.apply_inner(Command::ShowWindow(w));
                }
            }
            Command::CloseWindow(w) => self.close_window(w),
            Command::HideActiveToolWindows => {
                if self.search_open {
                    self.search_open = false;
                } else if self.dialog.is_some() {
                    self.dialog = None;
                } else {
                    self.layout.left = None;
                    self.layout.bottom = None;
                    self.layout.right = None;
                }
            }
            Command::ToggleMaximizeBottom => {
                if self.layout.bottom.is_some() {
                    self.layout.bottom_maximized = !self.layout.bottom_maximized;
                }
            }
            Command::Run => self.start_run(),
            Command::Build(action) => self.build_project(action, true),
            Command::RunCurrentFile => self.run_current_file(),
            Command::Stop => {
                if self.run.status == RunStatus::Running {
                    return Some(Command::StopRun);
                }
            }
            Command::RunOutput(lines) => {
                for (stream, text) in lines {
                    self.run.output(stream, &text, true);
                }
            }
            Command::RunPartial(stream, text) => self.run.output(stream, &text, false),
            Command::CheckForUpdates { manual } => return self.check_for_updates(manual),
            Command::UpdateChecked { manual, result } => self.update_checked(manual, *result),
            Command::Update(a) => return self.update_action(a),
            Command::UpdateProgress(line) => {
                if matches!(
                    self.update.phase,
                    crate::update_state::UpdatePhase::Installing(_)
                ) {
                    self.update.phase = crate::update_state::UpdatePhase::Installing(line);
                }
            }
            Command::UpdateInstalled(result) => self.update_finished(result),
            Command::RunInput(text) => {
                if self.run.status != RunStatus::Running || !self.run.accepts_input {
                    self.report("The program is not reading input", true);
                    return None;
                }
                let mut bytes = Vec::new();
                for line in text.split('\n') {
                    let line = line.trim_end_matches('\r');
                    self.run.typed(line);
                    bytes.extend(run::input_bytes(line, self.run.terminal));
                }
                return Some(Command::WriteRunInput {
                    bytes,
                    close: false,
                });
            }
            Command::RunInputEof => {
                if self.run.status != RunStatus::Running || !self.run.accepts_input {
                    return None;
                }
                self.run.accepts_input = false;
                self.run
                    .push_line(ConsoleLine::new(ConsoleKind::Dim, "^D (end of input)"));
                let bytes = if self.run.terminal {
                    run::terminal_eof().to_vec()
                } else {
                    Vec::new()
                };
                return Some(Command::WriteRunInput {
                    bytes,
                    close: !self.run.terminal,
                });
            }
            Command::RunNotStarted(why) => {
                self.run.pending_restart = false;
                self.run.accepts_input = false;
                self.run
                    .push_line(ConsoleLine::new(ConsoleKind::Error, why.clone()));
                let program = why
                    .strip_prefix("Cannot start ")
                    .and_then(|r| r.split(':').next())
                    .unwrap_or("");
                if why.contains("No such file") || why.contains("not found") {
                    self.run.push_line(ConsoleLine::new(
                        ConsoleKind::Dim,
                        format!(
                            "`{program}` was not found on PATH or in the toolchain folders (~/.cargo/bin, ~/.rustup/toolchains, ~/go/bin, …)."
                        ),
                    ));
                }
                self.run.status = RunStatus::Finished {
                    secs: 0.0,
                    success: false,
                };
                self.run.queue.clear();
                self.report(why, true);
            }
            Command::RunFinished {
                code,
                millis,
                stopped,
            } => {
                self.run.accepts_input = false;
                if std::mem::take(&mut self.run.pending_restart) {
                    self.run.status = RunStatus::Idle;
                    self.start_run();
                    return None;
                }
                let secs = millis as f32 / 1000.0;
                let success = code == Some(0) && !stopped;
                let (kind, text) = match (stopped, code) {
                    (true, _) => (ConsoleKind::Warning, "Process stopped".to_owned()),
                    (false, Some(c)) => (
                        if c == 0 {
                            ConsoleKind::Dim
                        } else {
                            ConsoleKind::Error
                        },
                        format!("Process finished with exit code {c}"),
                    ),
                    (false, None) => (ConsoleKind::Error, "Process terminated by a signal".into()),
                };
                self.run
                    .push_line(ConsoleLine::new(ConsoleKind::Normal, ""));
                self.run.push_line(ConsoleLine::new(kind, text));
                self.run.status = RunStatus::Finished { secs, success };
                self.continue_queue(success, stopped);
            }
            Command::NewTerminal(shell) => self.new_terminal(shell.as_deref(), None),
            Command::SelectTerminal(i) => {
                if i < self.terminals.sessions.len() {
                    self.terminals.active = i;
                }
            }
            Command::CloseTerminal(id) => {
                if let Some(i) = self.terminals.sessions.iter().position(|t| t.id == id) {
                    let s = self.terminals.sessions.remove(i);
                    let n = self.terminals.sessions.len();
                    if self.terminals.active >= n {
                        self.terminals.active = n.saturating_sub(1);
                    }
                    if s.exited.is_none() {
                        return Some(Command::CloseTerminal(id));
                    }
                }
            }
            Command::TerminalOutput { id, bytes } => {
                if let Some(t) = self.terminals.get_mut(id) {
                    t.screen.feed(&bytes);
                    let reply = t.screen.take_responses();
                    if !reply.is_empty() {
                        return Some(Command::TerminalInput { id, bytes: reply });
                    }
                }
            }
            Command::TerminalResize { id, cols, rows } => {
                if let Some(t) = self.terminals.get_mut(id) {
                    t.screen.resize(cols.into(), rows.into());
                    if t.exited.is_none() {
                        return Some(Command::TerminalResize { id, cols, rows });
                    }
                }
            }
            Command::TerminalExited { id, message } => {
                if let Some(t) = self.terminals.get_mut(id) {
                    t.exited = Some(message);
                }
            }
            Command::Diagnostics { path, items } => {
                if items.is_empty() {
                    self.problems.by_file.remove(&path);
                } else {
                    self.problems.by_file.insert(path, items);
                }
            }
            Command::LspStatus(s) => self.lsp_status = s,
            Command::ServerState {
                language,
                name,
                phase,
            } => {
                let info = self.servers.entry(language).or_insert(ServerInfo {
                    name: String::new(),
                    phase: ServerPhase::Starting,
                    caps: Default::default(),
                });
                if !name.is_empty() {
                    info.name = name;
                }
                info.phase = phase;
                self.refresh_lsp_status();
            }
            Command::ServerCaps { language, caps } => {
                if let Some(info) = self.servers.get_mut(&language) {
                    info.caps = caps;
                }
            }
            Command::SetProblemsScope(scope) => self.problems.scope = scope,
            Command::JumpToDiagnostic {
                path,
                line,
                col,
                unit,
            } => {
                self.open_file(&path);
                if let Some(tab) = self.active_tab_mut()
                    && tab.path.as_deref() == Some(path.as_path())
                {
                    let text = tab
                        .buffer
                        .line_content(line.min(tab.buffer.len_lines() - 1))
                        .to_string();
                    let col = crate::lsp::char_col(&text, col, unit);
                    let idx = tab.buffer.char_idx(LineCol { line, col });
                    tab.buffer.set_cursor(idx, false);
                }
            }
            Command::ToggleProblemsSeverity(sev) => {
                if !self.problems.hidden.remove(&sev) {
                    self.problems.hidden.insert(sev);
                }
            }
            Command::ToggleMinimap => {
                self.config.editor.show_minimap = !self.config.editor.show_minimap;
                self.effects.push(Command::SaveConfig);
            }
            Command::NewProject => self.show_window(WindowId::NewProject),
            Command::CloseProject => self.close_project(),
            Command::SetWelcomeFilter(f) => self.welcome_ui.filter = f,
            Command::RemoveRecent(path) => {
                self.config.recent_projects.retain(|r| r.path != path);
                self.welcome_ui.refresh(&self.config.recent_projects);
                self.effects.push(Command::SaveConfig);
            }
            Command::Wizard(action) => return self.wizard(action),
            Command::CreateProgress(text) => {
                if let Some(w) = &mut self.wizard {
                    for p in &mut w.progress {
                        p.state = ProgressState::Done;
                    }
                    w.progress.push(Progress {
                        text,
                        state: ProgressState::Running,
                    });
                }
            }
            Command::CreateFinished(result) => self.create_finished(result),
            Command::SelectRunConfig(i) => {
                if let Some(c) = self.run.configs.get(i) {
                    self.run.selected = i;
                    self.run.config_name = c.name.clone();
                    if self.run.stored {
                        let _ = self.save_run_file();
                    }
                }
            }
            Command::RunConfigs(action) => self.run_configs(action),
            Command::Structure(action) => self.structure_action(action),
            Command::SdksProbed(sdks) => {
                self.structure.sdks = Some(sdks);
                self.structure.probing = false;
            }
            Command::ToolchainProgress(line) => {
                let log = &mut self.structure.install_log;
                if log.len() >= 40 {
                    log.remove(0);
                }
                log.push(line);
            }
            Command::ToolchainInstalled(result) => {
                self.structure.installing = None;
                self.structure.install_result = Some(match result {
                    Ok(m) => (m, true),
                    Err(e) => (e, false),
                });
                self.structure.sdks = None;
                self.probe_sdks();
                // Plugins that a toolchain provides change state too.
                self.scan_plugins();
            }
            // The app layer turns these into viewport commands.
            Command::ForceQuit
            | Command::PasteFromClipboard
            | Command::SaveConfig
            | Command::IndexProject(_)
            | Command::TerminalInput { .. }
            | Command::StartRun(_)
            | Command::StopRun
            | Command::WriteRunInput { .. }
            | Command::FetchUpdate { .. }
            | Command::InstallUpdate(_)
            | Command::RestartApp
            | Command::SpawnTerminal { .. }
            | Command::StartLanguageServer { .. }
            | Command::StopLanguageServer
            | Command::CreateProject(_)
            | Command::OpenInNewWindow(_)
            | Command::ProbeSdks
            | Command::InstallToolchain { .. }
            | Command::OpenExternally(_)
            | Command::StartLive { .. }
            | Command::StopLive
            | Command::VcsRefresh(_)
            | Command::DbLoad(_)
            | Command::GradleLoadTasks(_)
            | Command::ProfilerAttach
            | Command::ScanPlugins
            | Command::DebugStart { .. }
            | Command::DapRequest(_)
            | Command::ProfilerDetach
            | Command::DbRun { .. }
            | Command::LspInsight { .. }
            | Command::WriteFileEdits(_)
            | Command::VcsCommit { .. }
            | Command::LoadFile { .. }
            | Command::RunGit(_) => return Some(cmd),
        }
        None
    }

    fn edit(&mut self, action: EditorAction) {
        let hook = action.clone();
        let before = self
            .active_tab()
            .map(|t| (t.buffer.len_lines(), t.buffer.cursor_line_col().line));
        self.edit_buffer(action);
        if let (Some((lines, line)), Some(t)) = (before, self.active_tab()) {
            let delta = t.buffer.len_lines() as isize - lines as isize;
            let at = line.min(t.buffer.cursor_line_col().line);
            self.shift_bookmarks(at, delta);
        }
        self.insight_after_edit(&hook);
    }

    fn edit_buffer(&mut self, action: EditorAction) {
        if action == EditorAction::Indent {
            let unit = self.config.editor.indent_unit();
            if let Some(tab) = self.active_tab_mut() {
                tab.buffer.insert_at_cursor(&unit);
            }
            return;
        }
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        let lang = tab.language;
        let b = &mut tab.buffer;
        const PAGE: isize = 30;
        match action {
            EditorAction::Insert(text) => b.insert_at_cursor(&text),
            EditorAction::Newline => b.insert_newline(),
            EditorAction::Backspace => b.backspace(),
            EditorAction::Delete => b.delete_forward(),
            EditorAction::Left { extend, word } => {
                if word {
                    b.move_word(false, extend)
                } else {
                    b.move_left(extend)
                }
            }
            EditorAction::Right { extend, word } => {
                if word {
                    b.move_word(true, extend)
                } else {
                    b.move_right(extend)
                }
            }
            EditorAction::Up { extend } => b.move_vertical(-1, extend),
            EditorAction::Down { extend } => b.move_vertical(1, extend),
            EditorAction::PageUp { extend } => b.move_vertical(-PAGE, extend),
            EditorAction::PageDown { extend } => b.move_vertical(PAGE, extend),
            EditorAction::Home { extend } => b.move_line_start(extend),
            EditorAction::End { extend } => b.move_line_end(extend),
            EditorAction::SelectAll => b.select_all(),
            EditorAction::Indent => unreachable!("handled above"),
            EditorAction::SetCursor { char_idx, extend } => b.set_cursor(char_idx, extend),
            EditorAction::SelectWord { char_idx } => b.select_word_at(char_idx),
            EditorAction::Undo => {
                b.undo();
            }
            EditorAction::Redo => {
                b.redo();
            }
            EditorAction::ToggleLineComment => match (lang.line_comment(), lang.block_comment()) {
                (Some(prefix), _) => b.toggle_line_comment(prefix),
                (None, Some((open, close))) => b.toggle_wrapped_lines(open, close),
                (None, None) => {}
            },
            EditorAction::ToggleBlockComment => match (lang.block_comment(), lang.line_comment()) {
                (Some((open, close)), _) => b.toggle_block_comment(open, close),
                (None, Some(prefix)) => b.toggle_line_comment(prefix),
                (None, None) => {}
            },
        }
    }

    pub(crate) fn save_all_pub(&mut self) -> bool {
        self.save_all()
    }

    pub(crate) fn start_run_pub(&mut self) {
        self.start_run();
    }

    /// Build › Re-run on save: after a save, run the last run
    /// configuration again — only once something has been run in this
    /// session, and never interrupting a run that may not be restarted.
    /// Build › Build on save: otherwise, build the project.
    fn rerun_on_save(&mut self) {
        if self.project.root.is_none() {
            return;
        }
        if self.config.build.rerun_on_save {
            let restartable = self
                .run
                .configs
                .get(self.run.selected)
                .or(self.run.configs.first())
                .is_some_and(|c| c.restart_if_running);
            match self.run.status {
                RunStatus::Idle => {}
                RunStatus::Running if !restartable => {}
                _ => {
                    self.start_run();
                    return;
                }
            }
        }
        if self.config.build.build_on_save
            && self.run.status != RunStatus::Running
            && self.run.queue.is_empty()
        {
            self.build_project(crate::build::BuildAction::Build, false);
        }
    }

    /// Values for `$FILE$` and the other file macros: the active editor's
    /// file.
    pub fn launch_macros(&self) -> run::Macros {
        run::Macros::with_file(
            self.active_editor
                .and_then(|i| self.editors.get(i))
                .and_then(|t| t.path.clone()),
        )
    }

    /// Build › Build / Rebuild / Clean Project, in the Run console.
    fn build_project(&mut self, action: crate::build::BuildAction, show_run: bool) {
        let Some(root) = self.project.root.clone() else {
            self.report("Open a project to build it", true);
            return;
        };
        if self.run.status == RunStatus::Running {
            self.report(
                "A process is already running; stop it first (Ctrl+F2)",
                true,
            );
            return;
        }
        let steps = match crate::build::steps(&root, action, &self.config) {
            Ok(s) => s,
            Err(e) => {
                self.report(format!("{}: {e}", action.title()), true);
                return;
            }
        };
        if !self.save_all() {
            return;
        }
        self.run_queue(
            steps
                .into_iter()
                .map(|launch| Queued::Launch {
                    name: launch.name.clone(),
                    launch,
                    show_run,
                })
                .collect(),
        );
    }

    /// The before-launch steps of `cfg`, ready to queue.
    pub(crate) fn before_launch_steps(
        &self,
        root: &Path,
        cfg: &RunConfig,
    ) -> Result<Vec<Queued>, String> {
        let macros = self.launch_macros();
        let mut out = Vec::with_capacity(cfg.before_launch.len());
        let queued = |launch: run::Launch| Queued::Launch {
            name: launch.name.clone(),
            launch,
            show_run: cfg.activate_tool_window,
        };
        for step in &cfg.before_launch {
            match step {
                run::BeforeLaunch::Build => {
                    let steps =
                        crate::build::steps(root, crate::build::BuildAction::Build, &self.config)
                            .map_err(|e| format!("Before launch: {e}"))?;
                    out.extend(steps.into_iter().map(queued));
                }
                run::BeforeLaunch::RunConfig(name) => {
                    let other = self
                        .run
                        .configs
                        .iter()
                        .find(|c| c.name == *name)
                        .ok_or_else(|| format!("Before launch: no configuration named “{name}”"))?;
                    let launch = other
                        .launch_with(root, &self.config, &macros)
                        .map_err(|e| format!("Before launch “{name}”: {e}"))?;
                    out.push(queued(launch));
                }
                run::BeforeLaunch::Command(cmd) => {
                    let mut shell = RunConfig::new(cmd.clone(), run::RunKind::Shell);
                    shell.command = cmd.clone();
                    shell.emulate_terminal = false;
                    let launch = shell
                        .launch_with(root, &self.config, &macros)
                        .map_err(|e| format!("Before launch: {e}"))?;
                    out.push(queued(launch));
                }
            }
        }
        Ok(out)
    }

    /// Run `steps` one after another in a fresh Run console.
    pub(crate) fn run_queue(&mut self, steps: Vec<Queued>) {
        if self.run.status == RunStatus::Running {
            self.report(
                "A process is already running; stop it first (Ctrl+F2)",
                true,
            );
            return;
        }
        self.run.queue = steps.into();
        self.run.console.clear();
        self.next_queued();
    }

    fn next_queued(&mut self) {
        match self.run.queue.pop_front() {
            Some(Queued::Launch {
                name,
                launch,
                show_run,
            }) => self.launch_step(&name, launch, show_run),
            Some(Queued::Debug) => self.start_debug_now(),
            None => {}
        }
    }

    /// A step ended: start the next one, or drop the rest after a failure.
    fn continue_queue(&mut self, success: bool, stopped: bool) {
        if self.run.queue.is_empty() {
            return;
        }
        if success {
            self.run
                .push_line(ConsoleLine::new(ConsoleKind::Normal, ""));
            self.next_queued();
            return;
        }
        let left = self.run.queue.len();
        self.run.queue.clear();
        let why = if stopped { "stopped" } else { "failed" };
        self.report(
            format!(
                "{} {why}; {left} remaining step{} skipped",
                self.run.config_name,
                if left == 1 { "" } else { "s" }
            ),
            true,
        );
    }

    fn start_run(&mut self) {
        let Some(root) = self.project.root.clone() else {
            self.report("Open a project to run it", true);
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
                "Nothing to run: add a configuration in Run › Edit Configurations…",
                true,
            );
            return;
        };
        if self.run.status == RunStatus::Running {
            if cfg.restart_if_running {
                self.run.pending_restart = true;
                self.effects.push(Command::StopRun);
            } else {
                self.report(
                    "A process is already running; stop it first (Ctrl+F2)",
                    true,
                );
            }
            return;
        }
        let launch = match cfg.launch_with(&root, &self.config, &self.launch_macros()) {
            Ok(l) => l,
            Err(e) => {
                self.report(format!("Cannot run {}: {e}", cfg.name), true);
                return;
            }
        };
        let mut steps = match self.before_launch_steps(&root, &cfg) {
            Ok(s) => s,
            Err(e) => {
                self.report(format!("Cannot run {}: {e}", cfg.name), true);
                return;
            }
        };
        if cfg.save_before_launch && !self.save_all() {
            return;
        }
        if steps.is_empty() {
            self.launch_adhoc(&cfg.name, launch, cfg.activate_tool_window);
            return;
        }
        steps.push(Queued::Launch {
            name: cfg.name.clone(),
            launch,
            show_run: cfg.activate_tool_window,
        });
        self.run_queue(steps);
    }

    /// Run › Run Current File: save, then run the active file by its `#!`
    /// line or extension. Works without a project.
    /// Code › Reformat File: the first installed formatter for the active
    /// editor's language (effect: the app runs it off the UI thread).
    fn reformat_file(&mut self) -> Option<Command> {
        let i = self.active_editor?;
        let tab = &self.editors[i];
        let lang = tab.language.display_name();
        let mut known = crate::dev_tools::formatters_for(lang).peekable();
        if known.peek().is_none() {
            self.report(format!("No formatter is known for {lang}"), true);
            return None;
        }
        let Some(tool) = known.find(|t| crate::dev_tools::installed(t).is_some()) else {
            let names: Vec<_> = crate::dev_tools::formatters_for(lang)
                .map(|t| t.name)
                .collect();
            self.report(
                format!(
                    "No {lang} formatter installed ({}); install one in Plugins › Formatters",
                    names.join(", ")
                ),
                true,
            );
            return None;
        };
        let file_name = tab
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| tab.title.clone());
        let dir = tab
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf)
            .or_else(|| self.project.root.clone());
        Some(Command::RunFormatter {
            tab: i,
            version: tab.buffer.version(),
            tool: tool.id,
            text: tab.buffer.rope().to_string(),
            file_name,
            dir,
        })
    }

    /// Code › Lint Project / Run › Test Project.
    fn run_dev_tool(&mut self, kind: crate::dev_tools::ToolKind) {
        let Some(root) = self.project.root.clone() else {
            self.report("Open a project first", true);
            return;
        };
        let Some((tool, program, args)) = crate::dev_tools::first_runner(kind) else {
            let what = match kind {
                crate::dev_tools::ToolKind::Linter => "linter (Plugins › Linters)",
                _ => "test runner (Plugins › Testing)",
            };
            self.report(format!("No {what} is installed for this edition"), true);
            return;
        };
        if !self.save_all() {
            return;
        }
        let launch = run::Launch {
            name: tool.name.to_owned(),
            program: program.to_owned(),
            args,
            cwd: root,
            env: Vec::new(),
            // Linters and test runners: separate stderr, still interactive.
            input: run::RunInput::Pipes,
        };
        self.launch_adhoc(tool.name, launch, true);
    }

    fn run_current_file(&mut self) {
        let Some(tab) = self.active_tab() else {
            self.report("Open a file to run it", true);
            return;
        };
        let Some(path) = tab.path.clone() else {
            self.report("Save the file first, then run it", true);
            return;
        };
        let first_line = tab.buffer.line_content(0).to_string();
        if !self.save_all() {
            return;
        }
        match run::file_launch(&path, &first_line) {
            Ok(launch) => {
                let name = launch.name.clone();
                self.launch_adhoc(&name, launch, true);
            }
            Err(e) => self.report(e, true),
        }
    }

    /// Start a process through the Run pipeline (console, Stop, exit code).
    pub(crate) fn launch_adhoc(&mut self, name: &str, launch: run::Launch, show_run: bool) {
        if self.run.status == RunStatus::Running {
            self.report(
                "A process is already running; stop it first (Ctrl+F2)",
                true,
            );
            return;
        }
        self.run.queue.clear();
        self.run.console.clear();
        self.launch_step(name, launch, show_run);
    }

    /// Start one process in the Run console, keeping what it shows.
    fn launch_step(&mut self, name: &str, launch: run::Launch, show_run: bool) {
        self.run.config_name = name.to_owned();
        self.run.reset_io(&launch.input);
        self.run.push_line(ConsoleLine::new(
            ConsoleKind::Dim,
            format!("$ {}", launch.command_line()),
        ));
        self.run.status = RunStatus::Running;
        if show_run {
            self.layout.bottom = Some(WindowId::Run);
        }
        self.effects.push(Command::StartRun(launch));
    }

    fn save_run_file(&mut self) -> bool {
        let Some(root) = self.project.root.clone() else {
            return false;
        };
        let file = run::RunFile {
            selected: self.run.config_name.clone(),
            configs: self.run.configs.clone(),
        };
        match run::save(&root, &file) {
            Ok(()) => {
                self.run.stored = true;
                true
            }
            Err(e) => {
                self.report(format!("Cannot save run configurations: {e}"), true);
                false
            }
        }
    }

    fn run_configs(&mut self, action: RunConfigAction) {
        let Some(d) = &mut self.run_dialog else {
            return;
        };
        let n = d.configs.len();
        match action {
            RunConfigAction::Select(i) if i < n => d.selected = i,
            RunConfigAction::Select(_) => {}
            RunConfigAction::Add(kind) => {
                let base = match kind {
                    run::RunKind::Shell => "Command".to_owned(),
                    k => k.title().to_owned(),
                };
                let name = (1..)
                    .map(|i| {
                        if i == 1 {
                            base.clone()
                        } else {
                            format!("{base} {i}")
                        }
                    })
                    .find(|n| !d.configs.iter().any(|c| &c.name == n))
                    .unwrap_or(base);
                d.configs.push(RunConfig::new(name, kind));
                d.selected = d.configs.len() - 1;
            }
            RunConfigAction::Duplicate => {
                if let Some(c) = d.current().cloned() {
                    let mut copy = c;
                    copy.name = format!("{} (copy)", copy.name);
                    d.configs.insert(d.selected + 1, copy);
                    d.selected += 1;
                }
            }
            RunConfigAction::Remove => {
                if d.selected < n {
                    d.configs.remove(d.selected);
                    d.selected = d.selected.min(d.configs.len().saturating_sub(1));
                }
            }
            // The list is grouped by kind, so moves swap within the group.
            RunConfigAction::MoveUp | RunConfigAction::MoveDown => {
                let Some(kind) = d.current().map(|c| c.kind) else {
                    return;
                };
                let sel = d.selected;
                let other = if action == RunConfigAction::MoveUp {
                    (0..sel).rev().find(|&j| d.configs[j].kind == kind)
                } else {
                    (sel + 1..n).find(|&j| d.configs[j].kind == kind)
                };
                if let Some(j) = other {
                    d.configs.swap(sel, j);
                    d.selected = j;
                }
            }
            RunConfigAction::Update(cfg) => {
                if let Some(c) = d.configs.get_mut(d.selected) {
                    *c = cfg;
                }
            }
            RunConfigAction::Apply | RunConfigAction::Ok => {
                if let Some(bad) = d
                    .configs
                    .iter()
                    .find_map(|c| c.validate().map(|e| format!("{}: {e}", c.name)))
                {
                    self.report(bad, true);
                    return;
                }
                let d = d.clone();
                self.run.configs = d.configs;
                self.run.selected = d.selected.min(self.run.configs.len().saturating_sub(1));
                self.run.config_name = self
                    .run
                    .configs
                    .get(self.run.selected)
                    .map(|c| c.name.clone())
                    .unwrap_or_else(|| self.project.name.clone());
                if self.save_run_file() {
                    self.report("Run configurations saved", false);
                    if action == RunConfigAction::Ok {
                        self.close_window(WindowId::RunConfigurations);
                    }
                }
            }
        }
    }

    fn wizard(&mut self, action: WizardAction) -> Option<Command> {
        let w = self.wizard.as_mut()?;
        if w.creating {
            return None;
        }
        let spec = &mut w.spec;
        match action {
            WizardAction::Next => {
                if w.can_advance() {
                    w.step = match w.step {
                        new_project::WizardStep::Template => new_project::WizardStep::Details,
                        _ => new_project::WizardStep::Review,
                    };
                }
            }
            WizardAction::Back => {
                w.progress.clear();
                w.step = match w.step {
                    new_project::WizardStep::Review => new_project::WizardStep::Details,
                    _ => new_project::WizardStep::Template,
                };
            }
            WizardAction::SelectTemplate(t) => w.select_template(t),
            WizardAction::SetFilter(f) => w.filter = f,
            WizardAction::SetLanguage(l) => w.set_language(l),
            WizardAction::SetName(n) => spec.set_name(n),
            WizardAction::SetGroup(g) => spec.group = g,
            WizardAction::SetLocation(l) => spec.location = crate::project::expand_tilde(&l),
            WizardAction::SetParent(p) => {
                spec.location = p.join(spec.name.trim());
                w.parent = p;
            }
            WizardAction::SetBuild(i) => spec.build = i,
            WizardAction::SetJdk(v) => spec.jdk = v,
            WizardAction::SetKotlin(v) => spec.kotlin = v,
            WizardAction::ToggleSampleTests => spec.sample_tests = !spec.sample_tests,
            WizardAction::ToggleGit => spec.git_init = !spec.git_init,
            WizardAction::SelectNewProject => w.select_new_project(),
            WizardAction::PickLanguage(l) => w.pick_language(l),
            WizardAction::SetEmptyLanguage(l) => {
                spec.language = l.and_then(new_project::language_named);
            }
            WizardAction::ToggleAdvanced => w.advanced = !w.advanced,
            WizardAction::SetNewWindow(on) => w.new_window = on,
            WizardAction::Create => {
                if let Err((_, e)) = spec.validate() {
                    w.progress = vec![Progress {
                        text: e,
                        state: ProgressState::Failed,
                    }];
                    return None;
                }
                w.creating = true;
                w.total_steps = new_project::step_count(spec);
                w.progress.clear();
                return Some(Command::CreateProject(spec.clone()));
            }
        }
        None
    }

    fn create_finished(&mut self, result: Result<PathBuf, String>) {
        let Some(w) = &mut self.wizard else {
            return;
        };
        w.creating = false;
        match result {
            Ok(dir) => {
                let main = w.spec.main_file();
                new_project::remember(&mut self.config.new_project, w);
                let new_window = w.new_window && self.project.root.is_some();
                self.effects.push(Command::SaveConfig);
                self.wizard = None;
                if self.dialog == Some(WindowId::NewProject) {
                    self.dialog = None;
                }
                if new_window {
                    let target = main.map_or_else(|| dir.clone(), |rel| dir.join(rel));
                    self.effects.push(Command::OpenInNewWindow(target));
                    self.report(
                        format!(
                            "Created {} (opening in a new window)",
                            crate::project::tilde(&dir)
                        ),
                        false,
                    );
                    return;
                }
                match self.open_project(&dir) {
                    Ok(()) => {
                        if let Some(rel) = main {
                            self.open_file(&dir.join(rel));
                        }
                        self.report(format!("Created {}", crate::project::tilde(&dir)), false);
                    }
                    Err(e) => self.report(format!("Cannot open {}: {e}", dir.display()), true),
                }
            }
            Err(e) => {
                if let Some(last) = w.progress.last_mut() {
                    last.state = ProgressState::Failed;
                }
                w.progress.push(Progress {
                    text: e,
                    state: ProgressState::Failed,
                });
            }
        }
    }

    fn structure_action(&mut self, action: StructureAction) {
        match action {
            StructureAction::Page(p) => self.structure.page = p,
            StructureAction::SetName(n) => self.structure.name = n,
            StructureAction::SetLevel(l) => self.structure.level = l,
            StructureAction::SetShellPath(on) => self.structure.shell_path = on,
            StructureAction::EnsureSdks => self.probe_sdks(),
            StructureAction::Install(tool) => {
                if self.structure.installing.is_none() {
                    self.structure.installing = Some(tool);
                    self.structure.install_log.clear();
                    self.structure.install_result = None;
                    self.effects.push(Command::InstallToolchain {
                        tool,
                        shell_path: self.structure.shell_path,
                    });
                }
            }
            StructureAction::Refresh => {
                self.load_structure();
                self.structure.sdks = None;
                self.probe_sdks();
            }
            StructureAction::OpenBuildFile => {
                if let Some(file) = self
                    .structure
                    .model
                    .as_ref()
                    .and_then(|m| m.build_file.clone())
                {
                    self.close_window(WindowId::ProjectStructure);
                    self.open_file(&file);
                }
            }
            StructureAction::Apply => {
                let msg = self.apply_structure();
                self.structure.message = Some(match msg {
                    Ok(m) => (m, false),
                    Err(e) => (e, true),
                });
            }
        }
    }

    fn apply_structure(&mut self) -> Result<String, String> {
        let model = self.structure.model.clone().ok_or("No project")?;
        let name = self.structure.name.trim().to_owned();
        if name.is_empty() {
            return Err("Project name must not be empty".into());
        }
        let edits = structure::apply_edits(&model, &name, self.structure.level.trim())?;
        if edits.is_empty() {
            return Ok("Nothing to change".into());
        }
        for (path, _) in &edits {
            if self
                .editors
                .iter()
                .any(|t| t.path.as_deref() == Some(path) && t.buffer.is_dirty())
            {
                return Err(format!(
                    "{} has unsaved changes in the editor; save it first",
                    path.file_name().unwrap_or_default().to_string_lossy()
                ));
            }
        }
        let mut written = Vec::new();
        for (path, text) in &edits {
            let tmp = path.with_extension("daedalus-tmp");
            std::fs::write(&tmp, text)
                .and_then(|_| std::fs::rename(&tmp, path))
                .map_err(|e| format!("Cannot write {}: {e}", path.display()))?;
            // Reload a clean open tab so it shows the new text.
            if let Some(i) = self
                .editors
                .iter()
                .position(|t| t.path.as_deref() == Some(path))
                && let Ok(tab) = EditorTab::open(path)
            {
                self.editors[i] = tab;
            }
            written.push(
                path.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            );
        }
        self.load_structure();
        if !self.run.stored
            && let Some(root) = &self.project.root
        {
            self.run.configs = run::detect(root);
        }
        Ok(format!("Updated {}", written.join(", ")))
    }

    fn load_structure(&mut self) {
        let Some(root) = &self.project.root else {
            self.structure.model = None;
            return;
        };
        let m = structure::inspect(root);
        self.structure.name = m.name.clone();
        self.structure.level = m.language_level.clone();
        self.structure.model = Some(m);
    }

    fn probe_sdks(&mut self) {
        if self.structure.sdks.is_none() && !self.structure.probing {
            self.structure.probing = true;
            self.effects.push(Command::ProbeSdks);
        }
    }

    /// Where the wizard puts new projects: next to the last project, else ~.
    pub(crate) fn default_project_parent(&self) -> PathBuf {
        self.config
            .recent_projects
            .iter()
            .filter_map(|r| r.path.parent())
            .find(|p| p.is_dir())
            .map(Path::to_path_buf)
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("."))
    }

    pub(crate) fn new_terminal_pub(&mut self, cwd: Option<PathBuf>) {
        self.new_terminal(None, cwd);
    }

    /// Stop every language server and start the enabled ones again.
    pub(crate) fn restart_servers(&mut self) {
        self.effects.push(Command::StopLanguageServer);
        self.servers.clear();
        if let Some(root) = self.project.root.clone() {
            for lang in project_languages(&root) {
                self.request_server(lang);
            }
        }
        self.request_servers_for_tabs();
        self.refresh_lsp_status();
    }

    fn new_terminal(&mut self, shell: Option<&str>, cwd: Option<PathBuf>) {
        let shell = resolve_shell(shell, &self.config.tools.shell);
        let short = Path::new(&shell)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| shell.clone());
        let place = match (&cwd, self.project.root.as_deref()) {
            (Some(dir), Some(root)) if dir != root => dir
                .strip_prefix(root)
                .map(|r| format!("{}/{}", self.project.name, r.display()))
                .unwrap_or_else(|_| crate::project::tilde(dir)),
            (Some(dir), None) => crate::project::tilde(dir),
            _ if self.project.name.is_empty() => "~".to_owned(),
            _ => self.project.name.clone(),
        };
        let id = self.terminals.next_id;
        self.terminals.next_id += 1;
        let (cols, rows) = (120, 30);
        self.terminals.sessions.push(TerminalSession {
            id,
            title: format!("{short}: {place}"),
            screen: Screen::new(cols, rows),
            exited: None,
        });
        self.terminals.active = self.terminals.sessions.len() - 1;
        self.layout.bottom = Some(WindowId::Terminal);
        let cwd = cwd
            .or_else(|| self.project.root.clone())
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("."));
        self.effects.push(Command::SpawnTerminal {
            id,
            shell,
            cwd,
            cols: cols as u16,
            rows: rows as u16,
        });
    }

    fn request_close(&mut self, i: usize) {
        match self.editors.get(i) {
            Some(t) if t.buffer.is_dirty() => self.pending_close = Some(i),
            Some(_) => self.close_tab(i),
            None => {}
        }
    }

    fn close_tab(&mut self, i: usize) {
        if i >= self.editors.len() {
            return;
        }
        if let Some(p) = self.pending_close {
            self.pending_close = match p.cmp(&i) {
                std::cmp::Ordering::Equal => None,
                std::cmp::Ordering::Greater => Some(p - 1),
                std::cmp::Ordering::Less => Some(p),
            };
        }
        self.editors.remove(i);
        self.active_editor = match self.active_editor {
            _ if self.editors.is_empty() => None,
            Some(a) if a > i || a >= self.editors.len() => Some(a.saturating_sub(1)),
            a => a,
        };
    }

    pub(crate) fn show_window(&mut self, w: WindowId) {
        if w.placement() == Placement::Dialog && self.dialog == Some(w) {
            return;
        }
        match w {
            WindowId::Settings => self.settings.draft = Some(self.config.clone()),
            WindowId::Welcome => self.welcome_ui.refresh(&self.config.recent_projects),
            WindowId::NewProject => {
                self.wizard = Some(WizardState::with_prefs(
                    self.default_project_parent(),
                    &self.config.new_project,
                ));
            }
            WindowId::RunConfigurations => {
                self.run_dialog = Some(RunDialog {
                    configs: self.run.configs.clone(),
                    selected: self.run.selected,
                });
            }
            WindowId::ProjectStructure => {
                self.load_structure();
                self.structure.message = None;
                self.probe_sdks();
            }
            // Diff opens on the active file; nothing to show: stay closed.
            WindowId::Diff if self.diff.is_none() => {
                if !self.diff_active_tab() {
                    return;
                }
            }
            WindowId::VersionControl => self.refresh_vcs(),
            WindowId::Database => self.refresh_databases(),
            WindowId::Gradle => {
                let first = self.gradle.groups.is_none();
                self.refresh_gradle(first);
            }
            WindowId::Maven => self.refresh_maven(),
            WindowId::Website => self.refresh_website(),
            _ => {}
        }
        match w.placement() {
            Placement::Screen => self.welcome = true,
            Placement::Dialog => self.dialog = Some(w),
            Placement::Overlay => self.search_open = true,
            Placement::Left => self.layout.left = Some(w),
            Placement::Bottom => self.layout.bottom = Some(w),
            Placement::Right => self.layout.right = Some(w),
        }
    }

    fn close_window(&mut self, w: WindowId) {
        if !self.is_window_open(w) {
            return;
        }
        match w {
            WindowId::Settings => self.settings.draft = None,
            // The wizard stays up while files are being written.
            WindowId::NewProject if self.wizard.as_ref().is_some_and(|w| w.creating) => return,
            WindowId::NewProject => self.wizard = None,
            WindowId::RunConfigurations => self.run_dialog = None,
            WindowId::Diff => self.diff = None,
            // Without a project there is nothing behind the Welcome screen.
            WindowId::Welcome if self.project.name.is_empty() => return,
            _ => {}
        }
        match w.placement() {
            Placement::Screen => self.welcome = false,
            Placement::Dialog => self.dialog = None,
            Placement::Overlay => self.search_open = false,
            Placement::Left => self.layout.left = None,
            Placement::Bottom => {
                self.layout.bottom = None;
                self.layout.bottom_maximized = false;
            }
            Placement::Right => self.layout.right = None,
        }
    }
}

use crate::vcs::read_git_branch;

// ---- Project tree file actions --------------------------------------------------

impl AppState {
    /// The selected node's path and whether it is a folder; the project root
    /// when nothing (or a synthetic group) is selected.
    fn file_target(&self) -> Option<(PathBuf, bool)> {
        let from_selection = self.selected_node.and_then(|id| {
            let n = self.tree.nodes.get(id)?;
            Some((n.path.clone()?, n.kind != NodeKind::File))
        });
        from_selection.or_else(|| self.project.root.clone().map(|r| (r, true)))
    }

    /// File › New › a template from Settings › File and Code Templates.
    fn new_from_template(&mut self, name: &str) {
        let Some(t) = crate::file_templates::find(&self.config.file_templates, name) else {
            self.report(
                format!(
                    "No file template \"{name}\" in {}",
                    crate::edition::PRODUCT_NAME
                ),
                true,
            );
            return;
        };
        let Some((path, is_dir)) = self.file_target() else {
            return;
        };
        let folder = if is_dir {
            path
        } else {
            match path.parent() {
                Some(p) => p.to_path_buf(),
                None => return,
            }
        };
        self.file_prompt = Some(FilePrompt {
            kind: FilePromptKind::NewFile,
            new_kind: None,
            template: Some(t.name),
            template_ext: Some(t.extension),
            target: folder,
            value: String::new(),
            error: None,
        });
    }

    fn file_action(&mut self, action: FileAction) -> Option<Command> {
        let (path, is_dir) = self.file_target()?;
        let folder = if is_dir {
            path.clone()
        } else {
            path.parent()?.to_path_buf()
        };
        let is_root = self.project.root.as_deref() == Some(path.as_path());
        match action {
            FileAction::NewOfKind(k) if !crate::edition::allows(k.language()) => self.report(
                format!(
                    "{} is not part of {}",
                    k.label(),
                    crate::edition::PRODUCT_NAME
                ),
                true,
            ),
            FileAction::NewFile | FileAction::NewDirectory | FileAction::NewOfKind(_) => {
                self.file_prompt = Some(FilePrompt {
                    kind: if action == FileAction::NewDirectory {
                        FilePromptKind::NewDirectory
                    } else {
                        FilePromptKind::NewFile
                    },
                    new_kind: match action {
                        FileAction::NewOfKind(k) => Some(k),
                        _ => None,
                    },
                    template: None,
                    template_ext: None,
                    target: folder,
                    value: String::new(),
                    error: None,
                });
            }
            FileAction::Rename if is_root => {
                self.report("The project folder cannot be renamed from here", true)
            }
            FileAction::Rename => {
                self.file_prompt = Some(FilePrompt {
                    kind: FilePromptKind::Rename,
                    new_kind: None,
                    template: None,
                    template_ext: None,
                    value: path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    target: path,
                    error: None,
                });
            }
            FileAction::Delete if is_root => {
                self.report("The project folder cannot be deleted from here", true)
            }
            FileAction::Delete => self.pending_delete = Some(path),
            FileAction::CopyPath => {
                self.clipboard_out = Some(path.display().to_string());
                self.report(format!("Copied {}", path.display()), false);
            }
            FileAction::CopyRelativePath => {
                let rel = self
                    .project
                    .root
                    .as_deref()
                    .and_then(|r| path.strip_prefix(r).ok())
                    .map(|r| r.display().to_string())
                    .unwrap_or_else(|| path.display().to_string());
                self.report(format!("Copied {rel}"), false);
                self.clipboard_out = Some(rel);
            }
            FileAction::RevealInFiles => return Some(Command::OpenExternally(folder)),
            FileAction::OpenInTerminal => self.new_terminal(None, Some(folder)),
            FileAction::Cut | FileAction::Copy if is_root => {
                self.report("The project folder cannot be cut or copied", true)
            }
            FileAction::Cut | FileAction::Copy => {
                let cut = action == FileAction::Cut;
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                self.report(
                    format!("{} {name}", if cut { "Cut" } else { "Copied" }),
                    false,
                );
                self.file_clipboard = Some(FileClipboard {
                    paths: vec![path],
                    cut,
                });
            }
            FileAction::Paste => self.paste_files(&folder),
            FileAction::Reload => {
                self.reload_tree();
                self.report("Reloaded from disk", false);
            }
        }
        None
    }

    fn confirm_file_prompt(&mut self) {
        let Some(prompt) = self.file_prompt.clone() else {
            return;
        };
        if prompt.problem().is_some() {
            return;
        }
        let name = prompt.value.trim().to_owned();
        let result = match prompt.kind {
            FilePromptKind::NewFile => {
                let name = prompt.file_name();
                let path = prompt.target.join(&name);
                let template = prompt
                    .template
                    .as_deref()
                    .or(prompt.new_kind.map(|k| k.label()))
                    .and_then(|n| crate::file_templates::find(&self.config.file_templates, n));
                let contents = match template {
                    Some(t) => crate::file_templates::render(
                        &t.body,
                        &crate::file_templates::Vars::for_file(&path, self.project.root.as_deref()),
                    ),
                    None => file_ops::template_for(&path, prompt.new_kind),
                };
                file_ops::create_file(&prompt.target, &name, &contents)
            }
            FilePromptKind::NewDirectory => file_ops::create_dir(&prompt.target, &name),
            FilePromptKind::Rename => file_ops::rename(&prompt.target, &name),
        };
        let path = match result {
            Ok(p) => p,
            Err(e) => {
                let msg = if name.is_empty() {
                    "Enter a name".to_owned()
                } else {
                    e.to_string()
                };
                if let Some(p) = &mut self.file_prompt {
                    p.error = Some(msg);
                }
                return;
            }
        };
        self.file_prompt = None;
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        match prompt.kind {
            FilePromptKind::Rename => self.renamed(&prompt.target, &path),
            FilePromptKind::NewFile => {
                self.reload_tree();
                self.open_file(&path);
                self.report(format!("Created {name}"), false);
            }
            FilePromptKind::NewDirectory => {
                self.reload_tree();
                self.selected_node = self.tree.reveal(&path).or(self.selected_node);
                self.report(format!("Created {name}"), false);
            }
        }
        self.reindex();
    }

    fn paste_files(&mut self, folder: &Path) {
        let Some(clip) = self.file_clipboard.clone() else {
            self.report("Nothing to paste: cut or copy a file first", true);
            return;
        };
        let mut last = None;
        for src in &clip.paths {
            let result = if clip.cut {
                file_ops::move_into(src, folder)
            } else {
                file_ops::copy_into(src, folder)
            };
            match result {
                Ok(to) => {
                    if clip.cut {
                        self.renamed(src, &to);
                    }
                    last = Some(to);
                }
                Err(e) => {
                    let name = src.file_name().unwrap_or_default().to_string_lossy();
                    self.report(format!("Cannot paste {name}: {e}"), true);
                    return;
                }
            }
        }
        // A cut is used up by its paste; a copy can be pasted again.
        if clip.cut {
            self.file_clipboard = None;
        }
        self.reload_tree();
        if let Some(to) = last {
            self.selected_node = self.tree.reveal(&to).or(self.selected_node);
            let name = to.file_name().unwrap_or_default().to_string_lossy();
            self.report(
                format!("{} {name}", if clip.cut { "Moved" } else { "Pasted" }),
                false,
            );
        }
        self.reindex();
    }

    /// Follow a rename in open tabs, diagnostics and the tree.
    fn renamed(&mut self, from: &Path, to: &Path) {
        for tab in &mut self.editors {
            let Some(new) = tab
                .path
                .as_deref()
                .and_then(|p| file_ops::rebase(p, from, to))
            else {
                continue;
            };
            tab.title = new
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let lang = Language::from_path(&new);
            if lang != tab.language && lang != Language::PlainText {
                tab.language = lang;
                tab.syntax = Syntax::new(lang, &mut tab.buffer);
                tab.lexer = Lexer::new(lang, &tab.buffer);
            }
            tab.path = Some(new);
        }
        self.problems
            .by_file
            .retain(|p, _| file_ops::rebase(p, from, to).is_none());
        // Point the old nodes at their new paths so the rescan keeps the
        // renamed folder (and its sub-folders) expanded.
        for node in &mut self.tree.nodes {
            if let Some(new) = node
                .path
                .as_deref()
                .and_then(|p| file_ops::rebase(p, from, to))
            {
                node.path = Some(new);
            }
        }
        self.reload_tree();
        self.selected_node = self.tree.reveal(to).or(self.selected_node);
        let name = to.file_name().unwrap_or_default().to_string_lossy();
        self.report(format!("Renamed to {name}"), false);
    }

    fn delete_path(&mut self, path: &Path) {
        if let Err(e) = file_ops::delete(path) {
            self.report(format!("Cannot delete {}: {e}", path.display()), true);
            return;
        }
        // Tabs of deleted files close (the user confirmed, unsaved or not).
        while let Some(i) = self
            .editors
            .iter()
            .position(|t| t.path.as_deref().is_some_and(|p| p.starts_with(path)))
        {
            self.close_tab(i);
        }
        self.problems.by_file.retain(|p, _| !p.starts_with(path));
        self.reload_tree();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        self.report(format!("Deleted {name}"), false);
        self.reindex();
    }

    /// Re-read the tree, keeping expansion and the selected path.
    pub(crate) fn reload_tree_pub(&mut self) {
        self.reload_tree();
    }

    pub(crate) fn close_tab_pub(&mut self, i: usize) {
        self.close_tab(i);
    }

    fn reload_tree(&mut self) {
        if self.project.root.is_none() {
            return;
        }
        let selected = self
            .selected_node
            .and_then(|id| self.tree.nodes.get(id))
            .and_then(|n| n.path.clone());
        match self.tree.rescan() {
            Ok(t) => {
                self.tree = t;
                self.selected_node = selected.and_then(|p| self.tree.find_path(&p));
                self.apply_vcs_badges();
            }
            Err(e) => self.report(format!("Cannot read the project folder: {e}"), true),
        }
    }

    fn reindex(&mut self) {
        if let Some(root) = self.project.root.clone() {
            self.effects.push(Command::IndexProject(root));
        }
    }

    /// Open tabs whose file is in the tree at `id` and has unsaved changes
    /// (shown in the Delete confirmation).
    pub fn dirty_tabs_under(&self, path: &Path) -> usize {
        self.editors
            .iter()
            .filter(|t| {
                t.buffer.is_dirty() && t.path.as_deref().is_some_and(|p| p.starts_with(path))
            })
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_files_open_in_the_background_and_land_on_the_line() {
        let dir = std::env::temp_dir().join(format!("daedalus-bigopen-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("big.txt");
        let line = "x".repeat(99) + "\n";
        std::fs::write(&path, line.repeat((SYNC_OPEN_BYTES as usize / 100) + 10)).unwrap();
        let mut s = AppState::default();
        let open = Command::OpenFileAt {
            path: path.clone(),
            line: 7,
        };
        let effects = s.apply(open.clone());
        let load = Command::LoadFile {
            path: path.clone(),
            line: Some(7),
        };
        assert!(effects.contains(&load), "{effects:?}");
        assert!(s.editors.is_empty());
        // A second request while loading does not start a second read.
        assert!(!s.apply(open).contains(&load));
        s.file_loaded(&path, Some(7), EditorTab::open(&path));
        assert_eq!(s.editors.len(), 1);
        let tab = s.active_tab_mut().unwrap();
        assert_eq!(tab.buffer.cursor_line_col().line, 7);
        // A load that lands after its project closed is dropped.
        s.file_loaded(&path, None, EditorTab::open(&path));
        assert_eq!(s.editors.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg_attr(edition_build, ignore = "tests the all-languages build")]
    fn show_and_toggle_windows_by_placement() {
        let mut s = AppState::default();
        s.apply(Command::ShowWindow(WindowId::Terminal));
        assert_eq!(s.layout.bottom, Some(WindowId::Terminal));
        s.apply(Command::ToggleWindow(WindowId::Terminal));
        assert_eq!(s.layout.bottom, None);
        s.apply(Command::ShowWindow(WindowId::Settings));
        assert_eq!(s.dialog, Some(WindowId::Settings));
        s.apply(Command::HideActiveToolWindows);
        assert_eq!(s.dialog, None);
        s.apply(Command::ToggleWindow(WindowId::SearchEverywhere));
        assert!(s.search_open);
        // Closing a window that is not open leaves the slot alone.
        s.apply(Command::ShowWindow(WindowId::Gradle));
        s.apply(Command::CloseWindow(WindowId::Database));
        assert_eq!(s.layout.right, Some(WindowId::Gradle));
    }

    #[test]
    fn effects_are_returned_to_the_app() {
        let mut s = AppState::default();
        assert_eq!(s.apply(Command::Quit), vec![Command::ForceQuit]);
        // No project open: Run reports instead of starting anything.
        assert!(s.apply(Command::Run).is_empty());
        assert!(s.status.error);
        assert_eq!(s.apply(Command::ToggleMinimap), vec![Command::SaveConfig]);
        assert!(s.apply(Command::NextTab).is_empty());
    }

    #[test]
    fn keybindings_edit_the_draft_and_formatter_output_checks_the_version() {
        let mut s = AppState::default();
        s.apply(Command::ShowSettingsPage(SettingsPage::Keymap));
        s.apply(Command::SetKeybinding {
            action: "ReformatFile".into(),
            chord: Some("Ctrl+Shift+F".into()),
        });
        let draft = s.settings.draft.as_ref().unwrap();
        assert_eq!(draft.keymap.overrides["ReformatFile"], "Ctrl+Shift+F");
        s.apply(Command::ResetKeymap);
        assert!(
            s.settings
                .draft
                .as_ref()
                .unwrap()
                .keymap
                .overrides
                .is_empty()
        );

        s.open_tab(EditorTab::new(
            "a.rs",
            None,
            TextBuffer::from_text("fn  x(){}"),
        ));
        let tab = s.active_editor.unwrap();
        let v = s.editors[tab].buffer.version();
        s.apply(Command::Formatted {
            tab,
            version: v + 1,
            tool: "fmt-rustfmt",
            result: Ok("fn x() {}\n".into()),
        });
        assert_eq!(s.editors[tab].buffer.rope().to_string(), "fn  x(){}");
        s.apply(Command::Formatted {
            tab,
            version: v,
            tool: "fmt-rustfmt",
            result: Ok("fn x() {}\n".into()),
        });
        assert_eq!(s.editors[tab].buffer.rope().to_string(), "fn x() {}\n");
        assert!(s.editors[tab].buffer.undo());
        assert_eq!(s.editors[tab].buffer.rope().to_string(), "fn  x(){}");
    }

    #[test]
    fn settings_draft_apply_ok_cancel() {
        use crate::settings::SettingValue;
        let mut s = AppState::default();
        s.apply(Command::ShowSettingsPage(SettingsPage::Editor));
        assert_eq!(s.settings.page, SettingsPage::Editor);
        s.apply(Command::SetSetting {
            id: "editor.tab_size",
            value: SettingValue::Int(2),
        });
        // Not applied until Apply / OK.
        assert_eq!(s.config.editor.tab_size, 4);
        assert_eq!(s.apply(Command::ApplySettings), vec![Command::SaveConfig]);
        assert_eq!(s.config.editor.tab_size, 2);
        assert_eq!(s.dialog, Some(WindowId::Settings));
        // Nothing changed: no save.
        assert!(s.apply(Command::ApplySettings).is_empty());
        // Cancel discards the draft.
        s.apply(Command::SetSetting {
            id: "editor.insert_spaces",
            value: SettingValue::Bool(false),
        });
        s.apply(Command::CloseWindow(WindowId::Settings));
        assert!(s.config.editor.insert_spaces);
        assert!(s.settings.draft.is_none());
        // OK applies and closes.
        s.apply(Command::ShowWindow(WindowId::Settings));
        s.apply(Command::SetSetting {
            id: "editor.insert_spaces",
            value: SettingValue::Bool(false),
        });
        assert_eq!(s.apply(Command::SettingsOk), vec![Command::SaveConfig]);
        assert!(!s.config.editor.insert_spaces);
        assert_eq!(s.dialog, None);
        // Tab now inserts the configured unit.
        s.open_tab(EditorTab::new("a.rs", None, TextBuffer::default()));
        s.apply(Command::Edit(EditorAction::Indent));
        assert_eq!(s.active_tab().unwrap().buffer.rope().to_string(), "\t");
    }

    #[cfg(unix)]
    #[test]
    fn devices_and_folders_never_open_as_files() {
        for p in ["/dev/zero", "/dev/urandom", "/tmp"] {
            let p = Path::new(p);
            if p.exists() {
                assert!(EditorTab::open(p).is_err(), "{}", p.display());
            }
        }
    }

    #[test]
    fn tabs_close_and_cycle() {
        let mut s = AppState::default();
        for name in ["Solver.kt", "Renderer.kt", "build.gradle.kts"] {
            s.open_tab(EditorTab::new(name, None, TextBuffer::default()));
        }
        assert_eq!(s.editors.len(), 3);
        s.apply(Command::ActivateTab(2));
        s.apply(Command::NextTab);
        assert_eq!(s.active_editor, Some(0));
        s.apply(Command::PrevTab);
        assert_eq!(s.active_editor, Some(2));
        s.apply(Command::CloseTab(2));
        assert_eq!(s.active_editor, Some(1));
        s.apply(Command::CloseTab(0));
        assert_eq!(s.active_editor, Some(0));
        assert_eq!(s.editors[0].title, "Renderer.kt");
        s.apply(Command::CloseActiveTab);
        assert_eq!(s.active_editor, None);
    }

    #[test]
    fn edits_and_clipboard_go_through_the_bus() {
        let mut s = AppState::default();
        s.open_tab(EditorTab::new("a.rs", None, TextBuffer::default()));
        s.apply(Command::Edit(EditorAction::Insert("hello".into())));
        s.apply(Command::Edit(EditorAction::SelectAll));
        s.apply(Command::Cut);
        assert_eq!(s.clipboard_out.take().as_deref(), Some("hello"));
        assert_eq!(s.active_tab().unwrap().buffer.len_chars(), 0);
        s.apply(Command::Paste("again".into()));
        assert_eq!(s.active_tab().unwrap().buffer.rope().to_string(), "again");
    }

    #[test]
    fn terminal_sessions_lifecycle() {
        let mut s = AppState::default();
        let fx = s.apply(Command::ShowWindow(WindowId::Terminal));
        assert_eq!(
            s.terminals.sessions.len(),
            1,
            "opening the window starts a shell"
        );
        let id = s.terminals.sessions[0].id;
        assert!(matches!(fx.as_slice(), [Command::SpawnTerminal { id: i, .. }] if *i == id));

        // Output feeds the screen; DSR replies go back to the shell.
        let fx = s.apply(Command::TerminalOutput {
            id,
            bytes: b"$ ls\r\n\x1b[6n".to_vec(),
        });
        assert_eq!(s.terminals.sessions[0].screen.screen_text()[0], "$ ls");
        assert_eq!(
            fx,
            vec![Command::TerminalInput {
                id,
                bytes: b"\x1b[2;1R".to_vec()
            }]
        );
        // Resizes apply to the screen and reach the PTY.
        let fx = s.apply(Command::TerminalResize {
            id,
            cols: 40,
            rows: 10,
        });
        assert_eq!(s.terminals.sessions[0].screen.size(), (40, 10));
        assert_eq!(fx.len(), 1);

        s.apply(Command::NewTerminal(Some("bash".into())));
        assert_eq!(s.terminals.active, 1);
        assert!(s.terminals.sessions[1].title.starts_with("bash"));
        // Closing a live shell asks the app to kill it.
        let fx = s.apply(Command::CloseTerminal(id));
        assert_eq!(fx, vec![Command::CloseTerminal(id)]);
        assert_eq!(s.terminals.sessions.len(), 1);
        assert_eq!(s.terminals.active, 0);
        let other = s.terminals.sessions[0].id;
        s.apply(Command::TerminalExited {
            id: other,
            message: "exited".into(),
        });
        assert!(s.apply(Command::CloseTerminal(other)).is_empty());
    }

    #[test]
    fn run_lifecycle() {
        // Shared code, exercised with every language.
        let _langs = crate::edition::all_languages();
        let dir = std::env::temp_dir().join(format!("daedalus-runstate-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"maze\"\n").unwrap();
        let mut s = AppState::default();
        s.apply(Command::OpenProject(dir.clone()));
        assert_eq!(s.run.config_name, "maze");
        let fx = s.apply(Command::Run);
        assert!(matches!(fx.as_slice(), [Command::StartRun(c)] if c.name == "maze"));
        assert_eq!(s.run.status, RunStatus::Running);
        assert_eq!(s.run.console[0].text, "$ cargo run --color never");
        // Second Run while running is refused.
        assert!(s.apply(Command::Run).is_empty());
        s.apply(Command::RunOutput(vec![
            (crate::run::OutputStream::Stderr, "   Compiling maze".into()),
            (crate::run::OutputStream::Stdout, "hello".into()),
        ]));
        assert_eq!(s.run.console[1].kind, ConsoleKind::Dim);
        assert_eq!(s.run.console[2].kind, ConsoleKind::Normal);
        assert_eq!(s.apply(Command::Stop), vec![Command::StopRun]);
        s.apply(Command::RunFinished {
            code: None,
            millis: 500,
            stopped: true,
        });
        assert_eq!(
            s.run.status,
            RunStatus::Finished {
                secs: 0.5,
                success: false
            }
        );
        assert_eq!(s.run.console.last().unwrap().text, "Process stopped");
        assert!(s.apply(Command::Stop).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn run_that_cannot_start_says_so() {
        let mut s = AppState::default();
        s.apply(Command::RunNotStarted(
            "Cannot start cargo: No such file or directory (os error 2)".into(),
        ));
        let text: Vec<&str> = s.run.console.iter().map(|l| l.text.as_str()).collect();
        assert!(
            text.iter().any(|t| t.contains("`cargo` was not found")),
            "{text:?}"
        );
        assert!(!text.iter().any(|t| t.contains("signal")), "{text:?}");
        assert_eq!(
            s.run.status,
            RunStatus::Finished {
                secs: 0.0,
                success: false
            }
        );
        assert!(s.status.error);
    }

    #[test]
    fn rerun_on_save_after_a_run() {
        // Shared code, exercised with every language.
        let _langs = crate::edition::all_languages();
        let dir = std::env::temp_dir().join(format!("daedalus-rerun-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"maze\"\n").unwrap();
        std::fs::write(dir.join("src/main.rs"), "fn main() {}\n").unwrap();
        let mut s = AppState::default();
        s.apply(Command::OpenProject(dir.clone()));
        s.apply(Command::OpenFile(dir.join("src/main.rs")));
        let type_x = |s: &mut AppState| {
            s.apply(Command::Edit(EditorAction::Insert("x".into())));
        };
        let started = |fx: &[Command]| fx.iter().any(|c| matches!(c, Command::StartRun(_)));
        // Nothing has run yet: saving does not start anything.
        type_x(&mut s);
        assert!(!started(&s.apply(Command::Save)));
        assert!(started(&s.apply(Command::Run)));
        // Still running and the config may not restart: leave it alone.
        type_x(&mut s);
        assert!(!started(&s.apply(Command::Save)));
        s.apply(Command::RunFinished {
            code: Some(0),
            millis: 10,
            stopped: false,
        });
        // Saving a clean file does nothing; a real change re-runs.
        assert!(!started(&s.apply(Command::Save)));
        type_x(&mut s);
        assert!(started(&s.apply(Command::Save)));
        // Off in Settings › Compiler: no re-run.
        s.apply(Command::RunFinished {
            code: Some(0),
            millis: 10,
            stopped: false,
        });
        s.config.build.rerun_on_save = false;
        type_x(&mut s);
        assert!(!started(&s.apply(Command::SaveAll)));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn build_queue_runs_steps_in_order_and_stops_at_a_failure() {
        let _langs = crate::edition::all_languages();
        let dir = std::env::temp_dir().join(format!("daedalus-buildq-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"maze\"\n").unwrap();
        let mut s = AppState::default();
        s.apply(Command::OpenProject(dir.clone()));
        let started = |fx: &[Command]| -> Vec<String> {
            fx.iter()
                .filter_map(|c| match c {
                    Command::StartRun(l) => Some(format!("{} {}", l.program, l.args.join(" "))),
                    _ => None,
                })
                .collect()
        };
        let finish = |s: &mut AppState, code: i32| {
            s.apply(Command::RunFinished {
                code: Some(code),
                millis: 5,
                stopped: false,
            })
        };
        use crate::build::BuildAction;

        // Rebuild: clean, then build once clean succeeded.
        assert_eq!(
            started(&s.apply(Command::Build(BuildAction::Rebuild))),
            ["cargo clean"]
        );
        assert_eq!(started(&finish(&mut s, 0)), ["cargo build --color never"]);
        assert!(started(&finish(&mut s, 0)).is_empty());

        // A failing step drops the rest.
        s.apply(Command::Build(BuildAction::Rebuild));
        assert!(started(&finish(&mut s, 1)).is_empty());
        assert!(s.run.queue.is_empty());

        // Before launch: build, a command, then the program, macros expanded.
        let mut app = RunConfig::new("app", run::RunKind::Shell);
        app.command = "echo $PROJECT_NAME$".into();
        app.before_launch = vec![
            run::BeforeLaunch::Build,
            run::BeforeLaunch::Command("true".into()),
        ];
        s.run.configs = vec![app];
        s.run.selected = 0;
        assert_eq!(
            started(&s.apply(Command::Run)),
            ["cargo build --color never"]
        );
        assert_eq!(started(&finish(&mut s, 0)), ["true "]);
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(started(&finish(&mut s, 0)), [format!("echo {name}")]);
        assert_eq!(s.run.config_name, "app");

        // A before-launch step naming a missing configuration stops early.
        s.apply(Command::RunFinished {
            code: Some(0),
            millis: 5,
            stopped: false,
        });
        s.run.configs[0].before_launch = vec![run::BeforeLaunch::RunConfig("nope".into())];
        assert!(started(&s.apply(Command::Run)).is_empty());

        // Stop during a before-launch step cancels the program too.
        s.run.configs[0].before_launch = vec![run::BeforeLaunch::Command("sleep 9".into())];
        assert_eq!(started(&s.apply(Command::Run)), ["sleep 9"]);
        let fx = s.apply(Command::RunFinished {
            code: None,
            millis: 5,
            stopped: true,
        });
        assert!(started(&fx).is_empty() && s.run.queue.is_empty());

        // A step that cannot start (tool missing) cancels the rest as well.
        assert_eq!(started(&s.apply(Command::Run)), ["sleep 9"]);
        let fx = s.apply(Command::RunNotStarted(
            "Cannot start sleep: not found".into(),
        ));
        assert!(started(&fx).is_empty() && s.run.queue.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn shell_resolution_prefers_request_then_config() {
        assert_eq!(resolve_shell(None, "/opt/fish"), "/opt/fish");
        assert!(resolve_shell(Some("sh"), "/opt/fish").ends_with("sh"));
        assert!(!resolve_shell(None, "").is_empty());
    }

    #[test]
    fn problems_scope_filter_and_counts() {
        use crate::lsp::ColumnUnit;
        let d = |path: &str, line, severity| Diagnostic {
            path: path.into(),
            line,
            col: 0,
            end_line: line,
            end_col: 1,
            unit: ColumnUnit::Utf8,
            severity,
            message: format!("{severity:?}"),
            source: None,
            code: None,
        };
        let mut s = AppState::default();
        s.apply(Command::Diagnostics {
            path: "/p/a.rs".into(),
            items: vec![
                d("/p/a.rs", 9, Severity::Warning),
                d("/p/a.rs", 3, Severity::Error),
            ],
        });
        s.apply(Command::Diagnostics {
            path: "/p/b.rs".into(),
            items: vec![d("/p/b.rs", 1, Severity::Info)],
        });
        let a = Path::new("/p/a.rs");
        assert_eq!(s.problems.counts(Some(a)), (1, 1, 0));
        let vis = s.problems.visible(Some(a));
        assert_eq!(vis.len(), 1);
        assert_eq!(vis[0].1[0].severity, Severity::Error, "errors first");
        s.apply(Command::SetProblemsScope(ProblemsScope::Project));
        assert_eq!(s.problems.counts(Some(a)), (1, 1, 1));
        s.apply(Command::ToggleProblemsSeverity(Severity::Warning));
        let n: usize = s.problems.visible(None).iter().map(|(_, v)| v.len()).sum();
        assert_eq!(n, 2);
        // An empty publish clears the file.
        s.apply(Command::Diagnostics {
            path: "/p/b.rs".into(),
            items: vec![],
        });
        assert_eq!(s.problems.by_file.len(), 1);
    }

    #[test]
    fn opening_a_cargo_project_starts_rust_analyzer() {
        // Shared code, exercised with every language.
        let _langs = crate::edition::all_languages();
        let dir = std::env::temp_dir().join(format!("daedalus-lsp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"x\"\n").unwrap();
        let mut s = AppState::default();
        let fx = s.apply(Command::OpenProject(dir.clone()));
        assert!(fx.iter().any(|c| matches!(
            c,
            Command::StartLanguageServer {
                language: Language::Rust,
                ..
            }
        )));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn one_server_per_language_and_missing_reported_once() {
        // Shared code, exercised with every language.
        let _langs = crate::edition::all_languages();
        let dir = m6_dir("servers");
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"x\"\n").unwrap();
        std::fs::write(dir.join("tool.go"), "package main\n").unwrap();
        std::fs::write(dir.join("a.c"), "int a;\n").unwrap();
        std::fs::write(dir.join("b.hpp"), "int b;\n").unwrap();
        std::fs::write(dir.join("run"), "#!/usr/bin/env bash\necho hi\n").unwrap();
        let starts = |fx: &[Command]| -> Vec<Language> {
            fx.iter()
                .filter_map(|c| match c {
                    Command::StartLanguageServer { language, .. } => Some(*language),
                    _ => None,
                })
                .collect()
        };
        let mut s = AppState::default();
        assert_eq!(
            starts(&s.apply(Command::OpenProject(dir.clone()))),
            [Language::Rust]
        );
        assert_eq!(
            starts(&s.apply(Command::OpenFile(dir.join("tool.go")))),
            [Language::Go]
        );
        // C and C++ share clangd: one start between them.
        assert_eq!(
            starts(&s.apply(Command::OpenFile(dir.join("a.c")))),
            [Language::Cpp]
        );
        assert!(starts(&s.apply(Command::OpenFile(dir.join("b.hpp")))).is_empty());
        // Extensionless script detected by its shebang.
        assert_eq!(
            starts(&s.apply(Command::OpenFile(dir.join("run")))),
            [Language::Shell]
        );
        assert_eq!(s.active_tab().unwrap().language, Language::Shell);

        s.apply(Command::ServerState {
            language: Language::Go,
            name: String::new(),
            phase: ServerPhase::Missing("go install gopls".into()),
        });
        s.apply(Command::ServerState {
            language: Language::Rust,
            name: "rust-analyzer".into(),
            phase: ServerPhase::Running("Indexing 3/10".into()),
        });
        assert_eq!(s.lsp_status, "rust-analyzer: Indexing 3/10", "busy first");
        for language in [Language::Rust, Language::Cpp, Language::Shell] {
            s.apply(Command::ServerState {
                language,
                name: String::new(),
                phase: ServerPhase::Running(String::new()),
            });
        }
        assert!(
            s.lsp_status.contains("No Go language server"),
            "{}",
            s.lsp_status
        );
        // Reopening a Go file does not retry the missing server.
        assert!(starts(&s.apply(Command::OpenFile(dir.join("tool.go")))).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn tree_new_rename_delete_follow_tabs() {
        // Shared code, exercised with every language.
        let _langs = crate::edition::all_languages();
        let dir = m6_dir("files");
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"x\"\n").unwrap();
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/main.rs"), "fn main() {}\n").unwrap();
        let mut s = AppState::default();
        s.apply(Command::OpenProject(dir.clone()));
        let root = s.project.root.clone().unwrap();
        let src = s.tree.find_path(&root.join("src")).unwrap();
        s.apply(Command::ToggleNode(src));

        // New File in the selected folder, with nested sub-folders.
        s.apply(Command::SelectNode(src));
        s.apply(Command::Files(FileAction::NewFile));
        let p = s.file_prompt.as_ref().unwrap();
        assert_eq!(p.target, root.join("src"));
        s.apply(Command::FilePromptInput("maze/cell.rs".into()));
        let fx = s.apply(Command::FilePromptConfirm);
        let cell = root.join("src/maze/cell.rs");
        assert!(cell.is_file() && s.file_prompt.is_none());
        assert_eq!(
            s.active_tab().unwrap().path.as_deref(),
            Some(cell.as_path())
        );
        assert!(
            fx.iter().any(|c| matches!(c, Command::IndexProject(_))),
            "reindexes"
        );
        let sel = s.selected_node.unwrap();
        assert_eq!(s.tree.node(sel).path.as_deref(), Some(cell.as_path()));
        // The tree kept src expanded and now shows the new folder.
        assert!(
            s.tree
                .node(s.tree.find_path(&root.join("src")).unwrap())
                .expanded
        );

        // Existing name: live error, nothing created.
        s.apply(Command::Files(FileAction::NewFile));
        s.apply(Command::FilePromptInput("cell.rs".into()));
        assert!(
            s.file_prompt
                .as_ref()
                .unwrap()
                .problem()
                .unwrap()
                .contains("exists")
        );
        s.apply(Command::FilePromptConfirm);
        assert!(s.file_prompt.is_some());
        s.apply(Command::FilePromptCancel);

        // Rename the folder: the open tab follows.
        let maze = s.tree.find_path(&root.join("src/maze")).unwrap();
        s.apply(Command::SelectNode(maze));
        s.apply(Command::Files(FileAction::Rename));
        assert_eq!(s.file_prompt.as_ref().unwrap().value, "maze");
        s.apply(Command::FilePromptInput("grid".into()));
        s.apply(Command::FilePromptConfirm);
        let moved = root.join("src/grid/cell.rs");
        assert!(moved.is_file() && !cell.exists());
        assert_eq!(
            s.active_tab().unwrap().path.as_deref(),
            Some(moved.as_path())
        );
        assert_eq!(s.active_tab().unwrap().title, "cell.rs");

        // Rename a file to another language: highlighting follows.
        let n = s.tree.find_path(&moved).unwrap();
        s.apply(Command::SelectNode(n));
        s.apply(Command::Files(FileAction::Rename));
        s.apply(Command::FilePromptInput("cell.py".into()));
        s.apply(Command::FilePromptConfirm);
        assert_eq!(s.active_tab().unwrap().language, Language::Python);

        // Delete asks first, then closes the tab.
        let grid = s.tree.find_path(&root.join("src/grid")).unwrap();
        s.apply(Command::SelectNode(grid));
        s.apply(Command::Files(FileAction::Delete));
        assert_eq!(
            s.pending_delete.as_deref(),
            Some(root.join("src/grid").as_path())
        );
        s.apply(Command::ConfirmDelete(false));
        assert!(root.join("src/grid").exists(), "Cancel keeps it");
        s.apply(Command::Files(FileAction::Delete));
        s.apply(Command::ConfirmDelete(true));
        assert!(!root.join("src/grid").exists());
        assert!(s.editors.iter().all(|t| t.title != "cell.py"));

        // The project root itself is protected; Copy Path works.
        s.apply(Command::SelectNode(s.tree.roots[0]));
        s.apply(Command::Files(FileAction::Delete));
        assert!(s.pending_delete.is_none() && s.status.error);
        s.apply(Command::SelectNode(
            s.tree.find_path(&root.join("src/main.rs")).unwrap(),
        ));
        s.apply(Command::Files(FileAction::CopyRelativePath));
        assert_eq!(s.clipboard_out.take().as_deref(), Some("src/main.rs"));

        // A file made outside the IDE shows up after the disk-change notice.
        std::fs::write(root.join("src/extern.rs"), "").unwrap();
        s.apply(Command::TreeChangedOnDisk);
        assert!(s.tree.find_path(&root.join("src/extern.rs")).is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn typed_new_cut_copy_paste_and_terminal_here() {
        // Shared code, exercised with every language.
        let _langs = crate::edition::all_languages();
        use crate::file_ops::NewKind;
        let dir = m6_dir("clip");
        std::fs::create_dir_all(dir.join("src/main/kotlin/dev/maze")).unwrap();
        std::fs::create_dir_all(dir.join("docs")).unwrap();
        std::fs::write(dir.join("settings.gradle.kts"), "").unwrap();
        let mut s = AppState::default();
        s.apply(Command::OpenProject(dir.clone()));
        let root = s.project.root.clone().unwrap();
        let pkg = root.join("src/main/kotlin/dev/maze");
        s.tree.reveal(&pkg);
        s.apply(Command::SelectNode(s.tree.find_path(&pkg).unwrap()));

        // New › Kotlin Class: extension and package come for free.
        s.apply(Command::Files(FileAction::NewOfKind(NewKind::KotlinClass)));
        assert_eq!(s.file_prompt.as_ref().unwrap().title(), "Kotlin Class");
        s.apply(Command::FilePromptInput("Cell".into()));
        s.apply(Command::FilePromptConfirm);
        let cell = pkg.join("Cell.kt");
        assert_eq!(
            std::fs::read_to_string(&cell).unwrap(),
            "package dev.maze\n\nclass Cell {\n}\n"
        );

        // Copy + Paste twice into docs: the second gets a _copy name.
        s.apply(Command::SelectNode(s.tree.find_path(&cell).unwrap()));
        s.apply(Command::Files(FileAction::Copy));
        let docs = s.tree.find_path(&root.join("docs")).unwrap();
        s.apply(Command::SelectNode(docs));
        s.apply(Command::Files(FileAction::Paste));
        let docs = s.tree.find_path(&root.join("docs")).unwrap();
        s.apply(Command::SelectNode(docs));
        s.apply(Command::Files(FileAction::Paste));
        assert!(root.join("docs/Cell.kt").is_file() && root.join("docs/Cell_copy.kt").is_file());
        assert!(cell.is_file(), "copy keeps the original");

        // Cut + Paste moves, the open tab follows, and the cut is used up.
        assert_eq!(
            s.active_tab().unwrap().path.as_deref(),
            Some(cell.as_path())
        );
        s.apply(Command::SelectNode(s.tree.find_path(&cell).unwrap()));
        s.apply(Command::Files(FileAction::Cut));
        s.apply(Command::SelectNode(s.tree.roots[0]));
        s.apply(Command::Files(FileAction::Paste));
        let moved = root.join("Cell.kt");
        assert!(moved.is_file() && !cell.exists());
        assert_eq!(
            s.active_tab().unwrap().path.as_deref(),
            Some(moved.as_path())
        );
        assert!(s.file_clipboard.is_none());

        // Open In › Terminal starts a shell in the selected folder.
        s.apply(Command::SelectNode(
            s.tree.find_path(&root.join("docs")).unwrap(),
        ));
        let fx = s.apply(Command::Files(FileAction::OpenInTerminal));
        assert!(fx.iter().any(|c| matches!(
            c,
            Command::SpawnTerminal { cwd, .. } if *cwd == root.join("docs")
        )));
        assert!(
            s.terminals
                .sessions
                .last()
                .unwrap()
                .title
                .ends_with("/docs")
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    fn m6_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("daedalus-m6-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn wizard_steps_create_and_opens_the_new_project() {
        // Shared code, exercised with every language.
        let _langs = crate::edition::all_languages();
        let parent = m6_dir("wizard");
        let mut s = AppState::default();
        s.config.touch_recent(&parent.join("old"), "old", 1);
        std::fs::create_dir_all(parent.join("old")).unwrap();
        s.apply(Command::NewProject);
        assert_eq!(s.dialog, Some(WindowId::NewProject));
        let w = s.wizard.as_ref().unwrap();
        assert_eq!(w.parent, parent, "defaults next to the last project");
        s.apply(Command::Wizard(WizardAction::SelectTemplate(
            new_project::Template::RustCli,
        )));
        s.apply(Command::Wizard(WizardAction::Next));
        s.apply(Command::Wizard(WizardAction::SetName("maze cli".into())));
        s.apply(Command::Wizard(WizardAction::Next));
        assert_eq!(
            s.wizard.as_ref().unwrap().step,
            new_project::WizardStep::Details,
            "invalid name blocks Next"
        );
        s.apply(Command::Wizard(WizardAction::SetName("maze-cli".into())));
        s.apply(Command::Wizard(WizardAction::Next));
        let fx = s.apply(Command::Wizard(WizardAction::Create));
        let Some(Command::CreateProject(spec)) = fx.first().cloned() else {
            panic!("expected CreateProject, got {fx:?}");
        };
        assert!(s.wizard.as_ref().unwrap().creating);
        s.apply(Command::CloseWindow(WindowId::NewProject));
        assert!(s.wizard.is_some(), "cannot dismiss while creating");
        // What the app layer's thread does:
        let mut steps = Vec::new();
        let result = new_project::create(&spec, |t| steps.push(t.to_owned()));
        for t in steps {
            s.apply(Command::CreateProgress(t));
        }
        assert!(s.wizard.as_ref().unwrap().fraction() > 0.5);
        let fx = s.apply(Command::CreateFinished(result));
        assert!(s.wizard.is_none() && s.dialog.is_none());
        assert_eq!(s.project.name, "maze-cli");
        assert_eq!(
            s.active_tab().and_then(|t| t.path.clone()),
            Some(parent.join("maze-cli/src/main.rs"))
        );
        assert_eq!(s.run.configs[0].kind, run::RunKind::Cargo);
        assert!(
            fx.iter()
                .any(|c| matches!(c, Command::StartLanguageServer { .. }))
        );
        let _ = std::fs::remove_dir_all(parent);
    }

    #[test]
    fn run_configurations_dialog_edits_and_persists() {
        // Shared code, exercised with every language.
        let _langs = crate::edition::all_languages();
        let dir = m6_dir("runcfg");
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"maze\"\n").unwrap();
        let mut s = AppState::default();
        s.apply(Command::OpenProject(dir.clone()));
        assert!(!s.run.stored);
        s.apply(Command::ShowWindow(WindowId::RunConfigurations));
        s.apply(Command::RunConfigs(RunConfigAction::Add(
            run::RunKind::Shell,
        )));
        let mut c = s.run_dialog.as_ref().unwrap().current().unwrap().clone();
        assert_eq!(c.name, "Command");
        // An invalid draft is refused on OK.
        s.apply(Command::RunConfigs(RunConfigAction::Ok));
        assert!(s.status.error);
        assert_eq!(s.dialog, Some(WindowId::RunConfigurations));
        c.command = "echo hi".into();
        s.apply(Command::RunConfigs(RunConfigAction::Update(c)));
        s.apply(Command::RunConfigs(RunConfigAction::MoveUp));
        assert_eq!(
            s.run_dialog.as_ref().unwrap().selected,
            2,
            "no other Shell config"
        );
        s.apply(Command::RunConfigs(RunConfigAction::Ok));
        assert_eq!(s.dialog, None);
        assert!(s.run.stored);
        assert_eq!(s.run.config_name, "Command");
        let fx = s.apply(Command::Run);
        assert!(matches!(fx.as_slice(), [Command::StartRun(l)] if l.program == "echo"));
        // Reopening the project reads the stored file.
        let mut s2 = AppState::default();
        s2.apply(Command::OpenProject(dir.clone()));
        assert!(s2.run.stored);
        assert_eq!(s2.run.configs.len(), 3);
        assert_eq!(s2.run.selected, 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn single_instance_restarts_after_stop() {
        let dir = m6_dir("restart");
        let mut s = AppState::default();
        s.apply(Command::OpenProject(dir.clone()));
        let mut c = RunConfig::new("loop", run::RunKind::Shell);
        c.command = "sleep 10".into();
        c.restart_if_running = true;
        s.run.configs = vec![c];
        assert!(matches!(
            s.apply(Command::Run).as_slice(),
            [Command::StartRun(_)]
        ));
        assert_eq!(s.apply(Command::Run), vec![Command::StopRun]);
        let fx = s.apply(Command::RunFinished {
            code: None,
            millis: 5,
            stopped: true,
        });
        assert!(matches!(fx.as_slice(), [Command::StartRun(_)]), "{fx:?}");
        assert_eq!(s.run.status, RunStatus::Running);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn project_structure_apply_rewrites_and_reloads_tab() {
        let dir = m6_dir("structure");
        let manifest = dir.join("Cargo.toml");
        std::fs::write(
            &manifest,
            "[package]\nname = \"maze\"\nedition = \"2021\"\n",
        )
        .unwrap();
        let mut s = AppState::default();
        s.apply(Command::OpenProject(dir.clone()));
        s.apply(Command::OpenFile(manifest.clone()));
        let fx = s.apply(Command::ShowWindow(WindowId::ProjectStructure));
        assert_eq!(fx, vec![Command::ProbeSdks]);
        assert_eq!(s.structure.level, "2021");
        s.apply(Command::Structure(StructureAction::SetLevel("2024".into())));
        assert!(s.structure.dirty());
        // Unsaved edits in the open Cargo.toml block the rewrite.
        s.apply(Command::Edit(EditorAction::Insert("# x\n".into())));
        s.apply(Command::Structure(StructureAction::Apply));
        assert!(s.structure.message.as_ref().unwrap().1);
        s.apply(Command::Save);
        s.apply(Command::Structure(StructureAction::Apply));
        assert_eq!(
            s.structure.message.as_ref().unwrap(),
            &("Updated Cargo.toml".to_owned(), false)
        );
        assert!(
            std::fs::read_to_string(&manifest)
                .unwrap()
                .starts_with("# x\n[package]")
        );
        assert!(
            std::fs::read_to_string(&manifest)
                .unwrap()
                .contains("edition = \"2024\"")
        );
        assert!(
            s.active_tab()
                .unwrap()
                .buffer
                .rope()
                .to_string()
                .contains("2024")
        );
        assert!(!s.structure.dirty());
        s.apply(Command::SdksProbed(vec![]));
        assert!(!s.structure.probing);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn welcome_and_close_project() {
        let dir = m6_dir("close");
        let mut s = AppState::default();
        s.apply(Command::ShowWindow(WindowId::Welcome));
        s.apply(Command::CloseWindow(WindowId::Welcome));
        assert!(s.welcome, "nothing behind Welcome without a project");
        s.apply(Command::OpenProject(dir.clone()));
        assert!(!s.welcome);
        s.apply(Command::ShowWindow(WindowId::Welcome));
        assert_eq!(s.welcome_ui.entries.len(), 1);
        s.apply(Command::CloseWindow(WindowId::Welcome));
        assert!(!s.welcome, "back to the open project");
        s.apply(Command::CloseProject);
        assert!(s.welcome && s.project.root.is_none() && s.editors.is_empty());
        let fx = s.apply(Command::RemoveRecent(dir.clone()));
        assert!(s.welcome_ui.entries.is_empty() && s.config.recent_projects.is_empty());
        assert_eq!(fx, vec![Command::SaveConfig]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
