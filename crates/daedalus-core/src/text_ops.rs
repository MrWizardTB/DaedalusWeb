//! Find / Replace / Go to Line in the active editor, and line operations
//! (duplicate, delete, move, sort, unique, trim, case, line endings).
//! Every change is one undo step.

use std::ops::Range;

use crate::buffer::{LineCol, LineEnding, TextBuffer};
use crate::state::AppState;

/// The find bar above the editor.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FindState {
    pub open: bool,
    /// Show the Replace row.
    pub replace: bool,
    /// Go to Line mode (the bar takes a line number).
    pub goto: bool,
    pub query: String,
    pub replacement: String,
    pub goto_text: String,
    pub match_case: bool,
    pub whole_word: bool,
    /// Matches in the active tab and which one is current (`None`: before
    /// the first). Refreshed on every change.
    pub matches: usize,
    pub current: Option<usize>,
    /// Bumped each time the bar is opened, so the UI focuses its field.
    pub focus: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FindAction {
    /// Ctrl+F (find) / Ctrl+H (replace): open, seeded with the selection.
    Open {
        replace: bool,
    },
    /// Ctrl+G.
    GoToLine,
    Close,
    Query(String),
    Replacement(String),
    ToggleCase,
    ToggleWord,
    Next,
    Prev,
    ReplaceOne,
    ReplaceAll,
    /// Go to Line: the text typed (`42` or `42:7`).
    GoTo(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineOp {
    Duplicate,
    Delete,
    MoveUp,
    MoveDown,
    SortAscending,
    SortDescending,
    RemoveDuplicates,
    TrimTrailing,
    UpperCase,
    LowerCase,
    /// Convert every line break.
    EndingsLf,
    EndingsCrLf,
}

impl LineOp {
    pub fn label(self) -> &'static str {
        match self {
            Self::Duplicate => "Duplicate Line",
            Self::Delete => "Delete Line",
            Self::MoveUp => "Move Line Up",
            Self::MoveDown => "Move Line Down",
            Self::SortAscending => "Sort Lines Ascending",
            Self::SortDescending => "Sort Lines Descending",
            Self::RemoveDuplicates => "Remove Duplicate Lines",
            Self::TrimTrailing => "Trim Trailing Spaces",
            Self::UpperCase => "UPPER CASE",
            Self::LowerCase => "lower case",
            Self::EndingsLf => "Line Endings: LF (Unix, macOS)",
            Self::EndingsCrLf => "Line Endings: CRLF (Windows)",
        }
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Every non-overlapping match of `query` in `text`, as char ranges.
pub fn find_all(text: &str, query: &str, match_case: bool, whole_word: bool) -> Vec<Range<usize>> {
    if query.is_empty() {
        return Vec::new();
    }
    let fold = |s: &str| -> Vec<char> {
        if match_case {
            s.chars().collect()
        } else {
            // Per-char lower-casing keeps indices aligned with `text`.
            s.chars()
                .map(|c| c.to_lowercase().next().unwrap_or(c))
                .collect()
        }
    };
    let hay = fold(text);
    let needle = fold(query);
    let n = needle.len();
    let mut out = Vec::new();
    let mut i = 0;
    while i + n <= hay.len() {
        if hay[i..i + n] == needle[..] {
            let ok = !whole_word
                || ((i == 0 || !is_word(hay[i - 1]))
                    && (i + n == hay.len() || !is_word(hay[i + n])));
            if ok {
                out.push(i..i + n);
                i += n;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// The whole lines the selection (or the caret) covers, as a line range.
fn covered_lines(b: &TextBuffer) -> Range<usize> {
    let rope = b.rope();
    let (start, end) = match b.selection() {
        Some(r) => {
            // A selection ending at the start of a line does not cover it.
            let end = if r.end > r.start
                && rope.char_to_line(r.end) > rope.char_to_line(r.start)
                && r.end == rope.line_to_char(rope.char_to_line(r.end))
            {
                r.end - 1
            } else {
                r.end
            };
            (r.start, end)
        }
        None => (b.cursor(), b.cursor()),
    };
    rope.char_to_line(start)..rope.char_to_line(end.min(rope.len_chars())) + 1
}

/// Lines `range` without their line breaks, and whether the last one had one.
fn take_lines(b: &TextBuffer, range: &Range<usize>) -> (Vec<String>, bool) {
    let rope = b.rope();
    let lines: Vec<String> = range
        .clone()
        .map(|l| b.line_content(l).to_string())
        .collect();
    let last = range.end - 1;
    let had_break = last + 1 < rope.len_lines()
        && rope.line(last).len_chars() > b.line_content(last).len_chars();
    (lines, had_break)
}

fn line_span(b: &TextBuffer, range: &Range<usize>) -> Range<usize> {
    let rope = b.rope();
    let start = rope.line_to_char(range.start);
    let end = if range.end >= rope.len_lines() {
        rope.len_chars()
    } else {
        rope.line_to_char(range.end)
    };
    start..end
}

/// Apply `op` to `b`. Returns a message for the status bar, if any.
pub fn apply_line_op(b: &mut TextBuffer, op: LineOp) -> Option<String> {
    let eol = b.line_ending().as_str();
    let range = covered_lines(b);
    match op {
        LineOp::EndingsLf | LineOp::EndingsCrLf => {
            let target = if op == LineOp::EndingsLf {
                LineEnding::Lf
            } else {
                LineEnding::CrLf
            };
            let text = b.rope().to_string().replace("\r\n", "\n");
            let text = if target == LineEnding::CrLf {
                text.replace('\n', "\r\n")
            } else {
                text
            };
            b.convert_line_endings(target, &text);
            return Some(format!("Line endings: {}", target.label()));
        }
        _ => {}
    }
    let span = line_span(b, &range);
    let (mut lines, had_break) = take_lines(b, &range);
    let caret_line = b.cursor_line_col();
    let join = |lines: &[String]| {
        let mut s = lines.join(eol);
        if had_break {
            s.push_str(eol);
        }
        s
    };
    let (text, new_caret_line) = match op {
        LineOp::Duplicate => {
            let mut doubled = lines.clone();
            doubled.extend(lines.iter().cloned());
            let mut s = doubled.join(eol);
            if had_break {
                s.push_str(eol);
            }
            (s, caret_line.line + lines.len())
        }
        LineOp::Delete => {
            // Remove the lines and their break (or the break before the last line).
            let rope = b.rope();
            let mut r = span.clone();
            if !had_break && range.start > 0 {
                let prev_end = rope.line_to_char(range.start);
                let prev_break = rope.line(range.start - 1).len_chars()
                    - b.line_content(range.start - 1).len_chars();
                r.start = prev_end - prev_break;
            }
            b.replace_ranges(vec![(r, String::new())]);
            let line = range.start.min(b.len_lines().saturating_sub(1));
            let at = b.rope().line_to_char(line);
            b.set_cursor(at, false);
            return None;
        }
        LineOp::MoveUp | LineOp::MoveDown => {
            let up = op == LineOp::MoveUp;
            if (up && range.start == 0) || (!up && range.end >= b.len_lines()) {
                return None;
            }
            let other = if up { range.start - 1 } else { range.end };
            let both = if up {
                other..range.end
            } else {
                range.start..other + 1
            };
            let span = line_span(b, &both);
            let (mut all, had_break) = take_lines(b, &both);
            if up {
                all.rotate_left(1);
            } else {
                all.rotate_right(1);
            }
            let mut s = all.join(eol);
            if had_break {
                s.push_str(eol);
            }
            b.replace_ranges(vec![(span, s)]);
            let line = if up {
                caret_line.line - 1
            } else {
                caret_line.line + 1
            };
            let at = b.char_idx(LineCol {
                line,
                col: caret_line.col,
            });
            b.set_cursor(at, false);
            return None;
        }
        LineOp::SortAscending | LineOp::SortDescending => {
            if range.len() < 2 {
                return Some("Select the lines to sort".into());
            }
            lines.sort();
            if op == LineOp::SortDescending {
                lines.reverse();
            }
            (join(&lines), caret_line.line)
        }
        LineOp::RemoveDuplicates => {
            if range.len() < 2 {
                return Some("Select the lines to check".into());
            }
            let before = lines.len();
            let mut seen = std::collections::HashSet::new();
            lines.retain(|l| seen.insert(l.clone()));
            let removed = before - lines.len();
            let s = join(&lines);
            b.replace_ranges(vec![(span, s)]);
            return Some(format!(
                "Removed {removed} duplicate line{}",
                if removed == 1 { "" } else { "s" }
            ));
        }
        LineOp::TrimTrailing => {
            for l in &mut lines {
                l.truncate(l.trim_end_matches([' ', '\t']).len());
            }
            (join(&lines), caret_line.line)
        }
        LineOp::UpperCase | LineOp::LowerCase => {
            let upper = op == LineOp::UpperCase;
            let conv = |s: &str| {
                if upper {
                    s.to_uppercase()
                } else {
                    s.to_lowercase()
                }
            };
            if let Some(sel) = b.selection() {
                let text = conv(&b.rope().slice(sel.clone()).to_string());
                // Case changes can change length (ß → SS); reselect the result.
                let start = sel.start;
                let len = text.chars().count();
                b.replace_ranges(vec![(sel, text)]);
                b.set_cursor(start, false);
                b.set_cursor(start + len, true);
            } else {
                let lc = caret_line;
                let line = conv(&lines.join(eol));
                b.replace_ranges(vec![(
                    span,
                    if had_break {
                        format!("{line}{eol}")
                    } else {
                        line
                    },
                )]);
                let at = b.char_idx(lc);
                b.set_cursor(at, false);
            }
            return None;
        }
        LineOp::EndingsLf | LineOp::EndingsCrLf => unreachable!(),
    };
    if b.rope().slice(span.clone()) == text.as_str() {
        return None;
    }
    b.replace_ranges(vec![(span, text)]);
    let line = new_caret_line.min(b.len_lines().saturating_sub(1));
    let at = b.char_idx(LineCol {
        line,
        col: caret_line.col,
    });
    b.set_cursor(at, false);
    None
}

/// `42` or `42:7` (one-based) → zero-based line and column.
pub fn parse_goto(s: &str) -> Option<(usize, usize)> {
    let mut it = s.trim().splitn(2, [':', ',']);
    let line: usize = it.next()?.trim().parse().ok()?;
    let col: usize = match it.next() {
        Some(c) => c.trim().parse().ok()?,
        None => 1,
    };
    (line > 0).then(|| (line - 1, col.saturating_sub(1)))
}

impl AppState {
    fn refresh_matches(&mut self) {
        let f = &mut self.find;
        let Some(tab) = self.active_editor.and_then(|i| self.editors.get(i)) else {
            f.matches = 0;
            f.current = None;
            return;
        };
        let text = tab.buffer.rope().to_string();
        let all = find_all(&text, &f.query, f.match_case, f.whole_word);
        f.matches = all.len();
        let caret = tab
            .buffer
            .selection()
            .map_or(tab.buffer.cursor(), |r| r.start);
        f.current = all
            .iter()
            .position(|r| r.start == caret && tab.buffer.selection() == Some(r.clone()));
    }

    /// Select the next (or previous) match after the caret, wrapping.
    fn jump(&mut self, forward: bool) {
        let Some(i) = self.active_editor else { return };
        let (query, case, word) = (
            self.find.query.clone(),
            self.find.match_case,
            self.find.whole_word,
        );
        let Some(tab) = self.editors.get_mut(i) else {
            return;
        };
        let text = tab.buffer.rope().to_string();
        let all = find_all(&text, &query, case, word);
        if all.is_empty() {
            self.find.matches = 0;
            self.find.current = None;
            if !query.is_empty() {
                self.report(format!("\"{query}\" not found"), false);
            }
            return;
        }
        let (from, to) = match tab.buffer.selection() {
            Some(r) => (r.start, r.end),
            None => (tab.buffer.cursor(), tab.buffer.cursor()),
        };
        let pick = if forward {
            all.iter().position(|r| r.start >= to).unwrap_or(0)
        } else {
            all.iter()
                .rposition(|r| r.start < from)
                .unwrap_or(all.len() - 1)
        };
        let r = all[pick].clone();
        tab.buffer.set_cursor(r.start, false);
        tab.buffer.set_cursor(r.end, true);
        self.find.matches = all.len();
        self.find.current = Some(pick);
    }

    pub(crate) fn find_action(&mut self, action: FindAction) {
        match action {
            FindAction::Open { replace } => {
                let seed = self
                    .active_editor
                    .and_then(|i| self.editors.get(i))
                    .and_then(|t| t.buffer.selected_text())
                    .filter(|s| !s.contains('\n') && !s.is_empty());
                self.find.open = true;
                self.find.focus += 1;
                self.find.goto = false;
                self.find.replace = replace;
                if let Some(s) = seed {
                    self.find.query = s;
                }
                self.refresh_matches();
            }
            FindAction::GoToLine => {
                self.find.open = true;
                self.find.focus += 1;
                self.find.goto = true;
                self.find.goto_text.clear();
            }
            FindAction::Close => self.find.open = false,
            FindAction::Query(q) => {
                self.find.query = q;
                // Search as you type, from where the selection starts.
                if let Some(t) = self.active_editor.and_then(|i| self.editors.get_mut(i))
                    && let Some(r) = t.buffer.selection()
                {
                    t.buffer.set_cursor(r.start, false);
                }
                self.jump(true);
            }
            FindAction::Replacement(r) => self.find.replacement = r,
            FindAction::ToggleCase => {
                self.find.match_case = !self.find.match_case;
                self.refresh_matches();
            }
            FindAction::ToggleWord => {
                self.find.whole_word = !self.find.whole_word;
                self.refresh_matches();
            }
            FindAction::Next => self.jump(true),
            FindAction::Prev => self.jump(false),
            FindAction::ReplaceOne => {
                let (query, case, word, with) = (
                    self.find.query.clone(),
                    self.find.match_case,
                    self.find.whole_word,
                    self.find.replacement.clone(),
                );
                if let Some(t) = self.active_editor.and_then(|i| self.editors.get_mut(i))
                    && let Some(sel) = t.buffer.selection()
                {
                    let text = t.buffer.rope().to_string();
                    if find_all(&text, &query, case, word).contains(&sel) {
                        let start = sel.start;
                        t.buffer.replace_ranges(vec![(sel, with.clone())]);
                        t.buffer.set_cursor(start + with.chars().count(), false);
                    }
                }
                self.jump(true);
            }
            FindAction::ReplaceAll => {
                let f = self.find.clone();
                let Some(t) = self.active_editor.and_then(|i| self.editors.get_mut(i)) else {
                    return;
                };
                let text = t.buffer.rope().to_string();
                let all = find_all(&text, &f.query, f.match_case, f.whole_word);
                let n = all.len();
                t.buffer.replace_ranges(
                    all.into_iter()
                        .map(|r| (r, f.replacement.clone()))
                        .collect(),
                );
                self.refresh_matches();
                self.report(
                    format!("Replaced {n} occurrence{}", if n == 1 { "" } else { "s" }),
                    false,
                );
            }
            FindAction::GoTo(s) => {
                self.find.goto_text = s.clone();
                let Some((line, col)) = parse_goto(&s) else {
                    return;
                };
                if let Some(t) = self.active_editor.and_then(|i| self.editors.get_mut(i)) {
                    let line = line.min(t.buffer.len_lines().saturating_sub(1));
                    let col = col.min(t.buffer.line_len(line));
                    let at = t.buffer.char_idx(LineCol { line, col });
                    t.buffer.set_cursor(at, false);
                }
            }
        }
    }

    pub(crate) fn line_op(&mut self, op: LineOp) {
        let Some(t) = self.active_editor.and_then(|i| self.editors.get_mut(i)) else {
            return;
        };
        if let Some(msg) = apply_line_op(&mut t.buffer, op) {
            self.report(msg, false);
        }
        if self.find.open {
            self.refresh_matches();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buf(text: &str, caret: usize) -> TextBuffer {
        let mut b = TextBuffer::from_text(text);
        b.set_cursor(caret, false);
        b
    }

    #[test]
    fn finding() {
        assert_eq!(
            find_all("Cat cat cAT", "cat", false, false),
            vec![0..3, 4..7, 8..11]
        );
        assert_eq!(find_all("Cat cat cAT", "cat", true, false), vec![4..7]);
        assert_eq!(
            find_all("cat concat cat_x cat", "cat", true, true),
            vec![0..3, 17..20]
        );
        assert_eq!(find_all("aaaa", "aa", true, false), vec![0..2, 2..4]);
        assert_eq!(find_all("é é", "É", false, false), vec![0..1, 2..3]);
        assert!(find_all("abc", "", false, false).is_empty());
    }

    #[test]
    fn goto_parsing() {
        assert_eq!(parse_goto("42"), Some((41, 0)));
        assert_eq!(parse_goto(" 3:7 "), Some((2, 6)));
        assert_eq!(parse_goto("0"), None);
        assert_eq!(parse_goto("x"), None);
    }

    #[test]
    fn line_operations() {
        let mut b = buf("a\nb\nc\n", 2);
        apply_line_op(&mut b, LineOp::Duplicate);
        assert_eq!(b.rope().to_string(), "a\nb\nb\nc\n");
        b.undo();
        assert_eq!(b.rope().to_string(), "a\nb\nc\n");

        let mut b = buf("a\nb\nc", 4);
        apply_line_op(&mut b, LineOp::Delete);
        assert_eq!(b.rope().to_string(), "a\nb");
        let mut b = buf("a\nb\nc\n", 0);
        apply_line_op(&mut b, LineOp::Delete);
        assert_eq!(b.rope().to_string(), "b\nc\n");

        let mut b = buf("one\ntwo\nthree\n", 5);
        apply_line_op(&mut b, LineOp::MoveUp);
        assert_eq!(b.rope().to_string(), "two\none\nthree\n");
        assert_eq!(b.cursor_line_col().line, 0);
        apply_line_op(&mut b, LineOp::MoveDown);
        apply_line_op(&mut b, LineOp::MoveDown);
        assert_eq!(b.rope().to_string(), "one\nthree\ntwo\n");

        let mut b = TextBuffer::from_text("c\na\nb\na\n");
        b.select_all();
        apply_line_op(&mut b, LineOp::SortAscending);
        assert_eq!(b.rope().to_string(), "a\na\nb\nc\n");
        b.select_all();
        let msg = apply_line_op(&mut b, LineOp::RemoveDuplicates);
        assert_eq!(b.rope().to_string(), "a\nb\nc\n");
        assert_eq!(msg.as_deref(), Some("Removed 1 duplicate line"));

        let mut b = TextBuffer::from_text("x  \ny\t\n");
        b.select_all();
        apply_line_op(&mut b, LineOp::TrimTrailing);
        assert_eq!(b.rope().to_string(), "x\ny\n");

        let mut b = buf("Hello World", 0);
        b.set_cursor(6, false);
        b.set_cursor(11, true);
        apply_line_op(&mut b, LineOp::UpperCase);
        assert_eq!(b.rope().to_string(), "Hello WORLD");
        assert_eq!(b.selection(), Some(6..11));
        b.set_cursor(0, false);
        apply_line_op(&mut b, LineOp::LowerCase);
        assert_eq!(b.rope().to_string(), "hello world");

        let mut b = TextBuffer::from_text("a\nb\n");
        apply_line_op(&mut b, LineOp::EndingsCrLf);
        assert_eq!(b.rope().to_string(), "a\r\nb\r\n");
        assert_eq!(b.line_ending(), LineEnding::CrLf);
        apply_line_op(&mut b, LineOp::EndingsLf);
        assert_eq!(b.rope().to_string(), "a\nb\n");
    }

    #[test]
    fn find_and_replace_in_the_active_tab() {
        let mut s = AppState::default();
        s.editors.push(crate::state::EditorTab::new(
            "t.txt",
            None,
            TextBuffer::from_text("foo bar foo\nfoo"),
        ));
        s.active_editor = Some(0);
        s.find_action(FindAction::Open { replace: true });
        s.find_action(FindAction::Query("foo".into()));
        assert_eq!(s.find.matches, 3);
        assert_eq!(s.editors[0].buffer.selection(), Some(0..3));
        s.find_action(FindAction::Next);
        assert_eq!(s.editors[0].buffer.selection(), Some(8..11));
        s.find_action(FindAction::Prev);
        assert_eq!(s.editors[0].buffer.selection(), Some(0..3));
        s.find_action(FindAction::Replacement("baz".into()));
        s.find_action(FindAction::ReplaceOne);
        assert_eq!(s.editors[0].buffer.rope().to_string(), "baz bar foo\nfoo");
        s.find_action(FindAction::ReplaceAll);
        assert_eq!(s.editors[0].buffer.rope().to_string(), "baz bar baz\nbaz");
        s.editors[0].buffer.undo();
        assert_eq!(s.editors[0].buffer.rope().to_string(), "baz bar foo\nfoo");
        s.find_action(FindAction::GoTo("2:2".into()));
        assert_eq!(s.editors[0].buffer.cursor_line_col().line, 1);
        assert_eq!(s.editors[0].buffer.cursor_line_col().col, 1);
    }
}
