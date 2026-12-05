//! Code insight on [`AppState`]: when the completion popup opens, filters
//! and closes while typing, what Enter inserts, hover cards, Go to
//! Definition and parameter info. Language-server answers refine the
//! local results; without a server the local ones still work.

use crate::buffer::LineCol;
use crate::command::{Command, EditorAction, InsightAction};
use crate::intellisense::{self, CompletionState, HoverState, ItemKind, SignatureState};
use crate::lsp::{self, InsightKind, InsightResult};
use crate::state::{AppState, ServerPhase};

/// Find Usages results for the Usages window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UsagesState {
    /// The name searched for.
    pub name: String,
    pub waiting: Option<u64>,
    pub items: Vec<UsageItem>,
    pub selected: Option<usize>,
}

impl UsagesState {
    /// Number of distinct files the usages are in.
    pub fn file_count(&self) -> usize {
        let mut n = 0;
        let mut last: Option<&std::path::Path> = None;
        for i in &self.items {
            if last != Some(i.path.as_path()) {
                n += 1;
                last = Some(&i.path);
            }
        }
        n
    }
}

/// One usage: where it is and its line, with the use marked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsageItem {
    pub path: std::path::PathBuf,
    pub line: usize,
    /// Start column in the server's `unit` (for jumping).
    pub col: usize,
    pub unit: lsp::ColumnUnit,
    /// The line's text and the use inside it, in chars.
    pub preview: String,
    pub start: usize,
    pub end: usize,
}

/// A confirmed rename waiting for its closed files to be written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingRename {
    pub old: String,
    pub new_name: String,
    /// Edits for files open in tabs, applied once the disk write succeeds.
    pub open: Vec<lsp::FileEdit>,
    pub places: usize,
    pub file_count: usize,
}

/// The Rename Symbol dialog.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RenameState {
    pub old: String,
    pub value: String,
    pub path: std::path::PathBuf,
    /// Char index of the name's start in that tab.
    pub at: usize,
    pub waiting: Option<u64>,
    /// Why the last attempt was refused.
    pub error: Option<String>,
}

impl RenameState {
    /// Why the typed name cannot be used yet (`None` when it can).
    pub fn problem(&self) -> Option<&'static str> {
        let v = self.value.trim();
        if v.chars().any(char::is_whitespace) {
            Some("A name cannot contain spaces")
        } else if v.chars().any(|c| "()[]{};,\"'`".contains(c)) {
            Some("A name cannot contain brackets, quotes or separators")
        } else {
            None
        }
    }

    pub fn can_confirm(&self) -> bool {
        let v = self.value.trim();
        self.waiting.is_none() && !v.is_empty() && v != self.old && self.problem().is_none()
    }
}

/// The uses of the name under the caret in the active tab.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HighlightState {
    pub path: std::path::PathBuf,
    /// Buffer version the ranges belong to.
    pub version: u64,
    /// Char index where the name under the caret starts.
    pub word_start: usize,
    pub waiting: Option<u64>,
    /// Char ranges to highlight.
    pub ranges: Vec<std::ops::Range<usize>>,
}

/// Characters after which members are completed right away.
fn member_trigger(before: &str) -> bool {
    before.ends_with('.') || before.ends_with("::") || before.ends_with("->")
}

impl AppState {
    /// Whether a ready language server serves the active tab.
    fn server_ready(&self) -> Option<crate::language::Language> {
        let lang = self.active_tab()?.language.server_family();
        matches!(
            self.servers.get(&lang).map(|i| &i.phase),
            Some(ServerPhase::Running(_))
        )
        .then_some(lang)
    }

    fn next_seq(&mut self) -> u64 {
        self.insight_seq += 1;
        self.insight_seq
    }

    /// Ask the server about the caret (or `at`) of the active tab.
    fn request_insight(&mut self, kind: InsightKind, at: Option<usize>) -> Option<u64> {
        self.request_insight_with(kind, at, None)
    }

    /// As [`Self::request_insight`]; `trigger` is the server trigger
    /// character that opened a completion.
    fn request_insight_with(
        &mut self,
        kind: InsightKind,
        at: Option<usize>,
        trigger: Option<char>,
    ) -> Option<u64> {
        self.request_insight_full(kind, at, trigger, None)
    }

    fn request_insight_full(
        &mut self,
        kind: InsightKind,
        at: Option<usize>,
        trigger: Option<char>,
        new_name: Option<String>,
    ) -> Option<u64> {
        let lang = self.server_ready()?;
        let tab = self.active_tab()?;
        let path = tab.path.clone()?;
        let idx = at.unwrap_or_else(|| tab.buffer.cursor());
        let LineCol { line, col } = tab.buffer.line_col(idx);
        let line_text = tab.buffer.line_content(line).to_string();
        let seq = self.next_seq();
        self.effects.push(Command::LspInsight {
            language: lang,
            kind,
            seq,
            path,
            line,
            col,
            line_text,
            trigger,
            new_name,
        });
        Some(seq)
    }

    /// Word characters of the active tab's language (`-` in CSS and HTML).
    fn word_char(&self) -> impl Fn(char) -> bool + use<> {
        let lang = self.active_tab().map(|t| t.language).unwrap_or_default();
        move |c| lang.word_char(c)
    }

    /// The ready server's capabilities for the active tab.
    fn server_caps(&self) -> Option<&lsp::ServerCaps> {
        let lang = self.server_ready()?;
        self.servers.get(&lang).map(|i| &i.caps)
    }

    /// Start of the identifier ending at the caret, and the typed prefix.
    fn word_before_caret(&self) -> Option<(usize, String)> {
        let word = self.word_char();
        let b = &self.active_tab()?.buffer;
        let cursor = b.cursor();
        let rope = b.rope();
        let mut start = cursor;
        while start > 0 && word(rope.char(start - 1)) {
            start -= 1;
        }
        Some((start, rope.slice(start..cursor).to_string()))
    }

