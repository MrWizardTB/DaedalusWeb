//! The command bus.
//!
//! Every user action — menu item, toolbar button, keyboard shortcut, Search
//! Everywhere entry — is a [`Command`] pushed onto the [`CommandBus`]. The app
//! drains the bus once per frame and applies each command, so menus and
//! shortcuts share exactly one code path.

use std::collections::VecDeque;
use std::path::PathBuf;

use crate::index::ProjectIndex;
use crate::language::Language;
use crate::lsp::{ColumnUnit, Diagnostic, Severity};
use crate::new_project::{ProjectSpec, Template};
use crate::project::NodeId;
use crate::run::{Launch, OutputStream, RunConfig, RunKind};
use crate::settings::{SettingValue, SettingsPage};
use crate::state::ProblemsScope;
use crate::structure::Sdk;
use crate::toolchains::Tool;
use crate::update_state::UpdateAction;
use crate::updates::UpdateInfo;

/// Every window in the IDE, apart from the main window itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WindowId {
    Welcome,
    NewProject,
    Settings,
    RunConfigurations,
    ProjectStructure,
    SearchEverywhere,
    Project,
    Run,
    Terminal,
    Problems,
    Debugger,
    VersionControl,
    Diff,
    Gradle,
    Maven,
    Profiler,
    Structure,
    Bookmarks,
    Database,
    Plugins,
    /// Find Usages results (bottom).
    Usages,
    /// Release notes and publishing of a Daedalus website project (right).
    Website,
}

/// Where a window is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// Replaces the main window entirely.
    Screen,
    /// Modal dialog over the main window.
    Dialog,
    /// Floating overlay (Search Everywhere).
    Overlay,
    /// Tool window docked on the left.
    Left,
    /// Tool window docked at the bottom (tabbed).
    Bottom,
    /// Tool window docked on the right.
    Right,
}

impl WindowId {
    /// Whether this window exists in this edition (optional tool windows:
    /// Gradle, Maven, Database).
    pub fn in_edition(self) -> bool {
        let key = match self {
            Self::Gradle => "gradle",
            Self::Maven => "maven",
            // SQLite is only compiled in with the `database` feature.
            Self::Database if !cfg!(feature = "database") => return false,
            Self::Database => "database",
            Self::Website => "website",
            _ => return true,
        };
        crate::edition::tool_window_mounted(key)
    }

    pub const ALL: [Self; 22] = [
        Self::Welcome,
        Self::NewProject,
        Self::Settings,
        Self::RunConfigurations,
        Self::ProjectStructure,
        Self::SearchEverywhere,
        Self::Project,
        Self::Run,
        Self::Terminal,
        Self::Problems,
        Self::Debugger,
        Self::VersionControl,
        Self::Diff,
        Self::Gradle,
        Self::Maven,
        Self::Profiler,
        Self::Structure,
        Self::Bookmarks,
        Self::Database,
        Self::Plugins,
        Self::Usages,
        Self::Website,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Welcome => "Welcome",
            Self::NewProject => "New Project",
            Self::Settings => "Settings",
            Self::RunConfigurations => "Run/Debug Configurations",
            Self::ProjectStructure => "Project Structure",
            Self::SearchEverywhere => "Search Everywhere",
            Self::Project => "Project",
            Self::Run => "Run",
            Self::Terminal => "Terminal",
            Self::Problems => "Problems",
            Self::Debugger => "Debug",
            Self::VersionControl => "Git",
            Self::Diff => "Diff",
            Self::Gradle => "Gradle",
            Self::Maven => "Maven",
            Self::Profiler => "Profiler",
            Self::Structure => "Structure",
            Self::Bookmarks => "Bookmarks",
            Self::Database => "Database",
            Self::Plugins => "Plugins",
            Self::Usages => "Usages",
            Self::Website => "Website",
        }
    }

    pub fn placement(self) -> Placement {
        match self {
            Self::Welcome => Placement::Screen,
            Self::NewProject
            | Self::Settings
            | Self::RunConfigurations
            | Self::ProjectStructure
            | Self::Diff
            | Self::Plugins => Placement::Dialog,
            Self::SearchEverywhere => Placement::Overlay,
            Self::Project | Self::Structure | Self::Bookmarks | Self::VersionControl => {
                Placement::Left
            }
            Self::Run
            | Self::Terminal
            | Self::Problems
            | Self::Debugger
            | Self::Profiler
            | Self::Usages => Placement::Bottom,
            Self::Gradle | Self::Maven | Self::Database | Self::Website => Placement::Right,
        }
    }

    /// Milestone in which the window gets its real implementation.
    pub fn milestone(self) -> u8 {
        match self {
            Self::Project => 1,
            Self::SearchEverywhere | Self::Settings => 3,
            Self::Run | Self::Terminal => 4,
            Self::Problems | Self::Usages => 5,
            Self::Welcome | Self::NewProject | Self::RunConfigurations | Self::ProjectStructure => {
                6
            }
            Self::VersionControl | Self::Diff | Self::Bookmarks => 7,
            Self::Debugger
            | Self::Gradle
            | Self::Maven
            | Self::Profiler
            | Self::Structure
            | Self::Database
            | Self::Plugins
            | Self::Website => 8,
        }
    }
}

