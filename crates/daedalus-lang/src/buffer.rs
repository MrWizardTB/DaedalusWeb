//! Editor text buffer backed by a [`ropey::Rope`].
//!
//! Text is never stored as a `Vec<String>` of lines: every query goes through the
//! rope, and callers get [`RopeSlice`]s back. Positions are char indices into the
//! rope unless a method says otherwise.

use std::io;
use std::ops::Range;

use ropey::{Rope, RopeSlice};

/// Line ending style detected in (and written back to) a buffer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineEnding {
    #[default]
    Lf,
    CrLf,
}

impl LineEnding {
    pub fn label(self) -> &'static str {
        match self {
            Self::Lf => "LF",
            Self::CrLf => "CRLF",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
        }
    }
}

/// Zero-based line / column (column counted in chars).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct LineCol {
    pub line: usize,
    pub col: usize,
}

/// Row / byte-column position, as tree-sitter wants it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextPoint {
    pub row: usize,
    /// Byte offset within the row.
    pub column: usize,
}

/// One raw edit in byte coordinates, for incremental re-parsing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ByteEdit {
    pub start_byte: usize,
    pub old_end_byte: usize,
    pub new_end_byte: usize,
    pub start: TextPoint,
    pub old_end: TextPoint,
    pub new_end: TextPoint,
}

#[derive(Clone, Debug)]
struct Change {
    at: usize,
    removed: String,
    inserted: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditKind {
    Typing,
    Deleting,
    Other,
}

#[derive(Clone, Debug)]
struct Transaction {
    changes: Vec<Change>,
    cursor_before: usize,
    cursor_after: usize,
    kind: EditKind,
}

const UNDO_LIMIT: usize = 1000;

#[derive(Clone, Debug, Default)]
struct History {
    undo: Vec<Transaction>,
    redo: Vec<Transaction>,
    /// Changes recorded by the transaction in progress.
    pending: Vec<Change>,
    /// Set while undoing/redoing, so replayed edits are not recorded.
    replaying: bool,
    /// The next edit starts a new undo group.
    group_broken: bool,
}

#[derive(Clone, Debug)]
pub struct TextBuffer {
    rope: Rope,
    /// Caret position (char index).
    cursor: usize,
    /// Selection anchor; the selection is `anchor..cursor` (in either order).
    anchor: Option<usize>,
    /// Column the caret wants to be in when moving vertically.
    preferred_col: Option<usize>,
    line_ending: LineEnding,
    /// Bumped on every edit, so caches (highlighting, LSP sync) can invalidate.
    version: u64,
    saved_version: u64,
    history: History,
    /// Raw edits not yet consumed by the syntax tree.
    edits: Vec<ByteEdit>,
}

impl Default for TextBuffer {
    fn default() -> Self {
        Self::from_text("")
    }
}

impl TextBuffer {
    pub fn from_text(text: &str) -> Self {
        let rope = Rope::from_str(text);
        let line_ending = detect_line_ending(&rope);
        Self::with_rope(rope, line_ending)
    }

    fn with_rope(rope: Rope, line_ending: LineEnding) -> Self {
        Self {
            rope,
            cursor: 0,
            anchor: None,
            preferred_col: None,
            line_ending,
            version: 0,
            saved_version: 0,
            history: History::default(),
            edits: Vec::new(),
        }
    }

    pub fn from_reader(reader: impl io::Read) -> io::Result<Self> {
        let rope = Rope::from_reader(reader)?;
        let line_ending = detect_line_ending(&rope);
        Ok(Self::with_rope(rope, line_ending))
    }

    pub fn write_to(&self, writer: impl io::Write) -> io::Result<()> {
        self.rope.write_to(writer)
    }

    pub fn rope(&self) -> &Rope {
        &self.rope
    }

    pub fn len_chars(&self) -> usize {
        self.rope.len_chars()
    }

    /// Number of lines, counting a trailing empty line after a final newline.
    pub fn len_lines(&self) -> usize {
        self.rope.len_lines()
    }

    /// Line `idx` including its line break, if any.
    pub fn line(&self, idx: usize) -> RopeSlice<'_> {
        self.rope.line(idx)
    }

