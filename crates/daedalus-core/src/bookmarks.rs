//! Bookmarks (Bookmarks artboard): F11 toggles one on the caret line,
//! Ctrl+Shift+digit a numbered one, Ctrl+digit jumps to it. They are saved
//! per project in `.daedalus/bookmarks.toml` and follow edits that add or
//! remove lines above them.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::command::BookmarkAction;
use crate::index;
use crate::state::AppState;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookmark {
    /// Relative to the project root.
    pub path: PathBuf,
    /// Zero-based line.
    pub line: usize,
    /// 0-9 for numbered bookmarks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digit: Option<u8>,
    /// "ThreadSolver.solve" or "Cell.kt · data class notes".
    pub label: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct BookmarkFile {
    #[serde(default, rename = "bookmark")]
    bookmarks: Vec<Bookmark>,
}

/// Where this edition writes its bookmarks.
pub fn file_path(root: &Path) -> PathBuf {
    crate::edition::project_file(root, "bookmarks.toml").1
}

pub fn load(root: &Path) -> Vec<Bookmark> {
    std::fs::read_to_string(crate::edition::project_file(root, "bookmarks.toml").0)
        .ok()
        .and_then(|t| toml::from_str::<BookmarkFile>(&t).ok())
        .map(|f| f.bookmarks)
        .unwrap_or_default()
}

pub fn save(root: &Path, bookmarks: &[Bookmark]) -> std::io::Result<()> {
    let path = file_path(root);
    if bookmarks.is_empty() {
        if path.exists() {
            std::fs::remove_file(&path)?;
        }
        return Ok(());
    }
    std::fs::create_dir_all(path.parent().expect("has parent"))?;
    let text = toml::to_string_pretty(&BookmarkFile {
        bookmarks: bookmarks.to_vec(),
    })
    .map_err(std::io::Error::other)?;
    std::fs::write(path, text)
}

/// Badge colours of numbered bookmarks, by digit.
pub const DIGIT_COLORS: [u32; 5] = [0xE0A458, 0x56A8F5, 0x6AAB73, 0xC77DBB, 0x2AACB8];

/// Order shown in the tool window: numbered by digit, then the rest by
/// file and line.
pub fn sorted(bookmarks: &[Bookmark]) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..bookmarks.len()).collect();
    idx.sort_by(|&a, &b| {
        let (a, b) = (&bookmarks[a], &bookmarks[b]);
        match (a.digit, b.digit) {
            (Some(x), Some(y)) => x.cmp(&y),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => a.path.cmp(&b.path).then(a.line.cmp(&b.line)),
        }
    });
    idx
}

impl AppState {
    pub(crate) fn load_bookmarks(&mut self) {
        self.bookmarks = self.project.root.as_deref().map(load).unwrap_or_default();
    }

    fn save_bookmarks(&mut self) {
        if let Some(root) = self.project.root.clone()
            && let Err(e) = save(&root, &self.bookmarks)
        {
            self.report(format!("Cannot save bookmarks: {e}"), true);
        }
    }

    /// Active tab's path relative to the project, and the caret line.
    fn caret_place(&self) -> Option<(PathBuf, usize)> {
        let tab = self.active_tab()?;
        let root = self.project.root.as_deref()?;
        let rel = tab.path.as_deref()?.strip_prefix(root).ok()?.to_path_buf();
        Some((rel, tab.buffer.cursor_line_col().line))
    }

    /// "Container.name" of the declaration around `line`, else
    /// "file · trimmed line text".
    fn bookmark_label(&self, line: usize) -> String {
        let Some(tab) = self.active_tab() else {
            return String::new();
        };
        if let Some(syn) = &tab.syntax {
            let symbols = index::outline(tab.language, syn, tab.buffer.rope());
            // The innermost declaration whose span holds the line.
            if let Some(s) = symbols
                .iter()
                .filter(|s| s.line <= line && line <= s.end_line)
                .min_by_key(|s| s.end_line - s.line)
            {
                return match &s.container {
                    Some(c) => format!("{c}.{}", s.name),
                    None => s.name.clone(),
                };
            }
        }
        let text: String = tab
            .buffer
            .line_content(line.min(tab.buffer.len_lines().saturating_sub(1)))
            .to_string();
        let text = text.trim();
        let short: String = text.chars().take(40).collect();
        if short.is_empty() {
            tab.title.clone()
        } else {
            format!("{} · {short}", tab.title)
        }
    }

    pub(crate) fn bookmark_action(&mut self, action: BookmarkAction) {
        match action {
            BookmarkAction::Toggle => {
                let Some((path, line)) = self.caret_place() else {
                    self.report("Open a project file to bookmark a line", true);
                    return;
                };
                if let Some(i) = self
                    .bookmarks
                    .iter()
                    .position(|b| b.path == path && b.line == line)
                {
                    self.bookmarks.remove(i);
                } else {
                    let label = self.bookmark_label(line);
                    self.bookmarks.push(Bookmark {
                        path,
                        line,
                        digit: None,
                        label,
                    });
                }
                self.save_bookmarks();
            }
            BookmarkAction::ToggleNumbered(d) => {
                let Some((path, line)) = self.caret_place() else {
                    return;
                };
                let here = self
                    .bookmarks
                    .iter()
                    .position(|b| b.path == path && b.line == line);
                match here {
                    // Same digit on this line: remove it.
                    Some(i) if self.bookmarks[i].digit == Some(d) => {
                        self.bookmarks.remove(i);
                    }
                    Some(i) => {
                        self.bookmarks.iter_mut().for_each(|b| {
                            if b.digit == Some(d) {
                                b.digit = None;
                            }
                        });
                        self.bookmarks[i].digit = Some(d);
                    }
                    None => {
                        // A digit lives on one line only.
                        self.bookmarks.retain(|b| b.digit != Some(d));
                        let label = self.bookmark_label(line);
                        self.bookmarks.push(Bookmark {
                            path,
                            line,
                            digit: Some(d),
                            label,
                        });
                    }
                }
                self.save_bookmarks();
            }
            BookmarkAction::Jump(d) => match self.bookmarks.iter().position(|b| b.digit == Some(d))
            {
                Some(i) => self.open_bookmark(i),
                None => self.report(
                    format!("No bookmark {d} (set one with Ctrl+Shift+{d})"),
                    true,
                ),
            },
            BookmarkAction::Open(i) => self.open_bookmark(i),
            BookmarkAction::Remove(i) => {
                if i < self.bookmarks.len() {
                    self.bookmarks.remove(i);
                    self.save_bookmarks();
                }
            }
            BookmarkAction::ClearAll => {
                self.bookmarks.clear();
                self.save_bookmarks();
            }
        }
    }