/// Debugger actions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DebugAction {
    /// Shift+F9: debug the selected run configuration.
    Start,
    /// F9: resume (or start when idle).
    Continue,
    Pause,
    StepOver,
    StepInto,
    StepOut,
    Stop,
    /// Gutter click: one-based line.
    ToggleBreakpoint {
        path: PathBuf,
        line: usize,
    },
    /// Ctrl+F8: on the caret line of the active editor.
    ToggleAtCaret,
    ToggleEnabled(usize),
    SetCondition(usize, String),
    RemoveBreakpoint(usize),
    OpenBreakpoint(usize),
    SelectFrame(usize),
    /// Expand / collapse a variable with children.
    ToggleVar(i64),
    AddWatch(String),
    RemoveWatch(usize),
    SetEvalInput(String),
    /// Evaluate the console input in the selected frame.
    Evaluate,
}

/// What the debugger asks of the adapter (effect for the app layer).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DapRequest {
    Continue,
    Next,
    StepIn,
    StepOut,
    Pause,
    /// Disconnect and end the adapter.
    Stop,
    Scopes(i64),
    Variables(i64),
    Evaluate {
        tag: u64,
        expr: String,
        frame: Option<i64>,
        context: String,
    },
    SetBreakpoints {
        path: PathBuf,
        bps: Vec<crate::dap::SourceBreakpoint>,
    },
}

/// Plugins window actions. Plugin ids are [`crate::plugins::PluginDef::id`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PluginAction {
    Rescan,
    Tab(crate::plugins::PluginTab),
    Category(Option<crate::plugins::PluginCategory>),
    Query(String),
    Select(String),
    /// Enable or disable a language server / debug adapter.
    Toggle(String),
    /// Type the install command into a new Terminal tab (not run).
    Install(String),
    CopyInstall(String),
    /// Run a shared plugin's task (its index) in a new Terminal tab.
    RunTask(String, usize),
}

/// Profiler tool window actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfilerAction {
    /// Attach to the running program.
    Start,
    Stop,
    /// Run the selected configuration and profile it from the start.
    RunAndProfile,
    /// Save the report to `.daedalus/profiles/` and open it.
    Snapshot,
}

/// Gradle tool window actions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GradleAction {
    /// Re-read the build files and ask Gradle for its tasks.
    Refresh,
    /// Expand or collapse a group.
    Toggle(String),
    Select(String),
    /// Run a task (`build`, `:app:test`) through the Run pipeline.
    Run(String),
}

/// Maven tool window actions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MavenAction {
    /// Re-read pom.xml.
    Refresh,
    /// Expand or collapse a group (Lifecycle, Dependencies, …).
    Toggle(String),
    Select(String),
    /// Run phases / goals (`clean package`) through the Run pipeline.
    Run(String),
}

