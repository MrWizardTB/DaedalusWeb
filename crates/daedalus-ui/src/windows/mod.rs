//! The IDE's windows, grouped by area. Each module is re-exported here,
//! so `windows::<name>` paths stay the same.

pub mod build;
pub mod editor;
pub mod project;
pub mod shell;
pub mod tools;
pub mod vcs;

pub use build::{gradle, maven};
pub use editor::{bookmarks, diff, problems, search_everywhere, structure, usages};
pub use project::{clone, new_project, open_project, project_structure, run_configurations};
pub use shell::{confirm, file_prompt, main_window, modal, update, welcome};
pub use tools::{database, debugger, plugins, profiler, settings, terminal, website};
pub use vcs::version_control;