    /// Line `idx` without its trailing `\n` / `\r\n`.
    pub fn line_content(&self, idx: usize) -> RopeSlice<'_> {
        let line = self.rope.line(idx);
        let mut end = line.len_chars();
        if end > 0 && line.char(end - 1) == '\n' {
            end -= 1;
            if end > 0 && line.char(end - 1) == '\r' {
                end -= 1;
            }
        }
        line.slice(..end)
    }

    pub fn line_len(&self, idx: usize) -> usize {
        self.line_content(idx).len_chars()
    }

    pub fn line_ending(&self) -> LineEnding {
        self.line_ending
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn is_dirty(&self) -> bool {
        self.version != self.saved_version
    }

    pub fn mark_saved(&mut self) {
        self.saved_version = self.version;
    }

    // ---- positions ---------------------------------------------------------

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// The bracket next to the caret and its partner, as char indices
    /// (the char at the caret first, then the one before it). Plain
    /// counting: brackets inside strings and comments are not skipped.
    /// Scans at most 50 000 chars each way.
    pub fn bracket_pair(&self) -> Option<(usize, usize)> {
        const LIMIT: usize = 50_000;
        let len = self.rope.len_chars();
        let at = |i: usize| (i < len).then(|| self.rope.char(i));
        let candidates = [Some(self.cursor), self.cursor.checked_sub(1)];
        for i in candidates.into_iter().flatten() {
            let Some(c) = at(i) else { continue };
            let (open, close, forward) = match c {
                '(' => ('(', ')', true),
                '[' => ('[', ']', true),
                '{' => ('{', '}', true),
                ')' => ('(', ')', false),
                ']' => ('[', ']', false),
                '}' => ('{', '}', false),
                _ => continue,
            };
            let mut depth = 0usize;
            if forward {
                for (j, ch) in self.rope.chars_at(i).enumerate().take(LIMIT) {
                    if ch == open {
                        depth += 1;
                    } else if ch == close {
                        depth -= 1;
                        if depth == 0 {
                            return Some((i, i + j));
                        }
                    }
                }
            } else {
                let mut it = self.rope.chars_at(i + 1);
                for j in 0..LIMIT.min(i + 1) {
                    let Some(ch) = it.prev() else { break };
                    if ch == close {
                        depth += 1;
                    } else if ch == open {
                        depth -= 1;
                        if depth == 0 {
                            return Some((i - j, i));
                        }
                    }
                }
            }
            return None;
        }
        None
    }

    pub fn cursor_line_col(&self) -> LineCol {
        self.line_col(self.cursor)
    }

    pub fn line_col(&self, char_idx: usize) -> LineCol {
        let char_idx = char_idx.min(self.len_chars());
        let line = self.rope.char_to_line(char_idx);
        LineCol {
            line,
            col: char_idx - self.rope.line_to_char(line),
        }
    }

    /// Char index of `pos`, clamping line and column into range.
    pub fn char_idx(&self, pos: LineCol) -> usize {
        let line = pos.line.min(self.len_lines().saturating_sub(1));
        self.rope.line_to_char(line) + pos.col.min(self.line_len(line))
    }

    pub fn selection(&self) -> Option<Range<usize>> {
        let anchor = self.anchor?;
        (anchor != self.cursor).then(|| anchor.min(self.cursor)..anchor.max(self.cursor))
    }

    pub fn selected_text(&self) -> Option<String> {
        self.selection().map(|r| self.rope.slice(r).to_string())
    }

    /// Place the caret. With `extend`, the selection grows from the current anchor.
    pub fn set_cursor(&mut self, char_idx: usize, extend: bool) {
        self.history.group_broken = true;
        self.place_cursor(char_idx, extend);
    }

    fn place_cursor(&mut self, char_idx: usize, extend: bool) {
        let char_idx = char_idx.min(self.len_chars());
        if extend {
            self.anchor.get_or_insert(self.cursor);
        } else {
            self.anchor = None;
        }
        self.cursor = char_idx;
        self.preferred_col = None;
    }

    pub fn select_all(&mut self) {
        self.anchor = Some(0);
        self.cursor = self.len_chars();
    }

    // ---- caret movement ----------------------------------------------------

    pub fn move_left(&mut self, extend: bool) {
        if !extend && let Some(sel) = self.selection() {
            return self.set_cursor(sel.start, false);
        }
        self.set_cursor(self.cursor.saturating_sub(1), extend);
    }

    pub fn move_right(&mut self, extend: bool) {
        if !extend && let Some(sel) = self.selection() {
            return self.set_cursor(sel.end, false);
        }
        self.set_cursor(self.cursor + 1, extend);
    }

    pub fn move_vertical(&mut self, delta: isize, extend: bool) {
        let pos = self.cursor_line_col();
        let want_col = self.preferred_col.unwrap_or(pos.col);
        let last = self.len_lines().saturating_sub(1) as isize;
        let line = (pos.line as isize + delta).clamp(0, last) as usize;
        let target = self.char_idx(LineCol {
            line,
            col: want_col,
        });
        self.set_cursor(target, extend);
        self.preferred_col = Some(want_col);
    }

    pub fn move_line_start(&mut self, extend: bool) {
        let line = self.cursor_line_col().line;
        // Smart home: first non-blank, then column 0.
        let content = self.line_content(line);
        let indent = content.chars().take_while(|c| c.is_whitespace()).count();
        let col = if self.cursor_line_col().col == indent {
            0
        } else {
            indent
        };
        self.set_cursor(self.char_idx(LineCol { line, col }), extend);
    }

    pub fn move_line_end(&mut self, extend: bool) {
        let line = self.cursor_line_col().line;
        self.set_cursor(
            self.char_idx(LineCol {
                line,
                col: usize::MAX,
            }),
            extend,
        );
    }

    pub fn move_word(&mut self, forward: bool, extend: bool) {
        let len = self.len_chars();
        let is_word = |c: char| c.is_alphanumeric() || c == '_';
        let mut i = self.cursor;
        if forward {
            while i < len && !is_word(self.rope.char(i)) {
                i += 1;
            }
            while i < len && is_word(self.rope.char(i)) {
                i += 1;
            }
        } else {
            while i > 0 && !is_word(self.rope.char(i - 1)) {
                i -= 1;
            }
            while i > 0 && is_word(self.rope.char(i - 1)) {
                i -= 1;
            }
        }
        self.set_cursor(i, extend);
    }

    /// Select the word (or run of other non-space chars) around `char_idx`.
    pub fn select_word_at(&mut self, char_idx: usize) {
        let len = self.len_chars();
        let idx = char_idx.min(len);
        let class = |c: char| {
            if c.is_alphanumeric() || c == '_' {
                0
            } else if c.is_whitespace() {
                1
            } else {
                2
            }
        };
        let probe = if idx < len {
            idx
        } else {
            idx.saturating_sub(1)
        };
        if len == 0 || self.rope.char(probe) == '\n' {
            return self.set_cursor(idx, false);
        }
        let k = class(self.rope.char(probe));
        let mut start = probe;
        while start > 0
            && class(self.rope.char(start - 1)) == k
            && self.rope.char(start - 1) != '\n'
        {
            start -= 1;
        }
        let mut end = probe;
        while end < len && class(self.rope.char(end)) == k && self.rope.char(end) != '\n' {
            end += 1;
        }
        self.set_cursor(start, false);
        self.place_cursor(end, true);
    }

    // ---- raw edits ---------------------------------------------------------

    fn byte_point(&self, byte: usize) -> TextPoint {
        let row = self.rope.byte_to_line(byte);
        TextPoint {
            row,
            column: byte - self.rope.line_to_byte(row),
        }
    }

    /// Insert `text` at a char index. Low level: does not move the caret.
    pub fn insert(&mut self, char_idx: usize, text: &str) {
        if text.is_empty() {
            return;
        }
        let at = char_idx.min(self.len_chars());
        let start_byte = self.rope.char_to_byte(at);
        let start = self.byte_point(start_byte);
        self.rope.insert(at, text);
        let new_end_byte = start_byte + text.len();
        self.edits.push(ByteEdit {
            start_byte,
            old_end_byte: start_byte,
            new_end_byte,
            start,
            old_end: start,
            new_end: self.byte_point(new_end_byte),
        });
        if !self.history.replaying {
            self.history.pending.push(Change {
                at,
                removed: String::new(),
                inserted: text.to_owned(),
            });
        }
        self.version += 1;
    }

    /// Remove a char range. Low level: does not move the caret.
    pub fn remove(&mut self, range: Range<usize>) {
        let end = range.end.min(self.len_chars());
        let start = range.start.min(end);
        if start == end {
            return;
        }
        let start_byte = self.rope.char_to_byte(start);
        let old_end_byte = self.rope.char_to_byte(end);
        let start_pt = self.byte_point(start_byte);
        let old_end = self.byte_point(old_end_byte);
        if !self.history.replaying {
            self.history.pending.push(Change {
                at: start,
                removed: self.rope.slice(start..end).to_string(),
                inserted: String::new(),
            });
        }
        self.rope.remove(start..end);
        self.edits.push(ByteEdit {
            start_byte,
            old_end_byte,
            new_end_byte: start_byte,
            start: start_pt,
            old_end,
            new_end: start_pt,
        });
        self.version += 1;
    }

    /// Raw edits since the last call (consumed by the syntax tree).
    pub fn take_edits(&mut self) -> Vec<ByteEdit> {
        std::mem::take(&mut self.edits)
    }

    // ---- undo ----------------------------------------------------------------

    /// Run `f` as one undoable step; consecutive typing / deleting merge.
    fn transact(&mut self, kind: EditKind, f: impl FnOnce(&mut Self)) {
        let before = self.cursor;
        self.history.pending.clear();
        f(self);
        let changes = std::mem::take(&mut self.history.pending);
        if changes.is_empty() {
            return;
        }
        let h = &mut self.history;
        h.redo.clear();
        let merge = !h.group_broken
            && kind != EditKind::Other
            && h.undo.last().is_some_and(|t| t.kind == kind);
        if merge && let Some(t) = h.undo.last_mut() {
            t.changes.extend(changes);
            t.cursor_after = self.cursor;
        } else {
            h.undo.push(Transaction {
                changes,
                cursor_before: before,
                cursor_after: self.cursor,
                kind,
            });
            if h.undo.len() > UNDO_LIMIT {
                h.undo.remove(0);
            }
        }
        h.group_broken = false;
    }

    pub fn can_redo(&self) -> bool {
        !self.history.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(t) = self.history.undo.pop() else {
            return false;
        };
        self.history.replaying = true;
        for c in t.changes.iter().rev() {
            self.remove(c.at..c.at + c.inserted.chars().count());
            self.insert(c.at, &c.removed);
        }
        self.history.replaying = false;
        self.set_cursor(t.cursor_before, false);
        self.history.redo.push(t);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(t) = self.history.redo.pop() else {
            return false;
        };
        self.history.replaying = true;
        for c in &t.changes {
            self.remove(c.at..c.at + c.removed.chars().count());
            self.insert(c.at, &c.inserted);
        }
        self.history.replaying = false;
        self.set_cursor(t.cursor_after, false);
        self.history.undo.push(t);
        true
    }

    // ---- editing commands (each is one undo step) --------------------------

    /// Replace the whole text (Diff › Revert, external reload) as one undo
    /// step, keeping the caret's line where possible.
    pub fn replace_all(&mut self, text: &str) {
        if self.rope == text {
            return;
        }
        let line = self.cursor_line_col().line;
        self.transact(EditKind::Other, |b| {
            let len = b.len_chars();
            b.remove(0..len);
            b.insert(0, text);
            let line = line.min(b.len_lines().saturating_sub(1));
            let at = b.rope.line_to_char(line);
            b.place_cursor(at, false);
        });
    }

    /// Edit › Line Endings: replace the text with `text` (the same text with
    /// its breaks converted) and write `ending` from now on. One undo step.
    pub fn convert_line_endings(&mut self, ending: LineEnding, text: &str) {
        self.replace_all(text);
        self.line_ending = ending;
    }

    /// Replace non-overlapping char ranges (Rename Symbol) as one undo
    /// step. The caret keeps its place relative to the text around it.
    pub fn replace_ranges(&mut self, mut edits: Vec<(Range<usize>, String)>) {
        if edits.is_empty() {
            return;
        }
        edits.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
        let mut caret = self.cursor;
        self.transact(EditKind::Other, |b| {
            for (r, text) in &edits {
                let len = b.len_chars();
                let r = r.start.min(len)..r.end.min(len).max(r.start.min(len));
                let new_len = text.chars().count();
                b.remove(r.clone());
                b.insert(r.start, text);
                if r.end <= caret {
                    caret = caret - (r.end - r.start) + new_len;
                } else if r.start < caret {
                    caret = r.start + (caret - r.start).min(new_len);
                }
            }
            b.place_cursor(caret.min(b.len_chars()), false);
        });
    }

    /// Save-time cleanup as one undo step: strip trailing spaces and tabs
    /// (not on the caret's line, so typing there is undisturbed) and end the
    /// text with a line break. Returns whether anything changed.
    pub fn tidy_for_save(&mut self, trim: bool, final_newline: bool) -> bool {
        let caret_line = self.rope.char_to_line(self.cursor.min(self.len_chars()));
        let mut cuts: Vec<Range<usize>> = Vec::new();
        if trim {
            for l in 0..self.rope.len_lines() {
                if l == caret_line {
                    continue;
                }
                let line = self.rope.line(l);
                let start = self.rope.line_to_char(l);
                let mut end = line.len_chars();
                while end > 0 && matches!(line.char(end - 1), '\n' | '\r') {
                    end -= 1;
                }
                let mut s = end;
                while s > 0 && matches!(line.char(s - 1), ' ' | '\t') {
                    s -= 1;
                }
                if s < end {
                    cuts.push(start + s..start + end);
                }
            }
        }
        let n = self.len_chars();
        let add_nl = final_newline && n > 0 && self.rope.char(n - 1) != '\n';
        if cuts.is_empty() && !add_nl {
            return false;
        }
        let shift = |pos: usize| -> usize {
            pos - cuts
                .iter()
                .filter(|r| r.end <= pos)
                .map(|r| r.end - r.start)
                .sum::<usize>()
        };
        let (cursor, anchor) = (shift(self.cursor), self.anchor.map(shift));
        self.transact(EditKind::Other, |b| {
            for r in cuts.iter().rev() {
                b.remove(r.clone());
            }
            if add_nl {
                let end = b.len_chars();
                b.insert(end, b.line_ending.as_str());
            }
            b.cursor = cursor.min(b.len_chars());
            b.anchor = anchor.map(|a| a.min(b.len_chars()));
        });
        true
    }

    /// Replace the selection (if any) with `text` and move the caret after it.
    pub fn insert_at_cursor(&mut self, text: &str) {
        let single = text.chars().count() == 1 && !text.contains('\n');
        let kind = if single && self.selection().is_none() {
            EditKind::Typing
        } else {
            EditKind::Other
        };
        self.transact(kind, |b| {
            let at = b.delete_selection_raw().unwrap_or(b.cursor);
            b.insert(at, text);
            b.place_cursor(at + text.chars().count(), false);
        });
        // A space ends the word: the next word is its own undo step.
        if text.chars().all(char::is_whitespace) {
            self.history.group_broken = true;
        }
    }

    /// Insert a newline, carrying over the current line's indentation.
    pub fn insert_newline(&mut self) {
        let line = self.cursor_line_col().line;
        let indent: String = self
            .line_content(line)
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        let text = format!("{}{indent}", self.line_ending.as_str());
        self.insert_at_cursor(&text);
        self.history.group_broken = true;
    }

    pub fn backspace(&mut self) {
        let kind = if self.selection().is_some() {
            EditKind::Other
        } else {
            EditKind::Deleting
        };
        self.transact(kind, |b| {
            if b.delete_selection_raw().is_some() || b.cursor == 0 {
                return;
            }
            let start = b.cursor - 1;
            // Treat "\r\n" as one unit.
            let start = if start > 0 && b.rope.char(start) == '\n' && b.rope.char(start - 1) == '\r'
            {
                start - 1
            } else {
                start
            };
            b.remove(start..b.cursor);
            b.place_cursor(start, false);
        });
    }

    pub fn delete_forward(&mut self) {
        let kind = if self.selection().is_some() {
            EditKind::Other
        } else {
            EditKind::Deleting
        };
        self.transact(kind, |b| {
            if b.delete_selection_raw().is_some() || b.cursor >= b.len_chars() {
                return;
            }
            let end = if b.rope.char(b.cursor) == '\r'
                && b.cursor + 1 < b.len_chars()
                && b.rope.char(b.cursor + 1) == '\n'
            {
                b.cursor + 2
            } else {
                b.cursor + 1
            };
            b.remove(b.cursor..end);
        });
    }

    /// Delete the selection as its own undo step, returning where it started.
    pub fn delete_selection(&mut self) -> Option<usize> {
        let mut at = None;
        self.transact(EditKind::Other, |b| at = b.delete_selection_raw());
        at
    }

    fn delete_selection_raw(&mut self) -> Option<usize> {
        let sel = self.selection()?;
        self.remove(sel.clone());
        self.place_cursor(sel.start, false);
        Some(sel.start)
    }
}

