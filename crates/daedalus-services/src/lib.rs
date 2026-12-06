//! Service layer of Daedalus: everything that talks to the outside world —
//! language servers (the client and the bundled `daedalus-ls`), debug
//! adapters, git, run configurations, terminals, databases, project
//! creation and the settings file. Depends only on `daedalus-lang`;
//! never on the application state or the UI.

pub mod build;
pub mod config;
pub mod dap;
pub mod database;
pub mod dev_tools;
pub mod live_edit;
pub mod ls_server;
pub mod lsp;
pub mod mysql;
pub mod new_project;
pub mod run;
pub mod server_registry;
pub mod settings;
pub mod structure;
pub mod terminal;
pub mod themes;
pub mod toolchains;
pub mod updates;
pub mod vcs;
pub mod website;
pub mod welcome;

// The language layer, under the same paths as inside this crate.
pub use daedalus_lang::{Language, TextBuffer};
pub use daedalus_lang::{
    buffer, diff, edition, file_ops, file_templates, index, intellisense, language, ls_nav,
    more_languages, outline, project, servers, starters, syntax,
};