/// Database tool window actions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DbAction {
    Select(crate::database::DbTarget),
    /// Show or hide the New MySQL connection form.
    ToggleMySqlForm,
    SetMySqlForm(crate::mysql::MySqlConn),
    /// Add the form's connection, save it (without password) and open it.
    AddMySql,
    /// Forget a saved MySQL connection.
    RemoveMySql(crate::mysql::MySqlConn),
    Refresh,
    ToggleTable(String),
    SetSql(String),
    /// Double-click a table: SELECT * FROM it.
    QueryTable(String),
    Run,
}

/// Structure tool window controls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StructureViewAction {
    SetFilter(String),
    ToggleSort,
    ToggleFields,
    /// Move the active editor's caret to this line.
    Jump(usize),
}

/// Bookmarks: F11, Ctrl+Shift+digit, Ctrl+digit and the tool window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookmarkAction {
    /// F11: toggle an unnumbered bookmark on the caret line.
    Toggle,
    ToggleNumbered(u8),
    Jump(u8),
    /// Index into `AppState::bookmarks`.
    Open(usize),
    Remove(usize),
    ClearAll,
}

/// Code insight in the editor: completion popup, hover, navigation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsightAction {
    /// Ctrl+Space: open completion even with nothing typed.
    Complete,
    /// Move the completion selection (−1 up, +1 down, ±8 page).
    Nav(i32),
    /// Enter / Tab: insert the selected completion.
    Accept,
    /// Escape: close the completion and parameter-info popups.
    Cancel,
    /// The mouse rests over this char index of the active editor.
    HoverAt(usize),
    HoverEnd,
    /// Ctrl+B / Ctrl+click: at this char index, or the caret.
    GotoDefinition(Option<usize>),
    /// Ctrl+P: parameter info for the call around the caret.
    ParameterInfo,
    /// Alt+F7 (Alt+Shift+7 on Linux): every use of the name under the caret, in the Usages window.
    FindUsages,
    /// Usages window: open this result (index into the list).
    OpenUsage(usize),
    /// Shift+F6 in the editor: ask for a new name for the symbol at the caret.
    RenameSymbol,
    RenameConfirm,
    RenameCancel,
}

/// Git tool window actions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VcsAction {
    Refresh,
    SelectCommit(usize),
    /// Tick or untick a changed file for the next commit.
    ToggleInclude(String),
    IncludeAll(bool),
    SetMessage(String),
    ToggleAmend,
    ToggleSignOff,
    ToggleHooks,
    Commit,
    CommitAndPush,
    Checkout(String),
    NewBranch(String),
    Fetch,
    Pull,
    Push,
    /// Ask to discard work-tree changes to a file (relative path).
    Rollback(String),
    /// Answer to the Rollback confirmation.
    ConfirmRollback(bool),
    ShowDiff(String),
    OpenChange(String),
    /// Clone from VCS dialog (Welcome screen, Git menu).
    CloneOpen,
    CloneUrl(String),
    CloneParent(String),
    CloneStart,
    CloneCancel,
    /// Log / Stash / Remotes.
    Tab(crate::git_ui::VcsTab),
    StashMessage(String),
    ToggleStashUntracked,
    StashSave,
    /// Apply `stash@{n}` and keep it.
    StashApply(usize),
    /// Apply `stash@{n}` and drop it.
    StashPop(usize),
    /// Ask to delete `stash@{n}`.
    StashDrop(usize),
    ConfirmStashDrop(bool),
    RemoteName(String),
    RemoteUrl(String),
    /// Add the drafted remote, or change its URL when the name exists.
    RemoteSave,
    /// Put a remote into the draft for editing its URL.
    RemoteEdit(String),
    RemoteRemove(String),
    FetchRemote(String),
}

/// Diff window actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffAction {
    Prev,
    Next,
    RevertHunk(usize),
    RevertAll,
    Close,
}

/// File actions of the Project tool window (context menu, File › New).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileAction {
    NewFile,
    /// New › Rust File, Kotlin Class, … (extension and template added).
    NewOfKind(crate::file_ops::NewKind),
    NewDirectory,
    Cut,
    Copy,
    Paste,
    OpenInTerminal,
    Rename,
    Delete,
    CopyPath,
    CopyRelativePath,
    RevealInFiles,
    Reload,
}