fn detect_line_ending(rope: &Rope) -> LineEnding {
    // Look at the first line break only; mixed files are reported as the first style.
    for line in rope.lines().take(1) {
        let n = line.len_chars();
        if n >= 2 && line.char(n - 1) == '\n' && line.char(n - 2) == '\r' {
            return LineEnding::CrLf;
        }
    }
    LineEnding::Lf
}

/// Comment toggling (Code › Comment with Line / Block Comment).
impl TextBuffer {
    /// Lines the selection (or caret) covers; a selection ending at the
    /// start of a line does not include that line.
    fn covered_lines(&self) -> Range<usize> {
        let (a, b) = match self.selection() {
            Some(r) => (r.start, r.end),
            None => (self.cursor, self.cursor),
        };
        let first = self.rope.char_to_line(a);
        let mut last = self.rope.char_to_line(b);
        if b > a && last > first && self.rope.line_to_char(last) == b {
            last -= 1;
        }
        first..last + 1
    }

    /// Indentation width (chars) of a line.
    fn indent_of(&self, line: usize) -> usize {
        self.line_content(line)
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .count()
    }

    /// Re-select the covered lines after a toggle (or keep the caret on
    /// its line, shifted by `delta` chars).
    fn after_toggle(
        &mut self,
        lines: Range<usize>,
        had_selection: bool,
        caret: LineCol,
        delta: isize,
    ) {
        if had_selection {
            let start = self.rope.line_to_char(lines.start);
            let last = lines.end - 1;
            let end = self.rope.line_to_char(last) + self.line_content(last).len_chars();
            self.place_cursor(start, false);
            self.place_cursor(end, true);
        } else {
            let len = self.line_content(caret.line).len_chars();
            let col = (caret.col as isize + delta).clamp(0, len as isize) as usize;
            let at = self.char_idx(LineCol {
                line: caret.line,
                col,
            });
            self.place_cursor(at, false);
        }
    }