    fn open_bookmark(&mut self, i: usize) {
        let (Some(b), Some(root)) = (self.bookmarks.get(i).cloned(), self.project.root.clone())
        else {
            return;
        };
        let cmd = crate::command::Command::JumpToDiagnostic {
            path: root.join(&b.path),
            line: b.line,
            col: 0,
            unit: crate::lsp::ColumnUnit::Utf8,
        };
        if let Some(e) = self.apply_inner(cmd) {
            self.effects.push(e);
        }
    }

    /// Keep bookmarks of the active file on their lines when an edit at
    /// `at_line` added or removed `delta` lines.
    pub(crate) fn shift_bookmarks(&mut self, at_line: usize, delta: isize) {
        if delta == 0 {
            return;
        }
        let Some((path, _)) = self.caret_place() else {
            return;
        };
        let mut changed = false;
        for b in self.bookmarks.iter_mut().filter(|b| b.path == path) {
            if b.line > at_line {
                b.line = (b.line as isize + delta).max(at_line as isize) as usize;
                changed = true;
            }
        }
        if changed {
            // Many bookmarks may land on one line after a big delete: keep one.
            let mut seen = std::collections::HashSet::new();
            self.bookmarks
                .retain(|b| b.path != path || seen.insert(b.line) || b.digit.is_some());
            self.save_bookmarks();
        }
    }

    /// Lines of the active tab carrying a bookmark: (line, digit).
    pub fn bookmark_lines(&self, tab_path: &Path) -> Vec<(usize, Option<u8>)> {
        let Some(root) = self.project.root.as_deref() else {
            return Vec::new();
        };
        let Ok(rel) = tab_path.strip_prefix(root) else {
            return Vec::new();
        };
        self.bookmarks
            .iter()
            .filter(|b| b.path == rel)
            .map(|b| (b.line, b.digit))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Command, EditorAction};

    #[test]
    #[cfg_attr(
        not(feature = "grammar-rust"),
        ignore = "needs grammars not in this edition: rust"
    )]
    fn toggle_number_jump_persist_and_follow_edits() {
        let dir = std::env::temp_dir().join(format!("daedalus-bm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"m\"\n").unwrap();
        let src = "struct ThreadSolver;\nimpl ThreadSolver {\n    fn solve(&self) {\n        let x = 1;\n    }\n}\n";
        let main = dir.join("src/main.rs");
        std::fs::write(&main, src).unwrap();
        let mut s = AppState::default();
        s.apply(Command::OpenProject(dir.clone()));
        let root = s.project.root.clone().unwrap();
        s.apply(Command::OpenFile(root.join("src/main.rs")));
        let at = |s: &mut AppState, line: usize| {
            let idx = s
                .active_tab()
                .unwrap()
                .buffer
                .char_idx(crate::LineCol { line, col: 0 });
            s.apply(Command::Edit(EditorAction::SetCursor {
                char_idx: idx,
                extend: false,
            }));
        };

        at(&mut s, 3);
        s.apply(Command::Bookmark(BookmarkAction::ToggleNumbered(1)));
        assert_eq!(s.bookmarks[0].label, "ThreadSolver.solve");
        assert_eq!(s.bookmarks[0].digit, Some(1));
        at(&mut s, 5);
        s.apply(Command::Bookmark(BookmarkAction::Toggle));
        assert_eq!(s.bookmarks.len(), 2);
        assert!(file_path(&root).is_file(), "saved per project");

        // Inserting two lines above moves both bookmarks down.
        at(&mut s, 0);
        s.apply(Command::Edit(EditorAction::Insert("// a\n// b\n".into())));
        assert_eq!(
            s.bookmarks.iter().map(|b| b.line).collect::<Vec<_>>(),
            [5, 7]
        );

        // Ctrl+1 jumps back; reopening the project restores them.
        at(&mut s, 0);
        s.apply(Command::Bookmark(BookmarkAction::Jump(1)));
        assert_eq!(s.active_tab().unwrap().buffer.cursor_line_col().line, 5);
        s.apply(Command::SaveAll);
        s.apply(Command::OpenProject(dir.clone()));
        assert_eq!(s.bookmarks.len(), 2);
        assert_eq!(
            sorted(&s.bookmarks)[0],
            s.bookmarks.iter().position(|b| b.digit == Some(1)).unwrap()
        );

        // Toggle on a bookmarked line removes it; a missing digit reports.
        s.apply(Command::OpenFile(root.join("src/main.rs")));
        at(&mut s, 7);
        s.apply(Command::Bookmark(BookmarkAction::Toggle));
        assert_eq!(s.bookmarks.len(), 1);
        s.apply(Command::Bookmark(BookmarkAction::Jump(4)));
        assert!(s.status.error);
        s.apply(Command::Bookmark(BookmarkAction::ClearAll));
        assert!(!file_path(&root).exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