/// What the folder browser is choosing a folder for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowsePurpose {
    OpenProject,
    /// New Project wizard: the folder the project goes into.
    ProjectLocation,
    /// Clone from VCS: the folder the clone goes into.
    CloneParent,
}

/// New Project wizard edits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WizardAction {
    Next,
    Back,
    SelectTemplate(Template),
    SetFilter(String),
    SetLanguage(Option<&'static str>),
    SetName(String),
    SetGroup(String),
    /// Typed path (may start with `~`).
    SetLocation(String),
    /// A parent folder picked in the browser; the name is appended.
    SetParent(PathBuf),
    SetBuild(usize),
    SetJdk(String),
    SetKotlin(String),
    ToggleSampleTests,
    ToggleGit,
    /// Sidebar "New Project" entry.
    SelectNewProject,
    /// "New Project" Language button.
    PickLanguage(&'static str),
    /// Language of an Any Language project (Details).
    SetEmptyLanguage(Option<&'static str>),
    ToggleAdvanced,
    /// Open the created project in a new window instead of this one.
    SetNewWindow(bool),
    Create,
}

/// Run/Debug Configurations dialog edits (on its draft list).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunConfigAction {
    Select(usize),
    Add(RunKind),
    Duplicate,
    Remove,
    MoveUp,
    MoveDown,
    /// Replace the selected configuration.
    Update(RunConfig),
    /// Commit the draft and write `.daedalus/run.toml`.
    Apply,
    /// Apply and close.
    Ok,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StructurePage {
    #[default]
    Project,
    Modules,
    Libraries,
    Artifacts,
    Sdks,
}

impl StructurePage {
    pub const ALL: [Self; 5] = [
        Self::Project,
        Self::Modules,
        Self::Libraries,
        Self::Artifacts,
        Self::Sdks,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Project => "Project",
            Self::Modules => "Modules",
            Self::Libraries => "Libraries",
            Self::Artifacts => "Artifacts",
            Self::Sdks => "SDKs",
        }
    }
}

/// Project Structure dialog edits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StructureAction {
    Page(StructurePage),
    SetName(String),
    SetLevel(String),
    /// Re-read the build files and SDKs.
    Refresh,
    /// Write name / language level into the build files.
    Apply,
    /// Close the dialog and open the build file in the editor.
    OpenBuildFile,
    /// SDKs › Install: download `Tool` into the edition's toolchains folder.
    Install(Tool),
    /// SDKs › "Also add to my shell PATH" switch.
    SetShellPath(bool),
    /// Probe the SDKs once if not done yet (Settings › Toolchains).
    EnsureSdks,
}