    /// Comment or uncomment the covered lines with `prefix` (`//`, `#`):
    /// uncomment when every non-blank line already has it, else comment
    /// at the smallest indentation. One undo step.
    pub fn toggle_line_comment(&mut self, prefix: &str) {
        let lines = self.covered_lines();
        let had_selection = self.selection().is_some();
        let caret = self.cursor_line_col();
        let content: Vec<(usize, String)> = lines
            .clone()
            .map(|l| (l, self.line_content(l).to_string()))
            .filter(|(_, t)| !t.trim().is_empty())
            .collect();
        if content.is_empty() {
            return;
        }
        let commented = content
            .iter()
            .all(|(_, t)| t.trim_start().starts_with(prefix));
        let min_indent = content
            .iter()
            .map(|(l, _)| self.indent_of(*l))
            .min()
            .unwrap_or(0);
        let mut caret_delta = 0isize;
        self.transact(EditKind::Other, |b| {
            for (line, text) in content.iter().rev() {
                let start = b.rope.line_to_char(*line);
                if commented {
                    let indent = b.indent_of(*line);
                    let after = &text[text.len() - text.trim_start().len() + prefix.len()..];
                    let n = prefix.chars().count() + usize::from(after.starts_with(' '));
                    b.remove(start + indent..start + indent + n);
                    if *line == caret.line {
                        caret_delta = -(n as isize);
                    }
                } else {
                    b.insert(start + min_indent, &format!("{prefix} "));
                    if *line == caret.line {
                        caret_delta = prefix.chars().count() as isize + 1;
                    }
                }
            }
            b.after_toggle(lines.clone(), had_selection, caret, caret_delta);
        });
    }

