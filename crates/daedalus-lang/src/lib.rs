//! Language layer of Daedalus: editions, languages, the text buffer,
//! tree-sitter syntax and outlines, the project index, file and project
//! templates. No processes, no network, no UI; depends on no other
//! Daedalus crate.

pub mod buffer;
pub mod diff;
pub mod edition;
pub mod file_ops;
pub mod file_templates;
pub mod index;
pub mod intellisense;
pub mod language;
pub mod lexical;
pub mod ls_nav;
pub mod more_languages;
pub mod outline;
pub mod project;
pub mod servers;
pub mod shared_plugins;
pub mod starters;
pub mod syntax;
#[cfg(test)]
pub(crate) mod test_samples;

pub use buffer::{LineCol, LineEnding, TextBuffer};
pub use language::Language;
pub use project::{NodeId, NodeKind, ProjectTree};
