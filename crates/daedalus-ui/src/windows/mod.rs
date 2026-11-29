//! The IDE's windows, grouped by area. Each module is re-exported here,
//! so `windows::<name>` paths stay the same.

pub mod shell;
pub mod editor;
pub mod project;
pub mod tools;
pub mod build;
pub mod vcs;

pub use shell::{main_window, welcome, modal, confirm, file_prompt};
pub use editor::{search_everywhere, structure, bookmarks, problems, diff};
pub use project::{new_project, open_project, project_structure, run_configurations, clone};
pub use tools::{terminal, debugger, profiler, database, plugins, settings};
pub use build::{gradle, maven};
pub use vcs::{version_control};