    /// Line-wise block comments for languages without a line form (HTML,
    /// CSS): each non-blank line becomes `<!-- line -->` / `/* line */`,
    /// or loses them when every line already has them.
    pub fn toggle_wrapped_lines(&mut self, open: &str, close: &str) {
        let lines = self.covered_lines();
        let had_selection = self.selection().is_some();
        let caret = self.cursor_line_col();
        let content: Vec<(usize, String)> = lines
            .clone()
            .map(|l| (l, self.line_content(l).to_string()))
            .filter(|(_, t)| !t.trim().is_empty())
            .collect();
        if content.is_empty() {
            return;
        }
        let wrapped = content.iter().all(|(_, t)| {
            let t = t.trim();
            t.starts_with(open) && t.ends_with(close) && t.len() >= open.len() + close.len()
        });
        let mut caret_delta = 0isize;
        self.transact(EditKind::Other, |b| {
            for (line, text) in content.iter().rev() {
                let start = b.rope.line_to_char(*line);
                let indent = b.indent_of(*line);
                let body_end = start + text.trim_end().chars().count();
                if wrapped {
                    let inner = text.trim();
                    let inner = &inner[open.len()..inner.len() - close.len()];
                    let lead = usize::from(inner.starts_with(' '));
                    let trail = usize::from(inner.len() > lead && inner.ends_with(' '));
                    let close_n = close.chars().count() + trail;
                    b.remove(body_end - close_n..body_end);
                    let open_n = open.chars().count() + lead;
                    b.remove(start + indent..start + indent + open_n);
                    if *line == caret.line {
                        caret_delta = -(open_n as isize);
                    }
                } else {
                    b.insert(body_end, &format!(" {close}"));
                    b.insert(start + indent, &format!("{open} "));
                    if *line == caret.line {
                        caret_delta = open.chars().count() as isize + 1;
                    }
                }
            }
            b.after_toggle(lines.clone(), had_selection, caret, caret_delta);
        });
    }