    /// Text just before the caret on its line (for trigger detection).
    fn line_before_caret(&self) -> String {
        let Some(b) = self.active_tab().map(|t| &t.buffer) else {
            return String::new();
        };
        let lc = b.cursor_line_col();
        b.line_content(lc.line).chars().take(lc.col).collect()
    }

    fn open_completion(&mut self, explicit: bool, trigger: Option<char>) {
        let Some((anchor, prefix)) = self.word_before_caret() else {
            return;
        };
        let word = self.word_char();
        let server = self.server_ready().is_some();
        let Some(tab) = self.active_tab() else { return };
        let lang = tab.language;
        let path = tab.path.clone();
        let member = member_trigger(self.line_before_caret().trim_end_matches(word));
        // With a running server every suggestion comes from it: what the
        // language really offers here, not a built-in keyword list. Without
        // one, after `.` / `::` nothing is known; otherwise offer words,
        // keywords and project symbols once something is typed.
        let items = if server || (member && prefix.is_empty()) {
            Vec::new()
        } else {
            let text = tab.buffer.rope().to_string();
            intellisense::local_items(lang, &text, &prefix, &self.index)
        };
        let mut c = CompletionState {
            path,
            anchor,
            items,
            explicit,
            ..Default::default()
        };
        c.refilter(&prefix);
        c.waiting = self.request_insight_with(InsightKind::Completion, None, trigger);
        if c.visible.is_empty() && c.waiting.is_none() && !explicit {
            self.completion = None;
            return;
        }
        self.completion = Some(c);
    }

    fn refilter_completion(&mut self) {
        let Some((anchor, prefix)) = self.word_before_caret() else {
            self.completion = None;
            return;
        };
        let Some(c) = &mut self.completion else {
            return;
        };
        if anchor != c.anchor {
            // The caret left the word: start over.
            self.completion = None;
            if !prefix.is_empty() {
                self.open_completion(false, None);
            }
            return;
        }
        // No server: local items follow the typed prefix.
        let server = self.server_ready().is_some();
        let Some(c) = &mut self.completion else {
            return;
        };
        if !server && c.items.is_empty() && !prefix.is_empty() {
            let tab = self.editors.get(self.active_editor.unwrap_or(0));
            if let Some(tab) = tab {
                let text = tab.buffer.rope().to_string();
                let items = intellisense::local_items(tab.language, &text, &prefix, &self.index);
                if let Some(c) = &mut self.completion {
                    c.items = items;
                }
            }
        }
        if let Some(c) = &mut self.completion {
            c.refilter(&prefix);
            if c.visible.is_empty() && c.waiting.is_none() && !c.explicit {
                self.completion = None;
            }
        }
    }

    /// Typing and caret moves keep the popups in step (called after every
    /// editor action on the active tab).
    pub(crate) fn insight_after_edit(&mut self, action: &EditorAction) {
        match action {
            EditorAction::Insert(text) => {
                let last = text.chars().last().unwrap_or(' ');
                let before = self.line_before_caret();
                let word = self.word_char();
                // The server says which characters open completion (`<` and
                // `"` in HTML, `:` in CSS, `.` in TypeScript…).
                let caps = self.server_caps().cloned();
                let server_trigger = caps
                    .as_ref()
                    .is_some_and(|c| c.completion_triggers.contains(&last));
                let auto = self.config.editor.auto_completion;
                if text.chars().all(&word) {
                    if self.completion.is_some() {
                        self.refilter_completion();
                    } else if auto {
                        self.open_completion(false, None);
                    }
                } else if server_trigger && auto {
                    self.completion = None;
                    self.open_completion(false, Some(last));
                } else if caps
                    .as_ref()
                    .is_none_or(|c| c.completion_triggers.is_empty())
                    && member_trigger(&before)
                {
                    self.completion = None;
                    self.open_completion(false, None);
                } else {
                    self.completion = None;
                }
                let signature_trigger = match caps.as_ref() {
                    Some(c) if !c.signature_triggers.is_empty() => {
                        c.signature_triggers.contains(&last)
                    }
                    _ => matches!(last, '(' | ','),
                };
                match last {
                    _ if signature_trigger => {
                        let seq = self.request_insight(InsightKind::Signature, None);
                        if let Some(seq) = seq {
                            let path = self.active_tab().and_then(|t| t.path.clone());
                            let s = self.signature.get_or_insert_with(SignatureState::default);
                            s.waiting = Some(seq);
                            s.path = path.unwrap_or_default();
                        }
                    }
                    ')' => self.signature = None,
                    _ => {}
                }
            }
            EditorAction::Backspace => {
                if self.completion.is_some() {
                    self.refilter_completion();
                }
            }
            _ => {
                self.completion = None;
                if matches!(action, EditorAction::Newline) {
                    self.signature = None;
                }
            }
        }
        self.hover = None;
        self.refresh_highlights();
    }

    /// Ask for the uses of the name under the caret when the caret comes
    /// to a different name. Typing clears them until the caret moves.
    fn refresh_highlights(&mut self) {
        let Some(tab) = self.active_tab() else {
            self.highlights = None;
            return;
        };
        let (path, version, caret) = (tab.path.clone(), tab.buffer.version(), tab.buffer.cursor());
        let Some(path) = path else {
            self.highlights = None;
            return;
        };
        let word = self
            .word_at(caret)
            .or_else(|| caret.checked_sub(1).and_then(|c| self.word_at(c)));
        let Some((start, ..)) = word else {
            self.highlights = None;
            return;
        };
        if let Some(h) = &self.highlights
            && h.path == path
            && h.word_start == start
            && h.version == version
        {
            return;
        }
        // The text changed under the old ranges: wait for the next move.
        let typed = self
            .highlights
            .as_ref()
            .is_some_and(|h| h.path == path && h.version != version);
        if typed || self.server_ready().is_none() {
            self.highlights = None;
            return;
        }
        let waiting = self.request_insight(InsightKind::Highlight, Some(start));
        self.highlights = waiting.map(|seq| HighlightState {
            path,
            version,
            word_start: start,
            waiting: Some(seq),
            ranges: Vec::new(),
        });
    }

