//! A compact VT100 / xterm-subset terminal screen (no external parser).
//!
//! Supports what interactive shells and common CLI tools use: printing with
//! auto-wrap, C0 controls, cursor movement, erase in line/display, insert /
//! delete lines and chars, scroll regions, SGR colours (16, 256, true colour),
//! the alternate screen, application cursor keys, bracketed paste, OSC window
//! titles, and DSR / DA replies. Lines that scroll off the top of the primary
//! screen go to a bounded scrollback.

use std::collections::VecDeque;

pub const SCROLLBACK_LIMIT: usize = 10_000;
/// Largest CSI parameter honoured (xterm caps them similarly).
const MAX_PARAM: usize = 65_535;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TermColor {
    #[default]
    Default,
    /// 0–255 (0–15 are the theme's ANSI colours).
    Indexed(u8),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CellStyle {
    pub fg: TermColor,
    pub bg: TermColor,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub inverse: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub style: CellStyle,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            ch: ' ',
            style: CellStyle::default(),
        }
    }
}

pub type Row = Vec<Cell>;

#[derive(Clone, Debug, Default)]
enum Parser {
    #[default]
    Ground,
    Escape,
    /// ESC ( / ) …: skip one charset byte.
    Charset,
    Csi(String),
    Osc(String),
    /// Saw ESC inside an OSC: expect `\`.
    OscEsc(String),
}

#[derive(Clone, Copy, Debug, Default)]
struct Cursor {
    row: usize,
    col: usize,
}

#[derive(Clone, Debug)]
struct SavedPrimary {
    lines: Vec<Row>,
    cursor: Cursor,
}

#[derive(Clone, Debug)]
pub struct Screen {
    cols: usize,
    rows: usize,
    lines: Vec<Row>,
    scrollback: VecDeque<Row>,
    cursor: Cursor,
    saved_cursor: Cursor,
    /// Next printable wraps to the next line first (DEC auto-wrap).
    wrap_pending: bool,
    style: CellStyle,
    scroll_top: usize,
    /// Inclusive.
    scroll_bottom: usize,
    primary: Option<SavedPrimary>,
    parser: Parser,
    utf8: Vec<u8>,
    pub app_cursor_keys: bool,
    pub bracketed_paste: bool,
    pub cursor_visible: bool,
    pub title: String,
    /// Bytes the terminal must send back to the program (DSR / DA replies).
    responses: Vec<u8>,
}

fn blank_row(cols: usize) -> Row {
    vec![Cell::default(); cols]
}

impl Screen {
    pub fn new(cols: usize, rows: usize) -> Self {
        let (cols, rows) = (cols.max(2), rows.max(1));
        Self {
            cols,
            rows,
            lines: vec![blank_row(cols); rows],
            scrollback: VecDeque::new(),
            cursor: Cursor::default(),
            saved_cursor: Cursor::default(),
            wrap_pending: false,
            style: CellStyle::default(),
            scroll_top: 0,
            scroll_bottom: rows - 1,
            primary: None,
            parser: Parser::Ground,
            utf8: Vec::new(),
            app_cursor_keys: false,
            bracketed_paste: false,
            cursor_visible: true,
            title: String::new(),
            responses: Vec::new(),
        }
    }

    pub fn size(&self) -> (usize, usize) {
        (self.cols, self.rows)
    }

    /// (row, col) of the cursor on the visible screen.
    pub fn cursor(&self) -> (usize, usize) {
        (self.cursor.row, self.cursor.col)
    }

    pub fn in_alternate_screen(&self) -> bool {
        self.primary.is_some()
    }

    /// Scrollback lines followed by the visible screen.
    pub fn total_lines(&self) -> usize {
        self.scrollback.len() + self.rows
    }

    /// Line `i` of scrollback + screen.
    pub fn line(&self, i: usize) -> &[Cell] {
        if i < self.scrollback.len() {
            &self.scrollback[i]
        } else {
            &self.lines[i - self.scrollback.len()]
        }
    }