/// Text-editing actions applied to the active editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditorAction {
    Insert(String),
    Newline,
    Backspace,
    Delete,
    Left {
        extend: bool,
        word: bool,
    },
    Right {
        extend: bool,
        word: bool,
    },
    Up {
        extend: bool,
    },
    Down {
        extend: bool,
    },
    PageUp {
        extend: bool,
    },
    PageDown {
        extend: bool,
    },
    Home {
        extend: bool,
    },
    End {
        extend: bool,
    },
    SelectAll,
    /// Tab key: insert one indent unit (spaces or a tab, per settings).
    Indent,
    /// Place the caret at a char index (mouse click / drag).
    SetCursor {
        char_idx: usize,
        extend: bool,
    },
    /// Select the word at a char index (double click).
    SelectWord {
        char_idx: usize,
    },
    Undo,
    Redo,
    /// Code › Comment with Line Comment (Ctrl+/): the language's own
    /// marker (`//`, `#`, or `<!-- -->` per line in HTML).
    ToggleLineComment,
    /// Code › Comment with Block Comment (Ctrl+Shift+/).
    ToggleBlockComment,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    // File
    NewProject,
    OpenProjectDialog,
    /// Show the folder browser for something other than opening a project.
    BrowseFolder(BrowsePurpose),
    OpenProject(PathBuf),
    OpenFile(PathBuf),
    /// Open a file and put the caret on a zero-based line.
    OpenFileAt {
        path: PathBuf,
        line: usize,
    },
    /// Effect: read and parse a large file off the UI thread, then hand the
    /// tab to [`crate::AppState::file_loaded`].
    LoadFile {
        path: PathBuf,
        line: Option<usize>,
    },
    Save,
    SaveAll,
    CloseProject,
    CloseOpenDialog,
    /// Exit, asking first if there are unsaved tabs.
    Quit,
    /// Answer to the "unsaved changes" prompt on exit.
    ConfirmQuit {
        save: bool,
    },
    /// Exit now (effect for the app layer).
    ForceQuit,
    // Editor tabs
    ActivateTab(usize),
    /// Close a tab, asking first if it has unsaved changes.
    CloseTab(usize),
    /// Answer to the "unsaved changes" prompt on close.
    ConfirmCloseTab {
        save: bool,
    },
    CancelPendingClose,
    CloseActiveTab,
    NextTab,
    PrevTab,
    Edit(EditorAction),
    /// Find / Replace / Go to Line bar.
    Find(crate::text_ops::FindAction),
    /// Edit › Line operations.
    Lines(crate::text_ops::LineOp),
    Copy,
    Cut,
    /// Paste text that arrived from the clipboard.
    Paste(String),
    /// Ask the platform for the clipboard; it arrives later as [`Command::Paste`].
    PasteFromClipboard,
    // Project tree
    ToggleNode(NodeId),
    SelectNode(NodeId),
    /// Activate a tree node: open files, toggle directories.
    OpenNode(NodeId),
    /// New / Rename / Delete / Copy Path / Reload on the selected tree node.
    Files(FileAction),
    /// Text typed into the New File / New Directory / Rename prompt.
    FilePromptInput(String),
    FilePromptConfirm,
    FilePromptCancel,
    /// Answer to "Delete …?": true deletes.
    ConfirmDelete(bool),
    /// The app noticed a watched folder change on disk.
    TreeChangedOnDisk,
    /// Show a folder in the system file manager (effect for the app layer).
    OpenExternally(PathBuf),
    /// Build › Build / Rebuild / Clean Project with the project's build tool.
    Build(crate::build::BuildAction),
    /// Live Edit: serve the project's web root (`None`) or the folder of
    /// this HTML file on 127.0.0.1 and open it in the browser; the page
    /// reloads when a file changes.
    LiveEdit(Option<PathBuf>),
    /// Effect: start the live server for `root` (or reuse it) and open
    /// `open` (or the root page) in the browser.
    StartLive {
        root: PathBuf,
        open: Option<PathBuf>,
    },
    /// Effect: stop the live server.
    StopLive,
    /// The app reports the live server's URL (`None`: stopped).
    LiveStatus(Option<String>),
    Bookmark(BookmarkAction),
    /// New scratch file in `scratch::SCRATCH_LANGS[i]` (Ctrl+Shift+N: the
    /// edition's first), opened and ready for F5.
    NewScratch(usize),
    StructureView(StructureViewAction),
    Db(DbAction),
    Gradle(GradleAction),
    Profiler(ProfilerAction),
    Plugin(PluginAction),
    /// Website tool window.
    Website(crate::website_state::WebsiteAction),
    Maven(MavenAction),
    /// Detect every plugin in the background (effect for the app layer).
    ScanPlugins,
    PluginsScanned(Vec<(String, crate::plugins::Detected)>),
    /// Shared plugin ids the open project uses (sent after a scan).
    PluginsUsed(Vec<String>),
    /// Build (if needed) and start the debug adapter (effect for the app).
    DebugStart {
        prep: Option<Launch>,
        launch: Box<crate::dap::DebugLaunch>,
        breakpoints: Vec<(PathBuf, Vec<crate::dap::SourceBreakpoint>)>,
    },
    DebugPrepared(Result<String, String>),
    DapRequest(DapRequest),
    Dap(crate::dap::DapEvent),
    /// Start sampling the running program (effect for the app layer).
    ProfilerAttach,
    /// Stop sampling (effect for the app layer).
    ProfilerDetach,
    ProfilerTick(Box<crate::profiler::Tick>),
    /// Run `gradle tasks` in the background (effect for the app layer).
    GradleLoadTasks(Launch),
    GradleTasksLoaded(Result<String, String>),
    /// Read a database's schema (effect for the app layer).
    DbLoad(crate::database::DbTarget),
    DbLoaded {
        target: crate::database::DbTarget,
        schema: Box<Result<crate::database::Schema, String>>,
    },
    /// Run SQL on a background thread (effect for the app layer).
    DbRun {
        target: crate::database::DbTarget,
        sql: String,
    },
    DbRan {
        target: crate::database::DbTarget,
        result: Box<Result<crate::database::QueryResult, String>>,
    },
    // Code insight
    Insight(InsightAction),
    /// Ask the language server for completion / hover / definition /
    /// signature at a position (effect for the app layer). `col` is a char
    /// column; `line_text` lets the app convert it to the server's units.
    LspInsight {
        language: crate::language::Language,
        kind: crate::lsp::InsightKind,
        seq: u64,
        path: PathBuf,
        line: usize,
        col: usize,
        line_text: String,
        /// Completion opened by typing this server trigger character.
        trigger: Option<char>,
        /// The new name, for Rename Symbol.
        new_name: Option<String>,
    },
    /// Text typed into the Rename Symbol dialog.
    RenameSymbolInput(String),
    /// Rename Symbol: write these edits to files that are not open in a
    /// tab, all or none (effect for the app layer). Answered by
    /// `FileEditsWritten`; open tabs are edited only after it succeeds.
    WriteFileEdits(Vec<crate::lsp::FileEdit>),
    /// The app layer's answer to `WriteFileEdits`: how many files changed,
    /// or why none did.
    FileEditsWritten(Result<usize, String>),
    InsightResult {
        seq: u64,
        result: crate::lsp::InsightResult,
    },
    // Version control
    Vcs(VcsAction),
    Diff(DiffAction),
    /// Compare the active editor with HEAD (Ctrl+D).
    CompareWithHead,
    /// Read the repository in the background (effect for the app layer).
    VcsRefresh(PathBuf),
    VcsLoaded(Box<Result<crate::vcs::RepoSnapshot, String>>),
    /// Run hooks, commit, then maybe push (effect for the app layer).
    VcsCommit {
        root: PathBuf,
        request: crate::vcs::CommitRequest,
        hooks: bool,
        push: Option<crate::vcs::GitCli>,
    },
    VcsCommitted(Result<String, String>),
    /// Run a git CLI command: fetch / pull / push / clone (effect).
    RunGit(crate::vcs::GitCli),
    GitFinished {
        title: String,
        ok: bool,
        output: String,
    },
    // Windows
    ShowWindow(WindowId),
    ToggleWindow(WindowId),
    CloseWindow(WindowId),
    HideActiveToolWindows,
    ToggleMaximizeBottom,
    // Run
    Run,
    /// Run › Run Current File: run the open file on its own, picked by its
    /// `#!` line or extension (see [`crate::run::file_launch`]).
    RunCurrentFile,
    /// Debugger: start, step, breakpoints, watches (Debug tool window).
    Debug(DebugAction),
    Stop,
    /// Start a process (effect for the app layer).
    StartRun(Launch),
    /// Make a configuration the one Run starts (toolbar menu).
    SelectRunConfig(usize),
    RunConfigs(RunConfigAction),
    /// Kill the running process (effect for the app layer).
    StopRun,
    RunOutput(Vec<(OutputStream, String)>),
    /// Text on `stream` since its last newline (a prompt like "Name: "):
    /// shown as an open last line that later output completes.
    RunPartial(OutputStream, String),
    /// Run console input box: send this text (one line per `\n`) to the
    /// running program's stdin.
    RunInput(String),
    /// Run console: end the program's input (Ctrl+D).
    RunInputEof,
    /// Write to the running program's stdin, then close it when `close`
    /// (effect for the app layer).
    WriteRunInput {
        bytes: Vec<u8>,
        close: bool,
    },
    // Updates
    /// Help › Check for Updates… (`manual`) or the once-a-day startup check.
    CheckForUpdates {
        manual: bool,
    },
    /// Read the update feed (effect for the app layer).
    FetchUpdate {
        manual: bool,
    },
    UpdateChecked {
        manual: bool,
        result: Box<Result<Option<UpdateInfo>, String>>,
    },
    /// Buttons of the update window.
    Update(UpdateAction),
    /// Download, verify and install (effect for the app layer).
    InstallUpdate(Box<UpdateInfo>),
    UpdateProgress(String),
    UpdateInstalled(Result<String, String>),
    /// Start this program again and quit (effect for the app layer).
    RestartApp,
    /// The run's program could not be started (not found, not executable).
    RunNotStarted(String),
    RunFinished {
        code: Option<i32>,
        millis: u64,
        stopped: bool,
    },
    // Terminal
    /// Open a shell tab; `None` uses the configured / login shell.
    NewTerminal(Option<String>),
    SelectTerminal(usize),
    CloseTerminal(u64),
    /// Start a shell in a PTY (effect for the app layer).
    SpawnTerminal {
        id: u64,
        shell: String,
        cwd: PathBuf,
        cols: u16,
        rows: u16,
    },
    /// Bytes for the shell's stdin (passed to the app layer).
    TerminalInput {
        id: u64,
        bytes: Vec<u8>,
    },
    TerminalOutput {
        id: u64,
        bytes: Vec<u8>,
    },
    /// The view measured a new size (applied here, then passed to the PTY).
    TerminalResize {
        id: u64,
        cols: u16,
        rows: u16,
    },
    TerminalExited {
        id: u64,
        message: String,
    },
    // Settings
    ShowSettingsPage(SettingsPage),
    SelectSettingsPage(SettingsPage),
    /// Change a value in the Settings dialog's draft.
    SetSetting {
        id: &'static str,
        value: SettingValue,
    },
    /// Settings › Language Servers: try `exe` first for `language`'s
    /// family (`None`: the built-in order). Edits the draft.
    SetPreferredServer {
        language: Language,
        exe: Option<String>,
    },
    /// Settings › File and Code Templates: save `template` in place of the
    /// user template `old_name` (or as a copy of that built-in). Draft only.
    SaveFileTemplate {
        old_name: String,
        template: crate::file_templates::UserTemplate,
    },
    /// Delete a user template, or reset a changed built-in. Draft only.
    RemoveFileTemplate(String),
    /// File › New › template name: ask for a name, then create the file.
    NewFromTemplate(String),
    /// Commit the draft (dialog stays open).
    ApplySettings,
    /// Commit the draft and close the dialog.
    SettingsOk,
    /// Write the config file (effect for the app layer).
    SaveConfig,
    /// Settings › Appearance: list user themes and font files (effect).
    ScanAppearance,
    AppearanceScanned(crate::themes::AppearanceScan),
    /// Write a theme file to the themes folder (effect), then rescan.
    SaveThemeFile(crate::themes::ThemeFile),
    ThemeFileSaved(Result<String, String>),
    /// Settings › Keymap: give action `action` (an `actions::action_id`) the
    /// chord `Some("Ctrl+K")`, no shortcut `Some("")`, or its default `None`.
    /// Edits the draft.
    SetKeybinding {
        action: String,
        chord: Option<String>,
    },
    /// Settings › Keymap › Reset all. Edits the draft.
    ResetKeymap,
    /// Code › Reformat File: pipe the active editor through the first
    /// installed formatter for its language.
    ReformatFile,
    /// Effect: run formatter `tool` (a `dev_tools` id) on `text`.
    RunFormatter {
        tab: usize,
        version: u64,
        tool: &'static str,
        text: String,
        file_name: String,
        dir: Option<PathBuf>,
    },
    /// The formatter's output for tab `tab` as it was at `version`.
    Formatted {
        tab: usize,
        version: u64,
        tool: &'static str,
        result: Result<String, String>,
    },
    /// Code › Lint Project / Run › Test Project: run the first installed
    /// linter / test runner of this edition in the Run console.
    LintProject,
    TestProject,
    /// Editor › Save files automatically: save every changed file that has
    /// a path, quietly (sent by the app layer).
    AutoSave,
    // Project index
    /// Build the search index in the background (effect for the app layer).
    IndexProject(PathBuf),
    IndexReady(Box<ProjectIndex>),
    // Language server / Problems
    /// Start a language server for the project (effect for the app layer).
    StartLanguageServer {
        language: Language,
        root: PathBuf,
    },
    /// Stop every running language server (effect for the app layer).
    StopLanguageServer,
    /// Replace the diagnostics published for one file.
    Diagnostics {
        path: PathBuf,
        items: Vec<Diagnostic>,
    },
    /// Language-server progress for the status bar ("" when idle).
    LspStatus(String),
    /// A language server started, made progress, stopped or is missing.
    ServerState {
        language: Language,
        name: String,
        phase: crate::state::ServerPhase,
    },
    /// Trigger characters and the like, from a server's `initialize` reply.
    ServerCaps {
        language: Language,
        caps: crate::lsp::ServerCaps,
    },
    SetProblemsScope(ProblemsScope),
    /// Open a file at a diagnostic's position (column in server units).
    JumpToDiagnostic {
        path: PathBuf,
        line: usize,
        col: usize,
        unit: ColumnUnit,
    },
    ToggleProblemsSeverity(Severity),
    // Welcome
    SetWelcomeFilter(String),
    RemoveRecent(PathBuf),
    // New Project wizard
    Wizard(WizardAction),
    /// Write the project to disk (effect for the app layer, on a thread).
    CreateProject(ProjectSpec),
    /// A creation step started.
    CreateProgress(String),
    CreateFinished(Result<PathBuf, String>),
    /// Effect: start another IDE window on this path (a project or a file).
    OpenInNewWindow(PathBuf),
    // Project Structure
    Structure(StructureAction),
    /// Look up toolchains on PATH (effect for the app layer, on a thread).
    ProbeSdks,
    SdksProbed(Vec<Sdk>),
    /// Install a toolchain into the vault (effect for the app layer, on a
    /// thread); `shell_path` also adds the vault to the user's shell profile.
    InstallToolchain {
        tool: Tool,
        shell_path: bool,
    },
    ToolchainProgress(String),
    ToolchainInstalled(Result<String, String>),
    // Misc
    ToggleMinimap,
}