    /// Alt+F7 (Alt+Shift+7 on Linux): list every use of the name at the caret.
    fn find_usages(&mut self) {
        let Some(idx) = self.active_tab().map(|t| t.buffer.cursor()) else {
            return;
        };
        let word = self
            .word_at(idx)
            .or_else(|| idx.checked_sub(1).and_then(|c| self.word_at(c)));
        let Some((start, _, name)) = word else {
            self.report("Place the caret on a name to find its usages", true);
            return;
        };
        let Some(seq) = self.request_insight(InsightKind::References, Some(start)) else {
            self.report("Find Usages needs a language server for this file", true);
            return;
        };
        self.usages = Some(UsagesState {
            name,
            waiting: Some(seq),
            ..Default::default()
        });
        self.show_window(crate::command::WindowId::Usages);
    }

    fn open_usage(&mut self, i: usize) {
        let Some(u) = self.usages.as_mut() else {
            return;
        };
        let Some(item) = u.items.get(i).cloned() else {
            return;
        };
        u.selected = Some(i);
        self.jump_to(item.path, item.line, item.col, item.unit);
    }

    /// Shift+F6 in the editor: open the Rename Symbol dialog.
    fn rename_symbol(&mut self) {
        let Some(tab) = self.active_tab() else { return };
        let (path, idx) = (tab.path.clone(), tab.buffer.cursor());
        let word = self
            .word_at(idx)
            .or_else(|| idx.checked_sub(1).and_then(|c| self.word_at(c)));
        let (Some(path), Some((start, _, old))) = (path, word) else {
            self.report("Place the caret on a name to rename it", true);
            return;
        };
        if self.server_ready().is_none() {
            self.report("Rename Symbol needs a language server for this file", true);
            return;
        }
        self.completion = None;
        self.signature = None;
        self.rename = Some(RenameState {
            value: old.clone(),
            old,
            path,
            at: start,
            ..Default::default()
        });
    }

    pub(crate) fn rename_input(&mut self, v: String) {
        if let Some(r) = &mut self.rename {
            r.value = v;
            r.error = None;
        }
    }

    fn confirm_rename(&mut self) {
        let Some(r) = self.rename.clone() else { return };
        if !r.can_confirm() {
            return;
        }
        if self.active_tab().and_then(|t| t.path.as_ref()) != Some(&r.path) {
            self.rename = None;
            return;
        }
        let name = r.value.trim().to_owned();
        let seq = self.request_insight_full(InsightKind::Rename, Some(r.at), None, Some(name));
        if let Some(r) = &mut self.rename {
            match seq {
                Some(seq) => {
                    r.waiting = Some(seq);
                    r.error = None;
                }
                None => r.error = Some("The language server stopped".into()),
            }
        }
    }

    /// Apply a rename so the project never builds half-renamed: files that
    /// are not open are written first by the app layer, all or none; only
    /// when that succeeds are open tabs edited (one undo step each) and
    /// saved. With no closed files to write, tabs change at once.
    fn apply_rename(&mut self, files: Vec<lsp::FileEdit>) {
        let Some(r) = self.rename.take() else { return };
        let places = files.iter().map(|f| f.edits.len()).sum();
        let file_count = files.len();
        let (open, on_disk): (Vec<_>, Vec<_>) = files.into_iter().partition(|f| {
            self.editors
                .iter()
                .any(|t| t.path.as_deref() == Some(f.path.as_path()))
        });
        let pending = PendingRename {
            old: r.old,
            new_name: r.value.trim().to_owned(),
            open,
            places,
            file_count,
        };
        self.highlights = None;
        if on_disk.is_empty() {
            self.finish_rename(pending);
        } else {
            self.rename_pending = Some(pending);
            self.effects.push(Command::WriteFileEdits(on_disk));
        }
    }

    /// The app layer wrote (or refused to write) a rename's closed files.
    pub(crate) fn rename_written(&mut self, result: Result<usize, String>) {
        let Some(pending) = self.rename_pending.take() else {
            return;
        };
        match result {
            Ok(_) => self.finish_rename(pending),
            Err(e) => self.report(
                format!(
                    "Rename of {} not applied, no file was changed: {e}",
                    pending.old
                ),
                true,
            ),
        }
    }