    /// A line's text with trailing blanks trimmed (tests, copy).
    pub fn line_text(&self, i: usize) -> String {
        let s: String = self.line(i).iter().map(|c| c.ch).collect();
        s.trim_end().to_owned()
    }

    /// Visible screen text, one string per row, trailing blanks trimmed.
    pub fn screen_text(&self) -> Vec<String> {
        (0..self.rows)
            .map(|r| self.line_text(self.scrollback.len() + r))
            .collect()
    }

    pub fn take_responses(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.responses)
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        let (cols, rows) = (cols.max(2), rows.max(1));
        if (cols, rows) == (self.cols, self.rows) {
            return;
        }
        for line in self.lines.iter_mut() {
            line.resize(cols, Cell::default());
        }
        if rows < self.rows {
            // Drop rows from the top (into scrollback) while the cursor stays visible.
            let excess = self.rows - rows;
            let from_top = excess.min(self.cursor.row);
            for line in self.lines.drain(..from_top) {
                if self.primary.is_none() {
                    push_scrollback(&mut self.scrollback, line);
                }
            }
            self.lines.truncate(rows);
            self.cursor.row -= from_top;
        } else {
            self.lines.resize(rows, blank_row(cols));
        }
        if let Some(p) = &mut self.primary {
            for line in p.lines.iter_mut() {
                line.resize(cols, Cell::default());
            }
            p.lines.resize(rows, blank_row(cols));
        }
        self.cols = cols;
        self.rows = rows;
        self.scroll_top = 0;
        self.scroll_bottom = rows - 1;
        self.cursor.row = self.cursor.row.min(rows - 1);
        self.cursor.col = self.cursor.col.min(cols - 1);
        self.wrap_pending = false;
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.byte(b);
        }
    }

    fn byte(&mut self, b: u8) {
        // UTF-8 continuation in progress (only in ground state).
        if !self.utf8.is_empty() {
            if b & 0xC0 == 0x80 {
                self.utf8.push(b);
                if let Ok(s) = std::str::from_utf8(&self.utf8) {
                    let c = s.chars().next().unwrap_or('\u{FFFD}');
                    self.utf8.clear();
                    self.print(c);
                } else if self.utf8.len() >= 4 {
                    self.utf8.clear();
                    self.print('\u{FFFD}');
                }
                return;
            }
            self.utf8.clear();
            self.print('\u{FFFD}');
        }
        match std::mem::take(&mut self.parser) {
            Parser::Ground => self.ground(b),
            Parser::Escape => self.escape(b),
            Parser::Charset => {}
            Parser::Csi(mut buf) => {
                if (0x40..=0x7E).contains(&b) {
                    self.csi(&buf, b as char);
                } else if b == 0x1B {
                    self.parser = Parser::Escape;
                } else if buf.len() < 64 {
                    buf.push(b as char);
                    self.parser = Parser::Csi(buf);
                }
            }
            Parser::Osc(mut buf) => match b {
                0x07 => self.osc(&buf),
                0x1B => self.parser = Parser::OscEsc(buf),
                _ => {
                    if buf.len() < 1024 {
                        buf.push(b as char);
                    }
                    self.parser = Parser::Osc(buf);
                }
            },
            Parser::OscEsc(buf) => {
                self.osc(&buf);
                if b != b'\\' {
                    self.escape(b);
                }
            }
        }
    }

    fn ground(&mut self, b: u8) {
        match b {
            0x1B => self.parser = Parser::Escape,
            b'\r' => {
                self.cursor.col = 0;
                self.wrap_pending = false;
            }
            b'\n' | 0x0B | 0x0C => self.linefeed(),
            0x08 => {
                self.cursor.col = self.cursor.col.saturating_sub(1);
                self.wrap_pending = false;
            }
            b'\t' => {
                let next = (self.cursor.col / 8 + 1) * 8;
                self.cursor.col = next.min(self.cols - 1);
            }
            0x07 | 0x00 | 0x0E | 0x0F => {}
            0x00..=0x1F | 0x7F => {}
            0x80..=0xFF => self.utf8.push(b),
            _ => self.print(b as char),
        }
    }

    fn escape(&mut self, b: u8) {
        match b {
            b'[' => self.parser = Parser::Csi(String::new()),
            b']' => self.parser = Parser::Osc(String::new()),
            b'(' | b')' | b'*' | b'+' => self.parser = Parser::Charset,
            b'7' => self.saved_cursor = self.cursor,
            b'8' => {
                self.cursor = self.saved_cursor;
                self.clamp_cursor();
            }
            b'D' => self.linefeed(),
            b'E' => {
                self.cursor.col = 0;
                self.linefeed();
            }
            b'M' => self.reverse_index(),
            b'c' => *self = Self::new(self.cols, self.rows),
            _ => {}
        }
    }

    fn osc(&mut self, buf: &str) {
        if let Some((code, text)) = buf.split_once(';')
            && matches!(code, "0" | "2")
        {
            self.title = text.to_owned();
        }
    }

    fn print(&mut self, c: char) {
        if self.wrap_pending {
            self.cursor.col = 0;
            self.linefeed();
            self.wrap_pending = false;
        }
        let row = self.cursor.row;
        let col = self.cursor.col;
        self.lines[row][col] = Cell {
            ch: c,
            style: self.style,
        };
        if col + 1 >= self.cols {
            self.wrap_pending = true;
        } else {
            self.cursor.col += 1;
        }
    }

    fn blank(&self) -> Cell {
        // Erased cells keep the current background (xterm behaviour).
        Cell {
            ch: ' ',
            style: CellStyle {
                bg: self.style.bg,
                ..CellStyle::default()
            },
        }
    }

    fn linefeed(&mut self) {
        self.wrap_pending = false;
        if self.cursor.row == self.scroll_bottom {
            self.scroll_up(1);
        } else if self.cursor.row + 1 < self.rows {
            self.cursor.row += 1;
        }
    }

    fn reverse_index(&mut self) {
        if self.cursor.row == self.scroll_top {
            self.scroll_down(1);
        } else {
            self.cursor.row = self.cursor.row.saturating_sub(1);
        }
    }

    fn scroll_up(&mut self, n: usize) {
        for _ in 0..n.min(self.scroll_bottom - self.scroll_top + 1) {
            let line = self.lines.remove(self.scroll_top);
            if self.scroll_top == 0 && self.primary.is_none() {
                push_scrollback(&mut self.scrollback, line);
            }
            let blank = vec![self.blank(); self.cols];
            self.lines.insert(self.scroll_bottom, blank);
        }
    }

    fn scroll_down(&mut self, n: usize) {
        for _ in 0..n.min(self.scroll_bottom - self.scroll_top + 1) {
            self.lines.remove(self.scroll_bottom);
            let blank = vec![self.blank(); self.cols];
            self.lines.insert(self.scroll_top, blank);
        }
    }

    fn clamp_cursor(&mut self) {
        self.cursor.row = self.cursor.row.min(self.rows - 1);
        self.cursor.col = self.cursor.col.min(self.cols - 1);
        self.wrap_pending = false;
    }

    fn erase_cells(&mut self, row: usize, from: usize, to: usize) {
        let blank = self.blank();
        let to = to.min(self.cols);
        for c in &mut self.lines[row][from.min(to)..to] {
            *c = blank;
        }
    }

    fn csi(&mut self, buf: &str, fin: char) {
        let private = buf.starts_with('?');
        let body = buf.trim_start_matches(['?', '>', '=', '<']);
        // Clamped: program output is untrusted, and `ESC[99999999999999999999C`
        // must not overflow `row + n` (a panic in debug builds).
        let params: Vec<usize> = body
            .split(';')
            .map(|p| {
                p.split(':')
                    .next()
                    .unwrap_or("")
                    .parse::<usize>()
                    .map_or(0, |v| v.min(MAX_PARAM))
            })
            .collect();
        let p = |i: usize, default: usize| -> usize {
            match params.get(i).copied() {
                Some(0) | None => default,
                Some(v) => v,
            }
        };
        let (rows, cols) = (self.rows, self.cols);
        match fin {
            'A' => {
                self.cursor.row = self.cursor.row.saturating_sub(p(0, 1)).max(
                    if self.cursor.row >= self.scroll_top {
                        self.scroll_top
                    } else {
                        0
                    },
                );
                self.wrap_pending = false;
            }
            'B' | 'e' => {
                let limit = if self.cursor.row <= self.scroll_bottom {
                    self.scroll_bottom
                } else {
                    rows - 1
                };
                self.cursor.row = (self.cursor.row + p(0, 1)).min(limit);
                self.wrap_pending = false;
            }
            'C' | 'a' => {
                self.cursor.col = (self.cursor.col + p(0, 1)).min(cols - 1);
                self.wrap_pending = false;
            }
            'D' => {
                self.cursor.col = self.cursor.col.saturating_sub(p(0, 1));
                self.wrap_pending = false;
            }
            'E' => {
                self.cursor.row = (self.cursor.row + p(0, 1)).min(rows - 1);
                self.cursor.col = 0;
            }
            'F' => {
                self.cursor.row = self.cursor.row.saturating_sub(p(0, 1));
                self.cursor.col = 0;
            }
            'G' | '`' => {
                self.cursor.col = p(0, 1) - 1;
                self.clamp_cursor();
            }
            'H' | 'f' => {
                self.cursor.row = p(0, 1) - 1;
                self.cursor.col = p(1, 1) - 1;
                self.clamp_cursor();
            }
            'd' => {
                self.cursor.row = p(0, 1) - 1;
                self.clamp_cursor();
            }
            'J' => {
                let r = self.cursor.row;
                match params.first().copied().unwrap_or(0) {
                    0 => {
                        self.erase_cells(r, self.cursor.col, cols);
                        for row in r + 1..rows {
                            self.erase_cells(row, 0, cols);
                        }
                    }
                    1 => {
                        for row in 0..r {
                            self.erase_cells(row, 0, cols);
                        }
                        self.erase_cells(r, 0, self.cursor.col + 1);
                    }
                    2 => {
                        for row in 0..rows {
                            self.erase_cells(row, 0, cols);
                        }
                    }
                    3 => self.scrollback.clear(),
                    _ => {}
                }
            }
            'K' => {
                let r = self.cursor.row;
                match params.first().copied().unwrap_or(0) {
                    0 => self.erase_cells(r, self.cursor.col, cols),
                    1 => self.erase_cells(r, 0, self.cursor.col + 1),
                    2 => self.erase_cells(r, 0, cols),
                    _ => {}
                }
            }
            'X' => {
                let (r, c) = (self.cursor.row, self.cursor.col);
                self.erase_cells(r, c, c + p(0, 1));
            }
            'L' | 'M' => {
                let r = self.cursor.row;
                if (self.scroll_top..=self.scroll_bottom).contains(&r) {
                    let saved_top = self.scroll_top;
                    self.scroll_top = r;
                    if fin == 'L' {
                        self.scroll_down(p(0, 1));
                    } else {
                        // Deleted lines never enter scrollback.
                        let n = p(0, 1).min(self.scroll_bottom - r + 1);
                        for _ in 0..n {
                            self.lines.remove(r);
                            let blank = vec![self.blank(); cols];
                            self.lines.insert(self.scroll_bottom, blank);
                        }
                    }
                    self.scroll_top = saved_top;
                    self.cursor.col = 0;
                }
            }
            '@' => {
                let (r, c) = (self.cursor.row, self.cursor.col);
                let blank = self.blank();
                for _ in 0..p(0, 1).min(cols - c) {
                    self.lines[r].insert(c, blank);
                    self.lines[r].pop();
                }
            }
            'P' => {
                let (r, c) = (self.cursor.row, self.cursor.col);
                let blank = self.blank();
                for _ in 0..p(0, 1).min(cols - c) {
                    self.lines[r].remove(c);
                    self.lines[r].push(blank);
                }
            }
            'S' => self.scroll_up(p(0, 1)),
            'T' if !private => self.scroll_down(p(0, 1)),
            'm' => self.sgr(&params),
            'r' => {
                let top = p(0, 1) - 1;
                let bottom = p(1, rows) - 1;
                if top < bottom && bottom < rows {
                    self.scroll_top = top;
                    self.scroll_bottom = bottom;
                    self.cursor = Cursor::default();
                    self.wrap_pending = false;
                }
            }
            's' if !private => self.saved_cursor = self.cursor,
            'u' if !private => {
                self.cursor = self.saved_cursor;
                self.clamp_cursor();
            }
            'h' | 'l' if private => {
                let on = fin == 'h';
                for &mode in &params {
                    self.private_mode(mode, on);
                }
            }
            'n' if !private => match p(0, 0) {
                5 => self.responses.extend_from_slice(b"\x1b[0n"),
                6 => {
                    let reply = format!("\x1b[{};{}R", self.cursor.row + 1, self.cursor.col + 1);
                    self.responses.extend_from_slice(reply.as_bytes());
                }
                _ => {}
            },
            'c' if !buf.starts_with('>') => self.responses.extend_from_slice(b"\x1b[?6c"),
            _ => {}
        }
    }

    fn private_mode(&mut self, mode: usize, on: bool) {
        match mode {
            1 => self.app_cursor_keys = on,
            25 => self.cursor_visible = on,
            2004 => self.bracketed_paste = on,
            47 | 1047 | 1049 => {
                if on && self.primary.is_none() {
                    if mode == 1049 {
                        self.saved_cursor = self.cursor;
                    }
                    let lines =
                        std::mem::replace(&mut self.lines, vec![blank_row(self.cols); self.rows]);
                    self.primary = Some(SavedPrimary {
                        lines,
                        cursor: self.cursor,
                    });
                    self.cursor = Cursor::default();
                } else if !on && let Some(p) = self.primary.take() {
                    self.lines = p.lines;
                    self.cursor = if mode == 1049 {
                        self.saved_cursor
                    } else {
                        p.cursor
                    };
                    self.clamp_cursor();
                }
                self.scroll_top = 0;
                self.scroll_bottom = self.rows - 1;
            }
            _ => {}
        }
    }

    fn sgr(&mut self, params: &[usize]) {
        let mut i = 0;
        let s = &mut self.style;
        if params.is_empty() {
            *s = CellStyle::default();
            return;
        }
        while i < params.len() {
            match params[i] {
                0 => *s = CellStyle::default(),
                1 => s.bold = true,
                2 => s.dim = true,
                3 => s.italic = true,
                4 => s.underline = true,
                7 => s.inverse = true,
                22 => {
                    s.bold = false;
                    s.dim = false;
                }
                23 => s.italic = false,
                24 => s.underline = false,
                27 => s.inverse = false,
                n @ 30..=37 => s.fg = TermColor::Indexed((n - 30) as u8),
                39 => s.fg = TermColor::Default,
                n @ 40..=47 => s.bg = TermColor::Indexed((n - 40) as u8),
                49 => s.bg = TermColor::Default,
                n @ 90..=97 => s.fg = TermColor::Indexed((n - 90 + 8) as u8),
                n @ 100..=107 => s.bg = TermColor::Indexed((n - 100 + 8) as u8),
                n @ (38 | 48) => {
                    let color = match params.get(i + 1) {
                        Some(5) => {
                            let c = params.get(i + 2).copied().unwrap_or(0).min(255) as u8;
                            i += 2;
                            Some(TermColor::Indexed(c))
                        }
                        Some(2) => {
                            let g =
                                |k: usize| params.get(i + k).copied().unwrap_or(0).min(255) as u8;
                            let c = TermColor::Rgb(g(2), g(3), g(4));
                            i += 4;
                            Some(c)
                        }
                        _ => None,
                    };
                    if let Some(c) = color {
                        if n == 38 {
                            s.fg = c;
                        } else {
                            s.bg = c;
                        }
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }
}

fn push_scrollback(scrollback: &mut VecDeque<Row>, line: Row) {
    if scrollback.len() >= SCROLLBACK_LIMIT {
        scrollback.pop_front();
    }
    scrollback.push_back(line);
}

/// Bytes a key press sends to the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TermKey {
    Enter,
    Backspace,
    Tab,
    Escape,
    Up,
    Down,
    Right,
    Left,
    Home,
    End,
    PageUp,
    PageDown,
    Delete,
    Insert,
    /// Ctrl + a letter (`'a'..='z'`).
    Ctrl(char),
}

pub fn key_bytes(key: TermKey, app_cursor_keys: bool) -> Vec<u8> {
    let arrow = |c: u8| {
        if app_cursor_keys {
            vec![0x1B, b'O', c]
        } else {
            vec![0x1B, b'[', c]
        }
    };
    match key {
        TermKey::Enter => b"\r".to_vec(),
        TermKey::Backspace => vec![0x7F],
        TermKey::Tab => b"\t".to_vec(),
        TermKey::Escape => vec![0x1B],
        TermKey::Up => arrow(b'A'),
        TermKey::Down => arrow(b'B'),
        TermKey::Right => arrow(b'C'),
        TermKey::Left => arrow(b'D'),
        TermKey::Home => arrow(b'H'),
        TermKey::End => arrow(b'F'),
        TermKey::PageUp => b"\x1b[5~".to_vec(),
        TermKey::PageDown => b"\x1b[6~".to_vec(),
        TermKey::Delete => b"\x1b[3~".to_vec(),
        TermKey::Insert => b"\x1b[2~".to_vec(),
        TermKey::Ctrl(c) => {
            let c = c.to_ascii_lowercase();
            if c.is_ascii_lowercase() {
                vec![c as u8 - b'a' + 1]
            } else {
                Vec::new()
            }
        }
    }
}

/// Text to send for a paste (wrapped when the program enabled bracketed paste).
pub fn paste_bytes(text: &str, bracketed: bool) -> Vec<u8> {
    let text = text.replace("\r\n", "\r").replace('\n', "\r");
    if bracketed {
        [b"\x1b[200~".as_slice(), text.as_bytes(), b"\x1b[201~"].concat()
    } else {
        text.into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(input: &str) -> Screen {
        let mut s = Screen::new(10, 3);
        s.feed(input.as_bytes());
        s
    }

    #[test]
    fn huge_csi_parameters_do_not_overflow() {
        let big = "99999999999999999999999";
        let mut s = screen("ab");
        for fin in [
            'A', 'B', 'C', 'D', 'E', 'G', 'H', 'X', 'L', 'M', '@', 'P', 'S', 'T', 'd',
        ] {
            s.feed(format!("\x1b[{big}{fin}\x1b[{}{fin}", usize::MAX).as_bytes());
        }
        s.feed(format!("\x1b[{big};{big}H\x1b[{big};{big}r").as_bytes());
        let (row, col) = s.cursor();
        assert!(row < 3 && col < 10);
    }

    #[test]
    fn prints_and_handles_cr_lf() {
        let s = screen("ab\r\ncd");
        assert_eq!(s.screen_text(), ["ab", "cd", ""]);
        assert_eq!(s.cursor(), (1, 2));
        let s = screen("hello\rj");
        assert_eq!(s.screen_text()[0], "jello");
    }

    #[test]
    fn wraps_and_scrolls_into_scrollback() {
        let s = screen("0123456789abc\r\nx\r\ny");
        assert_eq!(s.screen_text(), ["abc", "x", "y"]);
        assert_eq!(s.total_lines(), 4);
        assert_eq!(s.line_text(0), "0123456789");
        // Printing in the last column does not wrap until the next char.
        let s = screen("0123456789");
        assert_eq!(s.cursor(), (0, 9));
        assert_eq!(s.screen_text()[1], "");
    }

    #[test]
    fn sgr_colours_and_reset() {
        let s = screen("\x1b[1;32mok\x1b[0m \x1b[38;5;208mx\x1b[38;2;1;2;3my\x1b[0m");
        let line = s.line(0);
        assert_eq!(line[0].style.fg, TermColor::Indexed(2));
        assert!(line[0].style.bold);
        assert_eq!(line[2].style, CellStyle::default());
        assert_eq!(line[3].style.fg, TermColor::Indexed(208));
        assert_eq!(line[4].style.fg, TermColor::Rgb(1, 2, 3));
    }

    #[test]
    fn erase_and_cursor_movement() {
        let s = screen("abcdef\x1b[3D\x1b[K");
        assert_eq!(s.screen_text()[0], "abc");
        let s = screen("abc\r\ndef\x1b[1;2H\x1b[2K");
        assert_eq!(s.screen_text(), ["", "def", ""]);
        assert_eq!(s.cursor(), (0, 1));
        let s = screen("abc\x1b[2J\x1b[H!");
        assert_eq!(s.screen_text(), ["!", "", ""]);
        let s = screen("abcdef\x1b[1;3H\x1b[2P");
        assert_eq!(s.screen_text()[0], "abef");
        let s = screen("abcdef\x1b[1;3H\x1b[2@");
        assert_eq!(s.screen_text()[0], "ab  cdef");
    }

    #[test]
    fn backspace_and_tab() {
        let s = screen("abc\x08\x08X\tY");
        assert_eq!(s.screen_text()[0], "aXc     Y");
    }

    #[test]
    fn alternate_screen_restores_primary() {
        let mut s = screen("prompt$ ");
        s.feed(b"\x1b[?1049h\x1b[Hvim stuff");
        assert!(s.in_alternate_screen());
        assert_eq!(s.screen_text()[0], "vim stuff");
        s.feed(b"\x1b[?1049l");
        assert!(!s.in_alternate_screen());
        assert_eq!(s.screen_text()[0], "prompt$");
        assert_eq!(s.cursor(), (0, 8));
    }

    #[test]
    fn utf8_split_across_feeds() {
        let mut s = Screen::new(10, 2);
        let bytes = "é→".as_bytes();
        s.feed(&bytes[..1]);
        s.feed(&bytes[1..3]);
        s.feed(&bytes[3..]);
        assert_eq!(s.screen_text()[0], "é→");
    }

    #[test]
    fn modes_titles_and_replies() {
        let mut s = screen("\x1b]0;my title\x07\x1b[?1h\x1b[?2004h\x1b[?25l");
        assert_eq!(s.title, "my title");
        assert!(s.app_cursor_keys && s.bracketed_paste && !s.cursor_visible);
        s.feed(b"ab\x1b[6n");
        assert_eq!(s.take_responses(), b"\x1b[1;3R");
        s.feed(b"\x1b]2;other\x1b\\x");
        assert_eq!(s.title, "other");
        assert_eq!(s.screen_text()[0], "abx");
    }

    #[test]
    fn scroll_region_and_insert_delete_lines() {
        let mut s = Screen::new(5, 4);
        s.feed(b"1\r\n2\r\n3\r\n4");
        s.feed(b"\x1b[2;3r\x1b[2;1H\x1b[M");
        assert_eq!(s.screen_text(), ["1", "3", "", "4"]);
        s.feed(b"\x1b[2;1H\x1b[L");
        assert_eq!(s.screen_text(), ["1", "", "3", "4"]);
        // A linefeed at the region bottom scrolls only the region.
        s.feed(b"\x1b[3;1H\nX");
        assert_eq!(s.screen_text(), ["1", "3", "X", "4"]);
        assert_eq!(s.total_lines(), 4, "region scrolls skip scrollback");
    }

    #[test]
    fn resize_keeps_cursor_line_visible() {
        let mut s = Screen::new(10, 4);
        s.feed(b"a\r\nb\r\nc\r\nd");
        s.resize(6, 2);
        assert_eq!(s.screen_text(), ["c", "d"]);
        assert_eq!(s.cursor(), (1, 1));
        assert_eq!(s.line_text(0), "a");
        s.resize(6, 3);
        assert_eq!(s.size(), (6, 3));
    }

    #[test]
    fn key_encoding() {
        assert_eq!(key_bytes(TermKey::Up, false), b"\x1b[A");
        assert_eq!(key_bytes(TermKey::Up, true), b"\x1bOA");
        assert_eq!(key_bytes(TermKey::Ctrl('c'), false), [3]);
        assert_eq!(paste_bytes("a\nb", true), b"\x1b[200~a\rb\x1b[201~");
    }
}