/// FIFO queue of pending commands.
#[derive(Debug, Default)]
pub struct CommandBus {
    queue: VecDeque<Command>,
}

impl CommandBus {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, cmd: Command) {
        self.queue.push_back(cmd);
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    pub fn len(&self) -> usize {
        self.queue.len()
    }

    /// Take every pending command, oldest first. Commands pushed while the
    /// returned iterator is processed land in the next drain.
    pub fn drain(&mut self) -> impl Iterator<Item = Command> + use<> {
        std::mem::take(&mut self.queue).into_iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bus_is_fifo_and_drain_empties() {
        let mut bus = CommandBus::new();
        bus.push(Command::Save);
        bus.push(Command::ShowWindow(WindowId::Settings));
        bus.push(Command::Quit);
        assert_eq!(bus.len(), 3);
        let got: Vec<_> = bus.drain().collect();
        assert_eq!(
            got,
            vec![
                Command::Save,
                Command::ShowWindow(WindowId::Settings),
                Command::Quit
            ]
        );
        assert!(bus.is_empty());
    }

    #[test]
    fn commands_pushed_during_drain_wait_for_next_drain() {
        let mut bus = CommandBus::new();
        bus.push(Command::Run);
        let drained: Vec<_> = bus.drain().collect();
        for _ in drained {
            bus.push(Command::Stop);
        }
        assert_eq!(bus.drain().collect::<Vec<_>>(), vec![Command::Stop]);
    }

    #[test]
    fn every_window_has_a_title_and_milestone() {
        for w in WindowId::ALL {
            assert!(!w.title().is_empty());
            assert!((1..=8).contains(&w.milestone()));
        }
    }
}