    /// Edit and save the open tabs of a rename whose other files are done.
    fn finish_rename(&mut self, p: PendingRename) {
        let mut unsaved = Vec::new();
        for f in p.open {
            let Some(i) = self
                .editors
                .iter()
                .position(|t| t.path.as_deref() == Some(f.path.as_path()))
            else {
                // Closed meanwhile: its file was not part of the write.
                unsaved.push(f.path.display().to_string());
                continue;
            };
            let tab = &mut self.editors[i];
            let b = &mut tab.buffer;
            let lines = b.len_lines();
            let idx =
                |b: &crate::buffer::TextBuffer, line: usize, col: usize, unit: lsp::ColumnUnit| {
                    let line = line.min(lines.saturating_sub(1));
                    let text = b.line_content(line).to_string();
                    b.char_idx(LineCol {
                        line,
                        col: lsp::char_col(&text, col, unit),
                    })
                };
            let edits = f
                .edits
                .into_iter()
                .map(|(s, text)| {
                    let a = idx(b, s.line, s.col, s.unit);
                    let z = idx(b, s.end_line, s.end_col, s.unit);
                    (a..z.max(a), text)
                })
                .collect();
            b.replace_ranges(edits);
            tab.sync_syntax();
            // Saved now, so a build sees the same names as the other files.
            if !self.save_tab(i) {
                unsaved.push(self.editors[i].title.clone());
            }
        }
        let s = |n: usize| if n == 1 { "" } else { "s" };
        let mut msg = format!(
            "Renamed {} to {}: {} place{} in {} file{}",
            p.old,
            p.new_name,
            p.places,
            s(p.places),
            p.file_count,
            s(p.file_count)
        );
        if !unsaved.is_empty() {
            msg.push_str(&format!(
                "; not saved: {} (use Save All)",
                unsaved.join(", ")
            ));
        }
        self.report(msg, !unsaved.is_empty());
    }

    pub(crate) fn insight_action(&mut self, action: InsightAction) {
        match action {
            InsightAction::Complete => self.open_completion(true, None),
            InsightAction::Nav(d) => {
                if let Some(c) = &mut self.completion {
                    let n = c.visible.len() as i32;
                    if n > 0 {
                        let mut i = c.selected as i32 + d;
                        // Single steps wrap; page steps stop at the ends.
                        if d.abs() == 1 {
                            i = i.rem_euclid(n);
                        }
                        c.selected = i.clamp(0, n - 1) as usize;
                    }
                }
            }
            InsightAction::Accept => self.accept_completion(),
            InsightAction::Cancel => {
                self.completion = None;
                self.signature = None;
                self.highlights = None;
            }
            InsightAction::HoverAt(idx) => self.hover_at(idx),
            InsightAction::HoverEnd => self.hover = None,
            InsightAction::GotoDefinition(at) => self.goto_definition(at),
            InsightAction::FindUsages => self.find_usages(),
            InsightAction::OpenUsage(i) => self.open_usage(i),
            InsightAction::RenameSymbol => self.rename_symbol(),
            InsightAction::RenameConfirm => self.confirm_rename(),
            InsightAction::RenameCancel => self.rename = None,
            InsightAction::ParameterInfo => {
                if let Some(seq) = self.request_insight(InsightKind::Signature, None) {
                    let path = self.active_tab().and_then(|t| t.path.clone());
                    self.signature = Some(SignatureState {
                        waiting: Some(seq),
                        path: path.unwrap_or_default(),
                        ..Default::default()
                    });
                } else {
                    self.report("Parameter info needs a language server for this file", true);
                }
            }
        }
    }

    fn accept_completion(&mut self) {
        let Some(c) = self.completion.take() else {
            return;
        };
        let Some(item) = c.current().cloned() else {
            return;
        };
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        let b = &mut tab.buffer;
        let cursor = b.cursor();
        let lc = b.cursor_line_col();
        let start = match item.edit_start {
            Some((col, unit)) => {
                let line = b.line_content(lc.line).to_string();
                let c = lsp::char_col(&line, col, unit).min(lc.col);
                b.char_idx(LineCol {
                    line: lc.line,
                    col: c,
                })
            }
            None => c.anchor,
        };
        b.set_cursor(start.min(cursor), false);
        b.set_cursor(cursor, true);
        let insert_at = start.min(cursor);
        b.insert_at_cursor(&item.insert);
        // Snippet: caret on (and selecting) the first placeholder.
        if let Some((a, z)) = item.caret {
            b.set_cursor(insert_at + a, false);
            if z > a {
                b.set_cursor(insert_at + z, true);
            }
        }
        // `name()` for a call: put the caret between the parentheses.
        let call = matches!(
            item.kind,
            ItemKind::Function | ItemKind::Method | ItemKind::Constructor
        );
        let in_parens = item.caret.is_some() && item.insert.contains('(');
        let empty_call = item.caret.is_none() && item.insert.ends_with("()");
        if call && (empty_call || in_parens) {
            if empty_call {
                b.move_left(false);
            }
            if let Some(seq) = self.request_insight(InsightKind::Signature, None) {
                self.signature = Some(SignatureState {
                    waiting: Some(seq),
                    ..Default::default()
                });
            }
        }
        if let Some(t) = self.active_tab_mut() {
            t.sync_syntax();
        }
    }

    /// Identifier range under a char index of the active tab.
    fn word_at(&self, idx: usize) -> Option<(usize, usize, String)> {
        let word = self.word_char();
        let rope = self.active_tab()?.buffer.rope();
        if idx >= rope.len_chars() || !word(rope.char(idx)) {
            return None;
        }
        let mut s = idx;
        while s > 0 && word(rope.char(s - 1)) {
            s -= 1;
        }
        let mut e = idx;
        while e < rope.len_chars() && word(rope.char(e)) {
            e += 1;
        }
        Some((s, e, rope.slice(s..e).to_string()))
    }

    /// Declarations named `name` in the project index: (path, line, detail).
    fn index_lookup(&self, name: &str) -> Vec<(std::path::PathBuf, usize, String)> {
        let mut out = Vec::new();
        for f in &self.index.symbols {
            for s in &f.symbols {
                if s.name == name {
                    let kind = match s.kind {
                        crate::index::SymbolKind::Class => "class",
                        crate::index::SymbolKind::Function => "fn",
                    };
                    let detail = match &s.container {
                        Some(c) => {
                            format!("{kind} {c}.{name}  ·  {}:{}", f.path.display(), s.line + 1)
                        }
                        None => format!("{kind} {name}  ·  {}:{}", f.path.display(), s.line + 1),
                    };
                    out.push((self.index.root.join(&f.path), s.line, detail));
                }
            }
        }
        out
    }