    /// Wrap the selection in `open`…`close`, or unwrap it when it already
    /// is; with no selection insert both with the caret between.
    pub fn toggle_block_comment(&mut self, open: &str, close: &str) {
        let Some(range) = self.selection() else {
            let at = self.cursor;
            self.transact(EditKind::Other, |b| {
                b.insert(at, &format!("{open}{close}"));
                b.place_cursor(at + open.chars().count(), false);
            });
            return;
        };
        let text = self.rope.slice(range.clone()).to_string();
        let trimmed = text.trim();
        let lead = text.len() - text.trim_start().len();
        if trimmed.starts_with(open)
            && trimmed.ends_with(close)
            && trimmed.len() >= open.len() + close.len()
        {
            let s = range.start + text[..lead].chars().count();
            let e = s + trimmed.chars().count();
            let close_n = close.chars().count();
            let open_n = open.chars().count();
            self.transact(EditKind::Other, |b| {
                b.remove(e - close_n..e);
                b.remove(s..s + open_n);
                b.place_cursor(s, false);
                b.place_cursor(e - close_n - open_n, true);
            });
        } else {
            self.transact(EditKind::Other, |b| {
                b.insert(range.end, close);
                b.insert(range.start, open);
                b.place_cursor(range.start, false);
                b.place_cursor(
                    range.end + open.chars().count() + close.chars().count(),
                    true,
                );
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bracket_pairs() {
        let mut b = TextBuffer::from_text("f(a[1], {x})");
        b.set_cursor(1, false); // on '('
        assert_eq!(b.bracket_pair(), Some((1, 11)));
        b.set_cursor(12, false); // after ')'
        assert_eq!(b.bracket_pair(), Some((1, 11)));
        b.set_cursor(3, false); // on '['
        assert_eq!(b.bracket_pair(), Some((3, 5)));
        b.set_cursor(10, false); // on '}'
        assert_eq!(b.bracket_pair(), Some((8, 10)));
        b.set_cursor(0, false); // on 'f', nothing before
        assert_eq!(b.bracket_pair(), None);
        let b = TextBuffer::from_text("((");
        assert_eq!(b.bracket_pair(), None, "unmatched");
    }

    #[test]
    fn counts_lines_and_reads_content() {
        let b = TextBuffer::from_text("fn main() {\n    println!();\n}\n");
        assert_eq!(b.len_lines(), 4);
        assert_eq!(b.line_content(1).to_string(), "    println!();");
        assert_eq!(b.line_len(2), 1);
        assert_eq!(b.line_len(3), 0);
    }

    #[test]
    fn crlf_is_detected_and_stripped() {
        let b = TextBuffer::from_reader("a\r\nb\r\n".as_bytes()).unwrap();
        assert_eq!(b.line_ending(), LineEnding::CrLf);
        assert_eq!(b.line_content(0).to_string(), "a");
        let b = TextBuffer::from_text("a\nb");
        assert_eq!(b.line_ending(), LineEnding::Lf);
    }

    #[test]
    fn line_col_round_trip() {
        let b = TextBuffer::from_text("abc\nde\n\nfghij");
        for idx in 0..=b.len_chars() {
            assert_eq!(b.char_idx(b.line_col(idx)), idx);
        }
        assert_eq!(b.line_col(5), LineCol { line: 1, col: 1 });
        // Clamping.
        assert_eq!(b.char_idx(LineCol { line: 1, col: 99 }), 6);
        assert_eq!(b.char_idx(LineCol { line: 99, col: 0 }), 8);
    }

    #[test]
    fn typing_and_deleting() {
        let mut b = TextBuffer::default();
        b.insert_at_cursor("helo");
        b.move_left(false);
        b.insert_at_cursor("l");
        assert_eq!(b.rope().to_string(), "hello");
        assert!(b.is_dirty());
        b.backspace();
        b.backspace();
        assert_eq!(b.rope().to_string(), "heo");
        b.delete_forward();
        assert_eq!(b.rope().to_string(), "he");
        b.mark_saved();
        assert!(!b.is_dirty());
    }

    #[test]
    fn newline_keeps_indent() {
        let mut b = TextBuffer::from_text("    let x = 1;");
        b.move_line_end(false);
        b.insert_newline();
        b.insert_at_cursor("y");
        assert_eq!(b.rope().to_string(), "    let x = 1;\n    y");
        assert_eq!(b.cursor_line_col(), LineCol { line: 1, col: 5 });
    }

    #[test]
    fn crlf_backspace_removes_both_chars() {
        let mut b = TextBuffer::from_text("a\r\nb");
        b.set_cursor(3, false);
        b.backspace();
        assert_eq!(b.rope().to_string(), "ab");
    }

    #[test]
    fn selection_replace_and_select_all() {
        let mut b = TextBuffer::from_text("hello world");
        b.set_cursor(6, false);
        b.move_word(true, true);
        assert_eq!(b.selected_text().as_deref(), Some("world"));
        b.insert_at_cursor("rope");
        assert_eq!(b.rope().to_string(), "hello rope");
        b.select_all();
        b.backspace();
        assert_eq!(b.len_chars(), 0);
    }

    #[test]
    fn vertical_movement_keeps_preferred_column() {
        let mut b = TextBuffer::from_text("long line here\nab\nanother long line");
        b.set_cursor(10, false);
        b.move_vertical(1, false);
        assert_eq!(b.cursor_line_col(), LineCol { line: 1, col: 2 });
        b.move_vertical(1, false);
        assert_eq!(b.cursor_line_col(), LineCol { line: 2, col: 10 });
        b.move_vertical(-10, false);
        assert_eq!(b.cursor_line_col().line, 0);
    }

    #[test]
    fn smart_home() {
        let mut b = TextBuffer::from_text("    code");
        b.move_line_end(false);
        b.move_line_start(false);
        assert_eq!(b.cursor(), 4);
        b.move_line_start(false);
        assert_eq!(b.cursor(), 0);
    }

    #[test]
    fn undo_redo_groups_typing() {
        let mut b = TextBuffer::default();
        for c in "let x".chars() {
            b.insert_at_cursor(&c.to_string());
        }
        assert_eq!(b.rope().to_string(), "let x");
        // "let " and "x" are separate words.
        assert!(b.undo());
        assert_eq!(b.rope().to_string(), "let ");
        assert!(b.undo());
        assert_eq!(b.rope().to_string(), "");
        assert!(!b.undo());
        assert!(b.redo());
        assert!(b.redo());
        assert_eq!(b.rope().to_string(), "let x");
        assert_eq!(b.cursor(), 5);
        // A new edit clears the redo stack.
        b.undo();
        b.insert_at_cursor("y");
        assert!(!b.can_redo());
        assert_eq!(b.rope().to_string(), "let y");
    }

    #[test]
    fn cursor_move_breaks_undo_group() {
        let mut b = TextBuffer::default();
        b.insert_at_cursor("a");
        b.insert_at_cursor("b");
        b.move_left(false);
        b.insert_at_cursor("c");
        assert_eq!(b.rope().to_string(), "acb");
        b.undo();
        assert_eq!(b.rope().to_string(), "ab");
        b.undo();
        assert_eq!(b.rope().to_string(), "");
    }

    #[test]
    fn undo_restores_replaced_selection() {
        let mut b = TextBuffer::from_text("hello world");
        b.select_word_at(8);
        assert_eq!(b.selected_text().as_deref(), Some("world"));
        b.insert_at_cursor("rope");
        b.undo();
        assert_eq!(b.rope().to_string(), "hello world");
        b.backspace();
        b.backspace();
        b.set_cursor(11, false);
        b.backspace();
        b.backspace();
        // Moving the caret split the two backspace runs into two undo steps.
        b.undo();
        assert_eq!(b.rope().to_string(), "hello wor");
        b.undo();
        assert_eq!(b.rope().to_string(), "hello world");
    }

    #[test]
    fn byte_edits_are_recorded_in_bytes_and_points() {
        let mut b = TextBuffer::from_text("é\nab");
        b.take_edits();
        b.set_cursor(3, false); // after "é\na"
        b.insert_at_cursor("ü");
        let e = b.take_edits();
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].start_byte, 4);
        assert_eq!(e[0].new_end_byte, 6);
        assert_eq!(e[0].start, TextPoint { row: 1, column: 1 });
        assert_eq!(e[0].new_end, TextPoint { row: 1, column: 3 });
        b.backspace();
        let e = b.take_edits();
        assert_eq!(
            (e[0].start_byte, e[0].old_end_byte, e[0].new_end_byte),
            (4, 6, 4)
        );
        assert!(b.take_edits().is_empty());
    }

    #[test]
    fn large_buffer_line_access() {
        let text: String = (0..10_000).map(|i| format!("let x{i} = {i};\n")).collect();
        let b = TextBuffer::from_text(&text);
        assert_eq!(b.len_lines(), 10_001);
        assert_eq!(b.line_content(9_999).to_string(), "let x9999 = 9999;");
    }

    #[test]
    fn line_comments_toggle_at_the_smallest_indent() {
        let mut b = TextBuffer::from_text("fn a() {\n    let x = 1;\n\n    x\n}\n");
        b.set_cursor(b.char_idx(LineCol { line: 1, col: 0 }), false);
        b.set_cursor(b.char_idx(LineCol { line: 4, col: 0 }), true);
        b.toggle_line_comment("//");
        assert_eq!(
            b.rope().to_string(),
            "fn a() {\n    // let x = 1;\n\n    // x\n}\n"
        );
        b.toggle_line_comment("//");
        assert_eq!(
            b.rope().to_string(),
            "fn a() {\n    let x = 1;\n\n    x\n}\n"
        );
        // One undo step each way.
        b.toggle_line_comment("//");
        assert!(b.undo());
        assert_eq!(
            b.rope().to_string(),
            "fn a() {\n    let x = 1;\n\n    x\n}\n"
        );
        // No selection: the caret's line, caret kept on its text.
        let mut b = TextBuffer::from_text("x = 1\n");
        b.set_cursor(2, false);
        b.toggle_line_comment("#");
        assert_eq!(b.rope().to_string(), "# x = 1\n");
        assert_eq!(b.cursor(), 4);
    }

    #[test]
    fn markup_lines_and_block_comments_toggle() {
        let mut b = TextBuffer::from_text("<ul>\n  <li>a</li>\n</ul>\n");
        b.set_cursor(b.char_idx(LineCol { line: 1, col: 3 }), false);
        b.toggle_wrapped_lines("<!--", "-->");
        assert_eq!(b.rope().to_string(), "<ul>\n  <!-- <li>a</li> -->\n</ul>\n");
        b.toggle_wrapped_lines("<!--", "-->");
        assert_eq!(b.rope().to_string(), "<ul>\n  <li>a</li>\n</ul>\n");
        let mut b = TextBuffer::from_text("a { color: red; }");
        b.set_cursor(4, false);
        b.set_cursor(15, true);
        b.toggle_block_comment("/*", "*/");
        assert_eq!(b.rope().to_string(), "a { /*color: red;*/ }");
        b.toggle_block_comment("/*", "*/");
        assert_eq!(b.rope().to_string(), "a { color: red; }");
        let mut b = TextBuffer::from_text("x");
        b.set_cursor(1, false);
        b.toggle_block_comment("/*", "*/");
        assert_eq!((b.rope().to_string().as_str(), b.cursor()), ("x/**/", 3));
    }

    #[test]
    fn tidy_for_save_trims_and_adds_newline_as_one_undo() {
        let mut b = TextBuffer::from_text("a  \nb\t\nc ");
        b.set_cursor(0, false);
        assert!(b.tidy_for_save(true, true));
        // The caret's line (0) keeps its spaces; the others are trimmed.
        assert_eq!(b.rope().to_string(), "a  \nb\nc\n");
        assert!(!b.tidy_for_save(true, true));
        assert!(b.undo());
        assert_eq!(b.rope().to_string(), "a  \nb\t\nc ");
    }
    #[test]
    fn replace_ranges_is_one_undo_step_and_keeps_the_caret() {
        let mut b = TextBuffer::from_text("maze(maze, amaze)\nmaze");
        b.set_cursor(7, false); // inside the second `maze`
        b.replace_ranges(vec![
            (0..4, "labyrinth".into()),
            (5..9, "labyrinth".into()),
            (18..22, "labyrinth".into()),
        ]);
        assert_eq!(
            b.rope().to_string(),
            "labyrinth(labyrinth, amaze)\nlabyrinth"
        );
        assert_eq!(b.cursor(), 12);
        assert!(b.undo());
        assert_eq!(b.rope().to_string(), "maze(maze, amaze)\nmaze");
    }
}

/// How columns are counted (negotiated with a language server).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnUnit {
    Utf8,
    Utf16,
}
