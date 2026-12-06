//! State layer of Daedalus: the command bus, the application state every
//! window renders from, and the reducers that change it. The UI talks to
//! this crate only; it re-exports the language and service layers under
//! their old paths (`daedalus_core::lsp`, `daedalus_core::buffer`, …), so
//! the UI never depends on them directly. No UI code lives here.

// Lower layers, under the same paths as inside this crate.
pub use daedalus_lang::{
    buffer, diff, edition, file_ops, file_templates, index, intellisense, language, lexical,
    ls_nav, more_languages, outline, project, servers, shared_plugins, starters, syntax,
};
pub use daedalus_services::{
    build, config, dap, database, dev_tools, live_edit, ls_server, lsp, mysql, new_project, run,
    server_registry, settings, structure, terminal, themes, toolchains, updates, vcs, website,
    welcome,
};

pub mod bookmarks;
pub mod command;
pub mod db_ui;
pub mod debug_state;
pub mod git_ui;
pub mod gradle;
pub mod insight_state;
pub mod maven;
pub mod plugins;
pub mod profiler;
pub mod scratch;
pub mod search;
pub mod state;
pub mod text_ops;
pub mod update_state;
pub mod website_state;

#[cfg(test)]
mod isolation_tests;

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