    fn hover_at(&mut self, idx: usize) {
        let Some((start, _, word)) = self.word_at(idx) else {
            self.hover = None;
            return;
        };
        if self.hover.as_ref().is_some_and(|h| h.char_idx == start) {
            return;
        }
        let Some(path) = self.active_tab().and_then(|t| t.path.clone()) else {
            return;
        };
        let local = self
            .index_lookup(&word)
            .into_iter()
            .map(|(_, _, d)| d)
            .take(3)
            .collect::<Vec<_>>()
            .join("\n");
        let waiting = self.request_insight(InsightKind::Hover, Some(idx));
        if local.is_empty() && waiting.is_none() {
            self.hover = None;
            return;
        }
        self.hover = Some(HoverState {
            path,
            char_idx: start,
            text: local,
            waiting,
        });
    }

    fn goto_definition(&mut self, at: Option<usize>) {
        let idx = at.or_else(|| self.active_tab().map(|t| t.buffer.cursor()));
        let Some(idx) = idx else { return };
        if let Some(seq) = self.request_insight(InsightKind::Definition, Some(idx)) {
            self.pending_definition = Some(seq);
            return;
        }
        self.goto_definition_locally(idx);
    }

    fn goto_definition_locally(&mut self, idx: usize) {
        let Some((_, _, word)) = self.word_at(idx) else {
            self.report("Place the caret on a name to go to its declaration", true);
            return;
        };
        match self.index_lookup(&word).into_iter().next() {
            Some((path, line, _)) => self.jump_to(path, line, 0, lsp::ColumnUnit::Utf8),
            None => self.report(format!("Cannot find a declaration of {word}"), true),
        }
    }

    fn jump_to(
        &mut self,
        path: std::path::PathBuf,
        line: usize,
        col: usize,
        unit: lsp::ColumnUnit,
    ) {
        let cmd = Command::JumpToDiagnostic {
            path,
            line,
            col,
            unit,
        };
        if let Some(effect) = self.apply_inner(cmd) {
            self.effects.push(effect);
        }
    }

