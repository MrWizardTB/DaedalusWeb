//! Core of daedalusIDEA: project model, editor buffer, command bus and the
//! application state every window renders from. No UI code lives here.

pub mod bookmarks;
pub mod buffer;
pub mod command;
pub mod config;
pub mod dap;
pub mod database;
pub mod db_ui;
pub mod debug_state;
pub mod diff;
pub mod edition;
pub mod file_ops;
pub mod git_ui;
pub mod gradle;
pub mod index;
pub mod insight_state;
pub mod intellisense;
pub mod language;
pub mod lsp;
pub mod maven;
pub mod more_languages;
pub mod new_project;
pub mod outline;
pub mod placeholder;
pub mod plugins;
pub mod profiler;
pub mod project;
pub mod run;
pub mod search;
pub mod servers;
pub mod settings;
pub mod starters;
pub mod state;
pub mod structure;
pub mod syntax;
pub mod terminal;
pub mod vcs;
pub mod welcome;

pub use buffer::{LineCol, LineEnding, TextBuffer};
pub use command::{
    BookmarkAction, BrowsePurpose, Command, CommandBus, DapRequest, DbAction, DebugAction,
    DiffAction, EditorAction, FileAction, GradleAction, InsightAction, MavenAction, Placement,
    PluginAction, ProfilerAction, RunConfigAction, StructureAction, StructurePage,
    StructureViewAction, VcsAction, WindowId, WizardAction,
};
pub use language::Language;
pub use project::{NodeId, NodeKind, ProjectTree};
pub use state::AppState;