    pub(crate) fn insight_result(&mut self, seq: u64, result: InsightResult) {
        match result {
            InsightResult::Completion(items) => {
                let Some(c) = &mut self.completion else {
                    return;
                };
                if c.waiting != Some(seq) {
                    return;
                }
                c.waiting = None;
                if !items.is_empty() {
                    c.items = items;
                }
                self.refilter_completion();
            }
            InsightResult::Hover(text) => {
                if let Some(h) = &mut self.hover
                    && h.waiting == Some(seq)
                {
                    h.waiting = None;
                    if !text.trim().is_empty() {
                        h.text = text;
                    }
                    if h.text.is_empty() {
                        self.hover = None;
                    }
                }
            }
            InsightResult::Definition(locs) => {
                if self.pending_definition != Some(seq) {
                    return;
                }
                self.pending_definition = None;
                match locs.into_iter().next() {
                    Some(l) => self.jump_to(l.path, l.line, l.col, l.unit),
                    None => {
                        if let Some(idx) = self.active_tab().map(|t| t.buffer.cursor()) {
                            self.goto_definition_locally(idx);
                        }
                    }
                }
            }
            InsightResult::Signature(sig) => {
                let Some(s) = &mut self.signature else { return };
                if s.waiting != Some(seq) {
                    return;
                }
                match sig {
                    Some(sig) => {
                        s.waiting = None;
                        s.label = sig.label;
                        s.params = sig.params;
                        s.active = sig.active;
                    }
                    None => self.signature = None,
                }
            }
            InsightResult::References(list) => {
                let Some(u) = &mut self.usages else { return };
                if u.waiting != Some(seq) {
                    return;
                }
                u.waiting = None;
                let mut items = Vec::with_capacity(list.len());
                for usage in list {
                    let s = usage.span;
                    // Open tabs show what the editor shows, not the saved file.
                    let preview = self
                        .editors
                        .iter()
                        .find(|t| t.path.as_deref() == Some(s.path.as_path()))
                        .filter(|t| s.line < t.buffer.len_lines())
                        .map_or(usage.preview, |t| t.buffer.line_content(s.line).to_string());
                    let start = lsp::char_col(&preview, s.col, s.unit);
                    let end = if s.end_line == s.line {
                        lsp::char_col(&preview, s.end_col, s.unit)
                    } else {
                        preview.chars().count()
                    };
                    items.push(UsageItem {
                        path: s.path,
                        line: s.line,
                        col: s.col,
                        unit: s.unit,
                        preview,
                        start,
                        end: end.max(start),
                    });
                }
                let name = u.name.clone();
                u.items = items;
                if u.items.is_empty() {
                    self.report(format!("No usages of {name} found"), false);
                }
            }
            InsightResult::Highlights(spans) => {
                let Some(h) = &self.highlights else { return };
                if h.waiting != Some(seq) {
                    return;
                }
                let (path, version) = (h.path.clone(), h.version);
                let ranges: Vec<std::ops::Range<usize>> = match self
                    .editors
                    .iter()
                    .find(|t| t.path.as_deref() == Some(path.as_path()))
                    .filter(|t| t.buffer.version() == version)
                {
                    Some(t) => {
                        let b = &t.buffer;
                        let at = |line: usize, col: usize, unit: lsp::ColumnUnit| {
                            let text = b.line_content(line).to_string();
                            b.char_idx(LineCol {
                                line,
                                col: lsp::char_col(&text, col, unit),
                            })
                        };
                        spans
                            .into_iter()
                            .filter(|s| s.line < b.len_lines() && s.end_line < b.len_lines())
                            .map(|s| at(s.line, s.col, s.unit)..at(s.end_line, s.end_col, s.unit))
                            .filter(|r| r.end > r.start)
                            .collect()
                    }
                    None => Vec::new(),
                };
                if let Some(h) = &mut self.highlights {
                    h.waiting = None;
                    // One use is the name itself: nothing to point out.
                    h.ranges = if ranges.len() > 1 { ranges } else { Vec::new() };
                }
            }
            InsightResult::Rename(result) => {
                let Some(r) = &mut self.rename else { return };
                if r.waiting != Some(seq) {
                    return;
                }
                r.waiting = None;
                match result {
                    Ok(files) => self.apply_rename(files),
                    Err(e) => r.error = Some(e),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{EditorTab, ServerInfo};

    fn state_with(text: &str, lang_file: &str) -> AppState {
        let mut s = AppState::default();
        let mut tab = EditorTab::new(
            lang_file,
            Some(std::path::PathBuf::from(format!("/p/{lang_file}"))),
            crate::buffer::TextBuffer::from_text(text),
        );
        let end = tab.buffer.len_chars();
        tab.buffer.set_cursor(end, false);
        s.open_tab(tab);
        s.project.root = Some("/p".into());
        s
    }

    fn tmp_file(rel: &str, text: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("daedalus-insight-{}", std::process::id()));
        let p = d.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p.canonicalize().unwrap()
    }

    fn typed(s: &mut AppState, t: &str) -> Vec<Command> {
        let mut fx = Vec::new();
        for c in t.chars() {
            fx.extend(s.apply(Command::Edit(EditorAction::Insert(c.to_string()))));
        }
        fx
    }

    #[test]
    fn server_trigger_characters_and_snippets_drive_web_completion() {
        // Shared code, exercised with every language.
        let _langs = crate::edition::all_languages();
        let mut s = state_with(".wall {\n  ", "site.css");
        s.servers.insert(
            crate::Language::Css,
            ServerInfo {
                name: "vscode-css-language-server".into(),
                phase: ServerPhase::Running(String::new()),
                caps: lsp::ServerCaps {
                    completion_triggers: vec!['/', '-', ':'],
                    signature_triggers: Vec::new(),
                },
            },
        );
        // A word with `-` is one word in CSS; with a server, no built-in
        // keyword list is offered: only the server's answer.
        let fx = typed(&mut s, "border-c");
        assert!(
            fx.iter().any(|c| matches!(c, Command::LspInsight { .. })),
            "{fx:?}"
        );
        let c = s.completion.as_ref().expect("waiting for the server");
        assert!(c.items.is_empty() && c.waiting.is_some());
        assert_eq!(c.anchor, ".wall {\n  ".chars().count());
        let seq = c.waiting.unwrap();
        let mut item = intellisense::CompletionItem::local("border-color", ItemKind::Property, "");
        item.from_server = true;
        (item.insert, item.caret) = intellisense::expand_snippet("border-color: $0;");
        s.apply(Command::InsightResult {
            seq,
            result: InsightResult::Completion(vec![item]),
        });
        s.apply(Command::Insight(InsightAction::Accept));
        let t = s.active_tab().unwrap();
        assert_eq!(t.buffer.rope().to_string(), ".wall {\n  border-color: ;");
        // The caret sits where the value goes.
        assert_eq!(t.buffer.cursor(), t.buffer.len_chars() - 1);
        // Typing `:` (a trigger the server announced) asks it again, saying so.
        let mut s = state_with("a { color", "x.css");
        s.servers.insert(
            crate::Language::Css,
            ServerInfo {
                name: String::new(),
                phase: ServerPhase::Running(String::new()),
                caps: lsp::ServerCaps {
                    completion_triggers: vec![':'],
                    signature_triggers: Vec::new(),
                },
            },
        );
        let fx = typed(&mut s, ":");
        assert!(
            fx.iter().any(|c| matches!(
                c,
                Command::LspInsight {
                    trigger: Some(':'),
                    ..
                }
            )),
            "{fx:?}"
        );
    }

    #[test]
    fn local_completion_opens_filters_and_inserts() {
        // Shared code, exercised with every language.
        let _langs = crate::edition::all_languages();
        let mut s = state_with("fn carve_maze() {}\nfn main() {\n    ", "main.rs");
        typed(&mut s, "car");
        let c = s.completion.as_ref().expect("popup opens while typing");
        assert_eq!(c.current().unwrap().label, "carve_maze");
        typed(&mut s, "v");
        assert_eq!(
            s.completion.as_ref().unwrap().current().unwrap().label,
            "carve_maze"
        );
        s.apply(Command::Insight(InsightAction::Accept));
        assert!(s.completion.is_none());
        let text = s.active_tab().unwrap().buffer.rope().to_string();
        assert!(text.ends_with("    carve_maze"), "{text:?}");
        // A space closes the popup; Escape too.
        typed(&mut s, " ma");
        assert!(s.completion.is_some());
        s.apply(Command::Insight(InsightAction::Cancel));
        assert!(s.completion.is_none());
        // Ctrl+Space with nothing typed lists keywords.
        typed(&mut s, " ");
        s.apply(Command::Insight(InsightAction::Complete));
        let c = s.completion.as_ref().unwrap();
        assert!(c.visible.len() > 10 && c.items.iter().any(|i| i.label == "match"));
        s.apply(Command::Insight(InsightAction::Nav(-1)));
        assert_eq!(
            s.completion.as_ref().unwrap().selected,
            s.completion.as_ref().unwrap().visible.len() - 1,
            "wraps"
        );
    }

    #[test]
    fn server_answers_replace_local_items_and_drive_navigation() {
        // Shared code, exercised with every language.
        let _langs = crate::edition::all_languages();
        let mut s = state_with(
            "struct Maze;\nfn main() {\n    let m = Maze;\n    m",
            "main.rs",
        );
        s.servers.insert(
            crate::Language::Rust,
            ServerInfo {
                name: "rust-analyzer".into(),
                phase: ServerPhase::Running(String::new()),
                caps: Default::default(),
            },
        );
        let fx = typed(&mut s, ".");
        let Some(Command::LspInsight {
            kind,
            seq,
            line,
            col,
            ..
        }) = fx
            .iter()
            .find(|c| matches!(c, Command::LspInsight { .. }))
            .cloned()
        else {
            panic!("asks the server after '.': {fx:?}");
        };
        assert_eq!((kind, line, col), (InsightKind::Completion, 3, 6));
        let mut item =
            intellisense::CompletionItem::local("solve()", ItemKind::Method, "fn(&self) -> Path");
        item.from_server = true;
        item.filter = "solve".into();
        s.apply(Command::InsightResult {
            seq,
            result: InsightResult::Completion(vec![item]),
        });
        assert_eq!(
            s.completion.as_ref().unwrap().current().unwrap().detail,
            "fn(&self) -> Path"
        );
        typed(&mut s, "so");
        s.apply(Command::Insight(InsightAction::Accept));
        let t = s.active_tab().unwrap();
        assert!(t.buffer.rope().to_string().ends_with("m.solve()"));
        assert_eq!(
            t.buffer.cursor(),
            t.buffer.len_chars() - 1,
            "caret inside ()"
        );
        // …and parameter info was requested for the call.
        assert!(s.signature.as_ref().unwrap().waiting.is_some());

        // Go to definition jumps to what the server says.
        let target = tmp_file("maze.rs", "\n\n\n\nstruct Maze;\n");
        s.apply(Command::Insight(InsightAction::GotoDefinition(Some(0))));
        let seq = s.pending_definition.unwrap();
        s.apply(Command::InsightResult {
            seq,
            result: InsightResult::Definition(vec![lsp::Location {
                path: target.clone(),
                line: 4,
                col: 7,
                unit: lsp::ColumnUnit::Utf16,
            }]),
        });
        let t = s.active_tab().unwrap();
        assert_eq!(t.path.as_deref(), Some(target.as_path()));
        assert_eq!(t.buffer.cursor_line_col(), LineCol { line: 4, col: 7 });
        // A stale answer is ignored.
        s.apply(Command::Insight(InsightAction::Complete));
        let before = s.completion.clone();
        s.apply(Command::InsightResult {
            seq: 1,
            result: InsightResult::Completion(vec![]),
        });
        assert_eq!(s.completion, before);
    }

    #[test]
    fn hover_and_definition_fall_back_to_the_index() {
        let mut s = state_with("ThreadSolver::new()", "main.rs");
        let solver = tmp_file("src/solver.rs", &"\n".repeat(11).to_string());
        s.index.root = solver.parent().unwrap().parent().unwrap().to_path_buf();
        s.index.symbols.push(crate::index::FileSymbols {
            path: "src/solver.rs".into(),
            symbols: vec![crate::index::Symbol {
                name: "ThreadSolver".into(),
                kind: crate::index::SymbolKind::Class,
                line: 11,
                end_line: 11,
                container: None,
            }],
        });
        s.apply(Command::Insight(InsightAction::HoverAt(3)));
        let h = s.hover.as_ref().unwrap();
        assert_eq!(
            (h.char_idx, h.text.as_str()),
            (0, "class ThreadSolver  ·  src/solver.rs:12")
        );
        s.apply(Command::Insight(InsightAction::GotoDefinition(Some(3))));
        let t = s.active_tab().unwrap();
        assert_eq!(t.path.as_deref(), Some(solver.as_path()));
        assert_eq!(t.buffer.cursor_line_col().line, 11);
        let i = s.editors.iter().position(|t| t.title == "main.rs").unwrap();
        s.active_editor = Some(i);
        s.apply(Command::Insight(InsightAction::GotoDefinition(Some(14))));
        assert!(s.status.error, "no declaration of `new`");
    }

    fn running(s: &mut AppState, lang: crate::Language) {
        s.servers.insert(
            lang,
            ServerInfo {
                name: "Daedalus Basic".into(),
                phase: ServerPhase::Running(String::new()),
                caps: lsp::ServerCaps::default(),
            },
        );
    }

    fn span(path: &str, line: usize, col: usize, end: usize) -> lsp::Span {
        lsp::Span {
            path: std::path::PathBuf::from(path),
            line,
            col,
            end_line: line,
            end_col: end,
            unit: lsp::ColumnUnit::Utf16,
        }
    }

    fn insight_seq(fx: &[Command], want: InsightKind) -> u64 {
        fx.iter()
            .find_map(|c| match c {
                Command::LspInsight { kind, seq, .. } if *kind == want => Some(*seq),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no {want:?} request in {fx:?}"))
    }

    #[test]
    fn find_usages_rename_and_highlights_go_through_the_server() {
        let _langs = crate::edition::all_languages();
        let mut s = state_with("fn carve() {}\nfn main() { carve(); }\n", "a.rs");
        // Without a server each one says what it needs.
        s.apply(Command::Edit(EditorAction::SetCursor {
            char_idx: 4,
            extend: false,
        }));
        s.apply(Command::Insight(InsightAction::FindUsages));
        assert!(s.status.error && s.status.activity.contains("language server"));
        assert!(s.highlights.is_none());

        running(&mut s, crate::Language::Rust);
        // A caret move onto a name asks for its uses in this file.
        let fx = s.apply(Command::Edit(EditorAction::SetCursor {
            char_idx: 5,
            extend: false,
        }));
        let fx: Vec<Command> = fx.into_iter().chain(s.effects.drain(..)).collect();
        let seq = insight_seq(&fx, InsightKind::Highlight);
        s.apply(Command::InsightResult {
            seq,
            result: InsightResult::Highlights(vec![
                span("/p/a.rs", 0, 3, 8),
                span("/p/a.rs", 1, 12, 17),
            ]),
        });
        let h = s.highlights.as_ref().unwrap();
        assert_eq!(h.ranges, vec![3..8, 26..31]);
        // Typing drops them until the caret moves again.
        s.apply(Command::Edit(EditorAction::Insert("x".into())));
        assert!(s.highlights.is_none());
        s.apply(Command::Edit(EditorAction::Backspace));

        // Find Usages opens the Usages window and lists the answer.
        let fx: Vec<Command> = s
            .apply(Command::Insight(InsightAction::FindUsages))
            .into_iter()
            .chain(s.effects.drain(..))
            .collect();
        let seq = insight_seq(&fx, InsightKind::References);
        assert_eq!(s.usages.as_ref().unwrap().name, "carve");
        s.apply(Command::InsightResult {
            seq,
            result: InsightResult::References(vec![
                lsp::Usage {
                    span: span("/p/a.rs", 1, 12, 17),
                    preview: "stale text on disk".into(),
                },
                lsp::Usage {
                    span: span("/p/b.rs", 0, 0, 5),
                    preview: "carve();".into(),
                },
            ]),
        });
        let u = s.usages.as_ref().unwrap();
        assert_eq!(u.items.len(), 2);
        assert_eq!(u.file_count(), 2);
        // The open tab's line, not the saved one.
        assert_eq!(u.items[0].preview, "fn main() { carve(); }");
        assert_eq!((u.items[0].start, u.items[0].end), (12, 17));
        s.apply(Command::Insight(InsightAction::OpenUsage(0)));
        let t = s.active_tab().unwrap();
        assert_eq!(t.buffer.cursor_line_col().line, 1);

        // Rename: the open tab is edited in place, the other file goes to
        // the app layer.
        s.apply(Command::Insight(InsightAction::RenameSymbol));
        assert_eq!(s.rename.as_ref().unwrap().old, "carve");
        assert!(!s.rename.as_ref().unwrap().can_confirm());
        s.apply(Command::RenameSymbolInput("dig deep".into()));
        assert!(s.rename.as_ref().unwrap().problem().is_some());
        s.apply(Command::RenameSymbolInput("dig".into()));
        let fx: Vec<Command> = s
            .apply(Command::Insight(InsightAction::RenameConfirm))
            .into_iter()
            .chain(s.effects.drain(..))
            .collect();
        assert!(fx.iter().any(|c| matches!(c,
            Command::LspInsight { kind: InsightKind::Rename, new_name: Some(n), .. } if n == "dig")));
        let seq = insight_seq(&fx, InsightKind::Rename);
        // A refusal is shown in the dialog.
        s.apply(Command::InsightResult {
            seq,
            result: InsightResult::Rename(Err("dig is taken".into())),
        });
        assert_eq!(
            s.rename.as_ref().unwrap().error.as_deref(),
            Some("dig is taken")
        );
        let fx: Vec<Command> = s
            .apply(Command::Insight(InsightAction::RenameConfirm))
            .into_iter()
            .chain(s.effects.drain(..))
            .collect();
        let seq = insight_seq(&fx, InsightKind::Rename);
        let fx: Vec<Command> = s
            .apply(Command::InsightResult {
                seq,
                result: InsightResult::Rename(Ok(vec![
                    lsp::FileEdit {
                        path: "/p/a.rs".into(),
                        edits: vec![
                            (span("/p/a.rs", 0, 3, 8), "dig".into()),
                            (span("/p/a.rs", 1, 12, 17), "dig".into()),
                        ],
                    },
                    lsp::FileEdit {
                        path: "/p/b.rs".into(),
                        edits: vec![(span("/p/b.rs", 0, 0, 5), "dig".into())],
                    },
                ])),
            })
            .into_iter()
            .chain(s.effects.drain(..))
            .collect();
        assert!(s.rename.is_none());
        // The closed file is written first; the open tab waits for it.
        assert!(fx.iter().any(|c| matches!(c,
            Command::WriteFileEdits(f) if f.len() == 1 && f[0].path == std::path::Path::new("/p/b.rs"))));
        assert!(
            s.active_tab()
                .unwrap()
                .buffer
                .rope()
                .to_string()
                .contains("carve")
        );
        // A failed write changes nothing, here or on disk.
        let pending = s.rename_pending.clone();
        s.apply(Command::FileEditsWritten(Err(
            "b.rs: permission denied".into()
        )));
        assert!(s.rename_pending.is_none());
        assert!(
            s.active_tab()
                .unwrap()
                .buffer
                .rope()
                .to_string()
                .contains("carve")
        );
        assert!(
            s.status.activity.contains("no file was changed"),
            "{}",
            s.status.activity
        );
        // Written: now the open tab follows, and is saved (here /p does
        // not exist, so the save fails and the status says so).
        s.rename_pending = pending;
        s.apply(Command::FileEditsWritten(Ok(1)));
        let t = s.active_tab().unwrap();
        assert_eq!(
            t.buffer.rope().to_string(),
            "fn dig() {}\nfn main() { dig(); }\n"
        );
        assert!(
            s.status.activity.contains("3 places in 2 files")
                && s.status.activity.contains("not saved"),
            "{}",
            s.status.activity
        );
        // One undo puts the tab back.
        s.apply(Command::Edit(EditorAction::Undo));
        assert!(
            s.active_tab()
                .unwrap()
                .buffer
                .rope()
                .to_string()
                .contains("carve")
        );
    }
}
