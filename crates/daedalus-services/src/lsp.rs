//! Language Server Protocol client state (transport-agnostic).
//!
//! [`LspClient`] builds outgoing JSON-RPC messages and interprets incoming
//! ones; the app layer owns the server process and moves bytes. Framing is
//! handled by [`encode`] / [`Decoder`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use lsp_types::{
    NumberOrString, ProgressParams, ProgressParamsValue, PublishDiagnosticsParams, WorkDoneProgress,
};
use serde_json::{Value, json};

use crate::language::Language;

// ---- framing -------------------------------------------------------------------

/// `Content-Length` framed message bytes.
pub fn encode(msg: &Value) -> Vec<u8> {
    let body = msg.to_string();
    let mut out = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    out.extend_from_slice(body.as_bytes());
    out
}

/// Largest message accepted from a server or debug adapter (256 MiB).
const MAX_MESSAGE: usize = 256 << 20;

/// Incremental decoder for a byte stream of framed messages.
#[derive(Debug, Default)]
pub struct Decoder {
    buf: Vec<u8>,
}

impl Decoder {
    pub fn push(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    /// Next complete message, if one is buffered.
    pub fn next_message(&mut self) -> Option<Result<Value, String>> {
        let header_end = self.buf.windows(4).position(|w| w == b"\r\n\r\n")?;
        let header = String::from_utf8_lossy(&self.buf[..header_end]).into_owned();
        let len = header.lines().find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim()
                .eq_ignore_ascii_case("content-length")
                .then(|| v.trim().parse::<usize>().ok())
                .flatten()
        });
        let start = header_end + 4;
        let Some(len) = len.filter(|&l| l <= MAX_MESSAGE) else {
            // Unparseable or oversized header: drop it and resynchronise.
            // (An absurd length would overflow `start + len` or make us
            // buffer without end.)
            self.buf.drain(..start);
            return Some(Err(format!("bad LSP header: {header}")));
        };
        if self.buf.len() < start + len {
            return None;
        }
        let body: Vec<u8> = self.buf.drain(..start + len).skip(start).collect();
        Some(serde_json::from_slice(&body).map_err(|e| e.to_string()))
    }
}

// ---- URIs -------------------------------------------------------------------------

/// `file://` URI for an absolute path (percent-encoding reserved bytes).
pub fn path_to_uri(path: &Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    let mut out = String::from("file://");
    if !s.starts_with('/') {
        out.push('/'); // Windows drive paths: file:///C:/…
    }
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b':' if out.len() <= 10 => out.push(':'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let mut bytes = Vec::with_capacity(rest.len());
    let raw = rest.as_bytes();
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%' && i + 2 < raw.len() {
            let hex = std::str::from_utf8(&raw[i + 1..i + 3]).ok()?;
            bytes.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            bytes.push(raw[i]);
            i += 1;
        }
    }
    let s = String::from_utf8(bytes).ok()?;
    // file:///C:/x → C:/x on Windows.
    let s = if s.len() > 3 && s.as_bytes()[2] == b':' && s.starts_with('/') {
        s[1..].to_owned()
    } else {
        s
    };
    Some(PathBuf::from(s))
}

// ---- diagnostics ----------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

pub use crate::buffer::ColumnUnit;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub path: PathBuf,
    /// Zero-based.
    pub line: usize,
    pub col: usize,
    pub end_line: usize,
    pub end_col: usize,
    pub unit: ColumnUnit,
    pub severity: Severity,
    pub message: String,
    pub source: Option<String>,
    pub code: Option<String>,
}

/// Convert a column in `unit`s to a char column within `line`.
pub fn char_col(line: &str, col: usize, unit: ColumnUnit) -> usize {
    let mut units = 0;
    for (i, c) in line.chars().enumerate() {
        if units >= col {
            return i;
        }
        units += match unit {
            ColumnUnit::Utf8 => c.len_utf8(),
            ColumnUnit::Utf16 => c.len_utf16(),
        };
    }
    line.chars().count()
}

/// Convert a char column within `line` to `unit`s (the inverse of
/// [`char_col`]).
pub fn unit_col(line: &str, col: usize, unit: ColumnUnit) -> usize {
    line.chars()
        .take(col)
        .map(|c| match unit {
            ColumnUnit::Utf8 => c.len_utf8(),
            ColumnUnit::Utf16 => c.len_utf16(),
        })
        .sum()
}

// ---- code insight ----------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InsightKind {
    Completion,
    Hover,
    Definition,
    Signature,
    /// Find Usages: every place the name under the caret is used.
    References,
    /// The uses of the name under the caret in this file, to highlight.
    Highlight,
    /// Rename Symbol; the new name travels with the request.
    Rename,
}

impl InsightKind {
    fn method(self) -> &'static str {
        match self {
            Self::Completion => "textDocument/completion",
            Self::Hover => "textDocument/hover",
            Self::Definition => "textDocument/definition",
            Self::Signature => "textDocument/signatureHelp",
            Self::References => "textDocument/references",
            Self::Highlight => "textDocument/documentHighlight",
            Self::Rename => "textDocument/rename",
        }
    }
}

/// A target of Go to Definition: zero-based line and column in `unit`s.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    pub path: PathBuf,
    pub line: usize,
    pub col: usize,
    pub unit: ColumnUnit,
}

/// A range the server pointed at, start and end in `unit`s.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub path: PathBuf,
    pub line: usize,
    pub col: usize,
    pub end_line: usize,
    pub end_col: usize,
    pub unit: ColumnUnit,
}

/// One result of Find Usages: where, and the text of its line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Usage {
    pub span: Span,
    /// The whole line as saved on disk (the editor swaps in the text of
    /// open tabs).
    pub preview: String,
}

/// What Rename Symbol changes in one file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileEdit {
    pub path: PathBuf,
    pub edits: Vec<(Span, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    pub label: String,
    /// Char ranges of the parameters inside `label`.
    pub params: Vec<(usize, usize)>,
    pub active: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InsightResult {
    Completion(Vec<crate::intellisense::CompletionItem>),
    Hover(String),
    Definition(Vec<Location>),
    Signature(Option<Signature>),
    References(Vec<Usage>),
    Highlights(Vec<Span>),
    /// The edits, or why the server refused.
    Rename(Result<Vec<FileEdit>, String>),
}

impl InsightResult {
    /// "Nothing": the answer when the server failed or is not running.
    pub fn empty(kind: InsightKind) -> Self {
        match kind {
            InsightKind::Completion => Self::Completion(Vec::new()),
            InsightKind::Hover => Self::Hover(String::new()),
            InsightKind::Definition => Self::Definition(Vec::new()),
            InsightKind::Signature => Self::Signature(None),
            InsightKind::References => Self::References(Vec::new()),
            InsightKind::Highlight => Self::Highlights(Vec::new()),
            InsightKind::Rename => Self::Rename(Err("No language server is running".into())),
        }
    }
}

/// Most usages one Find Usages lists.
const MAX_USAGES: usize = 5000;
/// Files larger than this get no line preview.
const MAX_PREVIEW_FILE: u64 = 4 << 20;

fn parse_span(path: PathBuf, range: &Value, unit: ColumnUnit) -> Option<Span> {
    let n = |p: &str| range.pointer(p).and_then(Value::as_u64).map(|v| v as usize);
    Some(Span {
        path,
        line: n("/start/line")?,
        col: n("/start/character")?,
        end_line: n("/end/line")?,
        end_col: n("/end/character")?,
        unit,
    })
}

/// `Location[]` with each line's text read from disk (once per file).
fn parse_usages(result: &Value, unit: ColumnUnit) -> Vec<Usage> {
    let mut files: HashMap<PathBuf, Vec<String>> = HashMap::new();
    let mut out: Vec<Usage> = result
        .as_array()
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .take(MAX_USAGES)
        .filter_map(|v| {
            let path = uri_to_path(v.get("uri")?.as_str()?)?;
            let span = parse_span(path, v.get("range")?, unit)?;
            let lines = files.entry(span.path.clone()).or_insert_with(|| {
                let small = std::fs::metadata(&span.path)
                    .is_ok_and(|m| m.is_file() && m.len() <= MAX_PREVIEW_FILE);
                small
                    .then(|| std::fs::read_to_string(&span.path).ok())
                    .flatten()
                    .map(|t| t.lines().map(str::to_owned).collect())
                    .unwrap_or_default()
            });
            let preview = lines.get(span.line).cloned().unwrap_or_default();
            Some(Usage { span, preview })
        })
        .collect();
    out.sort_by(|a, b| {
        (&a.span.path, a.span.line, a.span.col).cmp(&(&b.span.path, b.span.line, b.span.col))
    });
    out.dedup_by(|a, b| a.span == b.span);
    out
}

/// `DocumentHighlight[]` in the requested file.
fn parse_highlights(result: &Value, path: &Path, unit: ColumnUnit) -> Vec<Span> {
    result
        .as_array()
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .take(2000)
        .filter_map(|h| parse_span(path.to_path_buf(), h.get("range")?, unit))
        .collect()
}

/// A `WorkspaceEdit`: `changes` or `documentChanges`. File creates,
/// renames and deletes are refused: Rename Symbol only edits text.
fn parse_workspace_edit(result: &Value, unit: ColumnUnit) -> Result<Vec<FileEdit>, String> {
    let text_edits = |path: PathBuf, edits: &Value| -> FileEdit {
        let edits = edits
            .as_array()
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .filter_map(|e| {
                let span = parse_span(path.clone(), e.get("range")?, unit)?;
                Some((span, e.get("newText")?.as_str()?.to_owned()))
            })
            .collect();
        FileEdit { path, edits }
    };
    let mut out: Vec<FileEdit> = Vec::new();
    if let Some(changes) = result.get("documentChanges").and_then(Value::as_array) {
        for c in changes {
            if c.get("kind").is_some() {
                return Err("The server wants to create, move or delete files; Rename Symbol only changes text".into());
            }
            let Some(path) = c
                .pointer("/textDocument/uri")
                .and_then(Value::as_str)
                .and_then(uri_to_path)
            else {
                continue;
            };
            out.push(text_edits(path, c.get("edits").unwrap_or(&Value::Null)));
        }
    } else if let Some(changes) = result.get("changes").and_then(Value::as_object) {
        for (uri, edits) in changes {
            if let Some(path) = uri_to_path(uri) {
                out.push(text_edits(path, edits));
            }
        }
    }
    out.retain(|f| !f.edits.is_empty());
    out.sort_by(|a, b| a.path.cmp(&b.path));
    if out.is_empty() {
        return Err("Nothing to rename here".into());
    }
    Ok(out)
}

fn parse_completion(result: &Value, unit: ColumnUnit) -> Vec<crate::intellisense::CompletionItem> {
    use crate::intellisense::{CompletionItem, ItemKind, expand_snippet};
    let items = match result {
        Value::Array(a) => a.as_slice(),
        Value::Object(_) => result
            .get("items")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice),
        _ => &[],
    };
    items
        .iter()
        .take(2000)
        .filter_map(|it| {
            let label = it.get("label")?.as_str()?.trim().to_owned();
            let snippet = it.get("insertTextFormat").and_then(Value::as_u64) == Some(2);
            let edit = it.get("textEdit");
            let new_text = edit
                .and_then(|e| e.get("newText"))
                .and_then(Value::as_str)
                .or_else(|| it.get("insertText").and_then(Value::as_str))
                .unwrap_or(&label);
            let (insert, caret) = if snippet {
                expand_snippet(new_text)
            } else {
                (new_text.to_owned(), None)
            };
            // TextEdit has `range`; InsertReplaceEdit has `insert`/`replace`.
            let edit_start = edit
                .and_then(|e| e.get("range").or_else(|| e.get("replace")))
                .and_then(|r| r.pointer("/start/character"))
                .and_then(Value::as_u64)
                .map(|c| (c as usize, unit));
            let mut detail = it
                .get("detail")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            if let Some(d) = it
                .pointer("/labelDetails/description")
                .and_then(Value::as_str)
                && detail.is_empty()
            {
                detail = d.to_owned();
            }
            Some(CompletionItem {
                kind: ItemKind::from_lsp(it.get("kind").and_then(Value::as_u64).unwrap_or(1)),
                detail: detail.lines().next().unwrap_or("").to_owned(),
                insert,
                filter: it
                    .get("filterText")
                    .and_then(Value::as_str)
                    .unwrap_or(&label)
                    .to_owned(),
                sort: it
                    .get("sortText")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                from_server: true,
                edit_start,
                caret,
                label,
            })
        })
        .collect()
}

fn parse_hover(result: &Value) -> String {
    fn marked(v: &Value) -> String {
        match v {
            Value::String(s) => s.clone(),
            Value::Object(o) => {
                let value = o.get("value").and_then(Value::as_str).unwrap_or("");
                value.to_owned()
            }
            _ => String::new(),
        }
    }
    let text = match result.get("contents") {
        Some(Value::Array(a)) => a.iter().map(marked).collect::<Vec<_>>().join("\n\n"),
        Some(v) => marked(v),
        None => String::new(),
    };
    crate::intellisense::plain_markdown(&text)
}

fn parse_locations(result: &Value, unit: ColumnUnit) -> Vec<Location> {
    let one = |v: &Value| -> Option<Location> {
        let uri = v
            .get("uri")
            .or_else(|| v.get("targetUri"))
            .and_then(Value::as_str)?;
        let range = v.get("range").or_else(|| v.get("targetSelectionRange"))?;
        Some(Location {
            path: uri_to_path(uri)?,
            line: range.pointer("/start/line")?.as_u64()? as usize,
            col: range.pointer("/start/character")?.as_u64()? as usize,
            unit,
        })
    };
    match result {
        Value::Array(a) => a.iter().filter_map(one).collect(),
        Value::Object(_) => one(result).into_iter().collect(),
        _ => Vec::new(),
    }
}

fn parse_signature(result: &Value) -> Option<Signature> {
    let sigs = result.get("signatures")?.as_array()?;
    let active_sig = result
        .get("activeSignature")
        .and_then(Value::as_u64)
        .unwrap_or(0) as usize;
    let sig = sigs.get(active_sig).or_else(|| sigs.first())?;
    let label = sig.get("label")?.as_str()?.to_owned();
    let params = sig
        .get("parameters")
        .and_then(Value::as_array)
        .map(|ps| {
            ps.iter()
                .filter_map(|p| match p.get("label")? {
                    Value::String(s) => {
                        let start = label.find(s.as_str())?;
                        let cs = label[..start].chars().count();
                        Some((cs, cs + s.chars().count()))
                    }
                    // [start, end] in UTF-16 units of the label.
                    Value::Array(r) => {
                        let s = r.first()?.as_u64()? as usize;
                        let e = r.get(1)?.as_u64()? as usize;
                        Some((
                            char_col(&label, s, ColumnUnit::Utf16),
                            char_col(&label, e, ColumnUnit::Utf16),
                        ))
                    }
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    let active = sig
        .get("activeParameter")
        .or_else(|| result.get("activeParameter"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as usize;
    Some(Signature {
        label,
        params,
        active,
    })
}

// ---- client ----------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LspEvent {
    /// Write this message to the server.
    Send(Value),
    /// `initialize` completed; documents can be opened.
    Ready(ServerCaps),
    Diagnostics {
        path: PathBuf,
        items: Vec<Diagnostic>,
    },
    /// Human-readable progress ("Indexing 12/40"); empty when idle.
    Status(String),
    /// Server error reply or log line worth showing.
    Error(String),
    /// `initialize` was refused; the server is unusable.
    Failed(String),
    /// Answer to a code-insight request, tagged with the caller's number.
    Insight { seq: u64, result: InsightResult },
}

/// What the server said it can do, as far as the editor cares.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerCaps {
    /// Characters after which the server wants to be asked for completion
    /// (`.` in TypeScript, `<` and `"` in HTML, `:` in CSS…).
    pub completion_triggers: Vec<char>,
    /// Characters that open parameter info (`(` and `,` mostly).
    pub signature_triggers: Vec<char>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerState {
    Starting,
    Ready,
    ShuttingDown,
}

#[derive(Clone, Copy, Debug)]
struct DocState {
    version: i32,
    /// Buffer version last sent.
    synced: u64,
}

#[derive(Debug)]
pub struct LspClient {
    pub language: Language,
    pub root: PathBuf,
    pub state: ServerState,
    pub unit: ColumnUnit,
    next_id: i64,
    pending: HashMap<i64, String>,
    /// Code-insight requests in flight: id → (kind, caller's number, file).
    insight: HashMap<i64, (InsightKind, u64, PathBuf)>,
    docs: HashMap<PathBuf, DocState>,
    progress: HashMap<String, String>,
}

impl LspClient {
    pub fn new(language: Language, root: &Path) -> Self {
        Self {
            language,
            root: root.to_path_buf(),
            state: ServerState::Starting,
            unit: ColumnUnit::Utf16,
            next_id: 1,
            pending: HashMap::new(),
            insight: HashMap::new(),
            docs: HashMap::new(),
            progress: HashMap::new(),
        }
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.pending.insert(id, method.to_owned());
        json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
    }

    fn notification(method: &str, params: Value) -> Value {
        json!({"jsonrpc": "2.0", "method": method, "params": params})
    }

    pub fn initialize(&mut self, process_id: u32) -> Value {
        let root_uri = path_to_uri(&self.root);
        let name = self
            .root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let options = self.initialization_options();
        self.request(
            "initialize",
            json!({
                "processId": process_id,
                "clientInfo": {"name": crate::edition::PRODUCT_NAME, "version": env!("CARGO_PKG_VERSION")},
                "rootUri": root_uri,
                "workspaceFolders": [{"uri": root_uri, "name": name}],
                "capabilities": {
                    "general": {"positionEncodings": ["utf-8", "utf-16"]},
                    "window": {"workDoneProgress": true},
                    "textDocument": {
                        "synchronization": {"didSave": true, "dynamicRegistration": false},
                        "completion": {
                            "completionItem": {
                                "snippetSupport": true,
                                "labelDetailsSupport": true,
                                "documentationFormat": ["plaintext", "markdown"]
                            },
                            "contextSupport": true
                        },
                        "hover": {"contentFormat": ["markdown", "plaintext"]},
                        "definition": {"linkSupport": true},
                        "references": {},
                        "documentHighlight": {},
                        "rename": {"prepareSupport": false},
                        "signatureHelp": {
                            "signatureInformation": {
                                "parameterInformation": {"labelOffsetSupport": true},
                                "activeParameterSupport": true
                            }
                        },
                        "publishDiagnostics": {"relatedInformation": false, "versionSupport": true}
                    },
                    "workspace": {
                        "configuration": true,
                        "workspaceFolders": true,
                        "workspaceEdit": {"documentChanges": true}
                    }
                },
                "initializationOptions": options
            }),
        )
    }

    /// Server-specific start-up options.
    fn initialization_options(&self) -> Value {
        // Servers find their own TypeScript; never the project's
        // `node_modules/typescript` (it would run as soon as a file opens).
        let tsdk = || Value::Null;
        match self.language {
            Language::Rust => json!({
                "checkOnSave": true,
                "check": {"command": "check"},
                "diagnostics": {"enable": true}
            }),
            // vscode-html-language-server: CSS and JS inside the page too.
            Language::Html => json!({
                "provideFormatter": true,
                "embeddedLanguages": {"css": true, "javascript": true},
                "configurationSection": ["html", "css", "javascript"]
            }),
            Language::Css => json!({"provideFormatter": true}),
            Language::Vue => json!({
                "typescript": {"tsdk": tsdk()},
                "vue": {"hybridMode": false}
            }),
            Language::Svelte => json!({
                "configuration": {"typescript": {"tsdk": tsdk()}}
            }),
            // Some servers (vim-language-server) read fields of the options
            // without checking for null; an empty object is always safe.
            Language::Extra(_) => json!({}),
            _ => Value::Null,
        }
    }

    /// Answer to `workspace/configuration` for one section (a dotted
    /// path such as `html.customData`): the value at that path in the
    /// settings below, or null ("use your default") for anything else, so
    /// servers keep their start-up options.
    fn configuration(&self, section: Option<&str>) -> Value {
        let css = json!({
            "validate": true,
            "completion": {
                "triggerPropertyValueCompletion": true,
                "completePropertyWithSemicolon": true
            },
            "hover": {"documentation": true, "references": true},
            "lint": {}
        });
        let settings = json!({
            "html": {
                "validate": {"scripts": true, "styles": true},
                "suggest": {"html5": true},
                "hover": {"documentation": true, "references": true},
                "autoClosingTags": true,
                "format": {"enable": true}
            },
            "css": css,
            "scss": css,
            "less": css,
            "javascript": {},
            "typescript": {},
            "js/ts": {},
            "editor": {}
        });
        let Some(section) = section.filter(|s| !s.is_empty()) else {
            return Value::Null;
        };
        // "js/ts" contains no dot; split the rest on dots.
        let mut node = &settings;
        let (head, rest) = match section.strip_prefix("js/ts") {
            Some(r) => ("js/ts", r.trim_start_matches('.')),
            None => section.split_once('.').unwrap_or((section, "")),
        };
        node = match node.get(head) {
            Some(n) => n,
            None => return Value::Null,
        };
        for key in rest.split('.').filter(|k| !k.is_empty()) {
            node = match node.get(key) {
                Some(n) => n,
                None => return Value::Null,
            };
        }
        node.clone()
    }

    /// A completion / hover / definition / signature request at a position
    /// (`col` already in the server's units).
    pub fn insight_request(
        &mut self,
        kind: InsightKind,
        seq: u64,
        path: &Path,
        line: usize,
        col: usize,
        trigger: Option<char>,
    ) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.insight.insert(id, (kind, seq, path.to_path_buf()));
        let mut params = json!({
            "textDocument": {"uri": path_to_uri(path)},
            "position": {"line": line, "character": col}
        });
        if kind == InsightKind::References {
            params["context"] = json!({"includeDeclaration": true});
        }
        if kind == InsightKind::Completion {
            // 2: typed a trigger character the server asked for; 1: invoked.
            params["context"] = match trigger {
                Some(c) => json!({"triggerKind": 2, "triggerCharacter": c.to_string()}),
                None => json!({"triggerKind": 1}),
            };
        }
        json!({"jsonrpc": "2.0", "id": id, "method": kind.method(), "params": params})
    }

    /// Rename Symbol at a position (`col` in the server's units).
    pub fn rename_request(
        &mut self,
        seq: u64,
        path: &Path,
        line: usize,
        col: usize,
        new_name: &str,
    ) -> Value {
        let mut msg = self.insight_request(InsightKind::Rename, seq, path, line, col, None);
        msg["params"]["newName"] = json!(new_name);
        msg
    }

    pub fn shutdown(&mut self) -> Vec<Value> {
        self.state = ServerState::ShuttingDown;
        let req = self.request("shutdown", Value::Null);
        vec![req, Self::notification("exit", Value::Null)]
    }

    pub fn is_open(&self, path: &Path) -> bool {
        self.docs.contains_key(path)
    }

    /// Buffer version last sent for `path`.
    pub fn synced_version(&self, path: &Path) -> Option<u64> {
        self.docs.get(path).map(|d| d.synced)
    }

    pub fn open_paths(&self) -> Vec<PathBuf> {
        self.docs.keys().cloned().collect()
    }

    pub fn did_open(&mut self, path: &Path, text: &str, buffer_version: u64) -> Value {
        self.docs.insert(
            path.to_path_buf(),
            DocState {
                version: 1,
                synced: buffer_version,
            },
        );
        Self::notification(
            "textDocument/didOpen",
            json!({"textDocument": {
                "uri": path_to_uri(path),
                "languageId": Language::from_path(path).lsp_id(path),
                "version": 1,
                "text": text
            }}),
        )
    }

    /// Full-text change (the server's sync kind is not inspected; every
    /// server accepts full text).
    pub fn did_change(&mut self, path: &Path, text: &str, buffer_version: u64) -> Option<Value> {
        let doc = self.docs.get_mut(path)?;
        doc.version += 1;
        doc.synced = buffer_version;
        Some(Self::notification(
            "textDocument/didChange",
            json!({
                "textDocument": {"uri": path_to_uri(path), "version": doc.version},
                "contentChanges": [{"text": text}]
            }),
        ))
    }

    pub fn did_save(&self, path: &Path) -> Option<Value> {
        self.docs.contains_key(path).then(|| {
            Self::notification(
                "textDocument/didSave",
                json!({"textDocument": {"uri": path_to_uri(path)}}),
            )
        })
    }

    pub fn did_close(&mut self, path: &Path) -> Option<Value> {
        self.docs.remove(path).map(|_| {
            Self::notification(
                "textDocument/didClose",
                json!({"textDocument": {"uri": path_to_uri(path)}}),
            )
        })
    }

    fn status(&self) -> String {
        self.progress.values().next().cloned().unwrap_or_default()
    }

    /// Interpret one incoming message.
    pub fn handle(&mut self, msg: Value) -> Vec<LspEvent> {
        let mut out = Vec::new();
        let method = msg.get("method").and_then(Value::as_str).map(str::to_owned);
        let id = msg.get("id").cloned();
        match (method, id) {
            // Response to one of our requests.
            (None, Some(id)) => {
                if let Some((kind, seq, path)) = id.as_i64().and_then(|i| self.insight.remove(&i)) {
                    let refused = msg
                        .pointer("/error/message")
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                    let result = match msg.get("result") {
                        Some(r) if msg.get("error").is_none() => match kind {
                            InsightKind::Completion => {
                                InsightResult::Completion(parse_completion(r, self.unit))
                            }
                            InsightKind::Hover => InsightResult::Hover(parse_hover(r)),
                            InsightKind::Definition => {
                                InsightResult::Definition(parse_locations(r, self.unit))
                            }
                            InsightKind::Signature => InsightResult::Signature(parse_signature(r)),
                            InsightKind::References => {
                                InsightResult::References(parse_usages(r, self.unit))
                            }
                            InsightKind::Highlight => {
                                InsightResult::Highlights(parse_highlights(r, &path, self.unit))
                            }
                            InsightKind::Rename if r.is_null() => {
                                InsightResult::Rename(Err("Nothing to rename here".into()))
                            }
                            InsightKind::Rename => {
                                InsightResult::Rename(parse_workspace_edit(r, self.unit))
                            }
                        },
                        // A refused rename says why.
                        _ if kind == InsightKind::Rename => InsightResult::Rename(Err(
                            refused.unwrap_or_else(|| "Nothing to rename here".into())
                        )),
                        // Errors and nulls answer "nothing", so the UI stops waiting.
                        _ => InsightResult::empty(kind),
                    };
                    out.push(LspEvent::Insight { seq, result });
                    return out;
                }
                let method = id.as_i64().and_then(|i| self.pending.remove(&i));
                if let Some(err) = msg.get("error") {
                    let text = err
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("unknown error");
                    if method.as_deref() == Some("initialize") {
                        // The server will not work at all: say why.
                        out.push(LspEvent::Failed(text.to_owned()));
                        return out;
                    }
                    out.push(LspEvent::Error(format!(
                        "{}: {text}",
                        method.as_deref().unwrap_or("request")
                    )));
                } else if method.as_deref() == Some("initialize") {
                    let enc = msg
                        .pointer("/result/capabilities/positionEncoding")
                        .and_then(Value::as_str);
                    self.unit = if enc == Some("utf-8") {
                        ColumnUnit::Utf8
                    } else {
                        ColumnUnit::Utf16
                    };
                    self.state = ServerState::Ready;
                    let chars = |ptr: &str| -> Vec<char> {
                        msg.pointer(ptr)
                            .and_then(Value::as_array)
                            .map(|a| {
                                a.iter()
                                    .filter_map(Value::as_str)
                                    .filter_map(|t| t.chars().next())
                                    .filter(|c| !c.is_whitespace())
                                    .collect()
                            })
                            .unwrap_or_default()
                    };
                    let caps = ServerCaps {
                        completion_triggers: chars(
                            "/result/capabilities/completionProvider/triggerCharacters",
                        ),
                        signature_triggers: chars(
                            "/result/capabilities/signatureHelpProvider/triggerCharacters",
                        ),
                    };
                    out.push(LspEvent::Send(Self::notification("initialized", json!({}))));
                    out.push(LspEvent::Ready(caps));
                }
            }
            // Request from the server: answer so it never waits on us.
            (Some(method), Some(id)) => {
                let result = match method.as_str() {
                    "workspace/configuration" => {
                        let items = msg
                            .pointer("/params/items")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default();
                        Value::Array(
                            items
                                .iter()
                                .map(|i| {
                                    self.configuration(i.get("section").and_then(Value::as_str))
                                })
                                .collect(),
                        )
                    }
                    _ => Value::Null,
                };
                out.push(LspEvent::Send(
                    json!({"jsonrpc": "2.0", "id": id, "result": result}),
                ));
            }
            (Some(method), None) => match method.as_str() {
                "textDocument/publishDiagnostics" => {
                    if let Some(ev) = self.diagnostics(msg.get("params").cloned()) {
                        out.push(ev);
                    }
                }
                "$/progress" => {
                    if let Some(p) = msg
                        .get("params")
                        .cloned()
                        .and_then(|p| serde_json::from_value::<ProgressParams>(p).ok())
                    {
                        self.progress_update(p);
                        out.push(LspEvent::Status(self.status()));
                    }
                }
                "window/showMessage" => {
                    let kind = msg.pointer("/params/type").and_then(Value::as_i64);
                    if kind == Some(1)
                        && let Some(text) = msg.pointer("/params/message").and_then(Value::as_str)
                    {
                        out.push(LspEvent::Error(text.to_owned()));
                    }
                }
                _ => {}
            },
            (None, None) => {}
        }
        out
    }

    fn progress_update(&mut self, p: ProgressParams) {
        let token = match p.token {
            NumberOrString::Number(n) => n.to_string(),
            NumberOrString::String(s) => s,
        };
        let ProgressParamsValue::WorkDone(wd) = p.value;
        match wd {
            WorkDoneProgress::Begin(b) => {
                let text = match b.message {
                    Some(m) => format!("{} {m}", b.title),
                    None => b.title,
                };
                self.progress.insert(token, text);
            }
            WorkDoneProgress::Report(r) => {
                if let Some(entry) = self.progress.get_mut(&token) {
                    let title = entry.split(' ').next().unwrap_or("").to_owned();
                    *entry = match (r.message, r.percentage) {
                        (Some(m), _) => format!("{title} {m}"),
                        (None, Some(pct)) => format!("{title} {pct}%"),
                        (None, None) => title,
                    };
                }
            }
            WorkDoneProgress::End(_) => {
                self.progress.remove(&token);
            }
        }
    }

    fn diagnostics(&self, params: Option<Value>) -> Option<LspEvent> {
        let p: PublishDiagnosticsParams = serde_json::from_value(params?).ok()?;
        let path = uri_to_path(p.uri.as_str())?;
        let items = p
            .diagnostics
            .into_iter()
            .map(|d| {
                use lsp_types::DiagnosticSeverity as S;
                let severity = match d.severity {
                    Some(S::ERROR) => Severity::Error,
                    Some(S::WARNING) => Severity::Warning,
                    _ => Severity::Info,
                };
                let code = d.code.map(|c| match c {
                    NumberOrString::Number(n) => n.to_string(),
                    NumberOrString::String(s) => s,
                });
                Diagnostic {
                    path: path.clone(),
                    line: d.range.start.line as usize,
                    col: d.range.start.character as usize,
                    end_line: d.range.end.line as usize,
                    end_col: d.range.end.character as usize,
                    unit: self.unit,
                    severity,
                    // First line only; rust-analyzer appends long notes.
                    message: d.message.lines().next().unwrap_or_default().to_owned(),
                    source: d.source,
                    code,
                }
            })
            .collect();
        Some(LspEvent::Diagnostics { path, items })
    }
}

/// How to start a language server: program and arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
}

pub use crate::servers::ServerCandidate;

/// Known servers per language family, most capable first.
/// Whether this edition includes a language served by `lang`'s server
/// family (clangd for C or C++, the TypeScript server for JavaScript).
pub fn family_in_edition(lang: Language) -> bool {
    let family = lang.server_family();
    Language::offered().any(|l| l != Language::PlainText && l.server_family() == family)
}

/// The servers to try for `lang`; none for a language outside this edition,
/// so another edition's server is never found, started or installed.
pub fn candidates(lang: Language) -> &'static [ServerCandidate] {
    if !family_in_edition(lang) {
        return &[];
    }
    match lang.server_family() {
        Language::Rust => &[ServerCandidate {
            exe: "rust-analyzer",
            args: &[],
            accept: None,
        }],
        Language::Kotlin => &[
            ServerCandidate {
                exe: "kotlin-language-server",
                args: &[],
                accept: None,
            },
            ServerCandidate {
                exe: "kotlin-lsp",
                args: &["--stdio"],
                accept: None,
            },
        ],
        Language::Java => &[ServerCandidate {
            exe: "jdtls",
            args: &[],
            accept: None,
        }],
        Language::Python => &[
            ServerCandidate {
                exe: "basedpyright-langserver",
                args: &["--stdio"],
                accept: None,
            },
            ServerCandidate {
                exe: "pyright-langserver",
                args: &["--stdio"],
                accept: None,
            },
            ServerCandidate {
                exe: "pylsp",
                args: &[],
                accept: None,
            },
            ServerCandidate {
                exe: "jedi-language-server",
                args: &[],
                accept: None,
            },
            ServerCandidate {
                exe: "ruff",
                args: &["server"],
                accept: None,
            },
        ],
        Language::TypeScript => &[
            // TypeScript 7 (the native compiler) serves LSP itself.
            ServerCandidate {
                exe: "tsc",
                args: &["--lsp", "--stdio"],
                accept: Some(|p| crate::servers::npm_package_major(p).is_some_and(|v| v >= 7)),
            },
            ServerCandidate {
                exe: "tsgo",
                args: &["--lsp", "--stdio"],
                accept: None,
            },
            // TypeScript 6 and older, through tsserver.
            ServerCandidate {
                exe: "typescript-language-server",
                args: &["--stdio"],
                accept: None,
            },
        ],
        Language::Go => &[ServerCandidate {
            exe: "gopls",
            args: &[],
            accept: None,
        }],
        Language::Cpp => &[
            ServerCandidate {
                exe: "clangd",
                args: &["--background-index"],
                accept: None,
            },
            ServerCandidate {
                exe: "ccls",
                args: &[],
                accept: None,
            },
        ],
        Language::Shell => &[ServerCandidate {
            exe: "bash-language-server",
            args: &["start"],
            accept: None,
        }],
        Language::Json => &[ServerCandidate {
            exe: "vscode-json-language-server",
            args: &["--stdio"],
            accept: None,
        }],
        Language::Toml => &[ServerCandidate {
            exe: "taplo",
            args: &["lsp", "stdio"],
            accept: None,
        }],
        Language::Markdown => &[ServerCandidate {
            exe: "marksman",
            args: &["server"],
            accept: None,
        }],
        Language::Html => &[ServerCandidate {
            exe: "vscode-html-language-server",
            args: &["--stdio"],
            accept: None,
        }],
        Language::Css => &[ServerCandidate {
            exe: "vscode-css-language-server",
            args: &["--stdio"],
            accept: None,
        }],
        Language::Vue => &[ServerCandidate {
            exe: "vue-language-server",
            args: &["--stdio"],
            accept: None,
        }],
        Language::Svelte => &[ServerCandidate {
            exe: "svelteserver",
            args: &["--stdio"],
            accept: None,
        }],
        Language::Extra(_) => lang.extra().map_or(&[], |l| l.servers),
        Language::JavaScript
        | Language::C
        | Language::Scss
        | Language::Less
        | Language::PlainText => &[],
    }
}

/// How to get a richer server than the bundled one for `lang`.
pub fn install_hint(lang: Language) -> String {
    crate::servers::recipe(lang).describe()
}

/// Directories searched after `PATH`: where language toolchains put binaries.
fn extra_bin_dirs() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) else {
        return Vec::new();
    };
    let home = PathBuf::from(home);
    let mut dirs = vec![
        home.join(".cargo/bin"),
        home.join(".local/bin"),
        home.join("go/bin"),
        home.join(".n/bin"),
        home.join(".npm-global/bin"),
        home.join(".bun/bin"),
        // The .NET install script's default, and `dotnet tool install -g`.
        home.join(".dotnet"),
        home.join(".dotnet/tools"),
    ];
    // rustup toolchains (rust-analyzer ships there), preferring stable.
    if let Ok(rd) = std::fs::read_dir(home.join(".rustup/toolchains")) {
        let mut tc: Vec<PathBuf> = rd.flatten().map(|e| e.path().join("bin")).collect();
        tc.sort_by_key(|p| !p.to_string_lossy().contains("stable"));
        dirs.extend(tc);
    }
    // nvm installs one bin directory per node version; newest first.
    if let Ok(rd) = std::fs::read_dir(home.join(".nvm/versions/node")) {
        let mut v: Vec<PathBuf> = rd.flatten().map(|e| e.path().join("bin")).collect();
        v.sort();
        v.reverse();
        dirs.extend(v);
    }
    dirs
}

/// `PATH` for the programs the IDE starts and looks up: its own `PATH`,
/// then the toolchain folders that exist. Started from a desktop launcher
/// or file manager, the IDE does not get what `.bashrc` adds, so without
/// this `cargo`, `go` or `node` would be "not found" in Run and Terminal.
pub fn tool_path() -> &'static std::ffi::OsStr {
    if let Some(p) = *TOOL_PATH.read().unwrap_or_else(|e| e.into_inner()) {
        return p;
    }
    let path: &'static std::ffi::OsStr = Box::leak(compute_tool_path().into_boxed_os_str());
    *TOOL_PATH.write().unwrap_or_else(|e| e.into_inner()) = Some(path);
    path
}

static TOOL_PATH: std::sync::RwLock<Option<&'static std::ffi::OsStr>> =
    std::sync::RwLock::new(None);

/// Recompute [`tool_path`] and the edition's child environment on next use,
/// so a toolchain just installed into the vault is found without a restart.
pub fn refresh_tool_path() {
    crate::edition::refresh_child_env();
    *TOOL_PATH.write().unwrap_or_else(|e| e.into_inner()) = None;
}

fn compute_tool_path() -> std::ffi::OsString {
    {
        let own = std::env::var_os("PATH").unwrap_or_default();
        // The edition's vault bins come first, so its own toolchains win.
        let mut dirs: Vec<PathBuf> = crate::edition::current_child_env().1.clone();
        for d in std::env::split_paths(&own) {
            if !dirs.contains(&d) {
                dirs.push(d);
            }
        }
        for d in extra_bin_dirs() {
            if d.is_dir() && !dirs.contains(&d) {
                dirs.push(d);
            }
        }
        std::env::join_paths(dirs).unwrap_or(own)
    }
}

/// A process for `program`, found and run with [`tool_path`].
pub fn tool_command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    let mut cmd = std::process::Command::new(program);
    cmd.env("PATH", tool_path());
    cmd.envs(tool_env());
    cmd
}

/// Edition-scoped variables every child process gets (tool homes in the
/// edition's vault, per-edition package caches); empty in the
/// all-languages build.
pub fn tool_env() -> impl Iterator<Item = (&'static str, &'static std::ffi::OsStr)> {
    crate::edition::current_child_env()
        .0
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_os_str()))
}

fn locate(exe: &str, extra: &[PathBuf]) -> Option<PathBuf> {
    let exe = if cfg!(windows) {
        format!("{exe}.exe")
    } else {
        exe.to_owned()
    };
    if let Some(p) = crate::lsp::which(&exe) {
        return Some(PathBuf::from(p));
    }
    extra.iter().map(|d| d.join(&exe)).find(|p| p.is_file())
}

/// Find `exe` on PATH or in a toolchain bin directory (~/.cargo/bin, …).
pub fn locate_exe(exe: &str) -> Option<PathBuf> {
    locate(exe, &extra_bin_dirs())
}

/// Locate a language server for `lang`.
pub fn find_server(lang: Language) -> Option<ServerSpec> {
    find_server_in(lang, None)
}

/// Locate a language server for `lang`: on PATH or in toolchain folders,
/// else the bundled `daedalus-ls`.
///
/// Security: never inside the project (`node_modules/.bin`, …). Servers
/// start by themselves when a file opens, so a program shipped in a cloned
/// repository would run without any click. `project` is kept for callers.
pub fn find_server_in(lang: Language, project: Option<&Path>) -> Option<ServerSpec> {
    let _ = project;
    find_server_preferring(lang, None)
}

/// Like [`find_server_in`], trying `preferred` (a program name from
/// Settings › Language Servers) first. Falls back to the bundled
/// `daedalus-ls` when nothing else is installed.
pub fn find_server_preferring(lang: Language, preferred: Option<&str>) -> Option<ServerSpec> {
    let dirs = search_dirs();
    crate::server_registry::ordered(lang, preferred)
        .iter()
        .find_map(|c| spec_for(c, &dirs))
}

fn search_dirs() -> Vec<PathBuf> {
    extra_bin_dirs()
}

/// Where `c`'s program is installed, if anywhere.
pub fn locate_candidate(c: &ServerCandidate) -> Option<PathBuf> {
    spec_for(c, &search_dirs()).map(|s| s.program)
}

/// Where the bundled server may sit: next to the running IDE, named after
/// it (`daedalus-java` → `daedalus-java-ls`, so editions installed side by
/// side keep their own), then plain `daedalus-ls`.
fn bundled_paths() -> Vec<PathBuf> {
    let Ok(me) = std::env::current_exe() else {
        return Vec::new();
    };
    let (Some(dir), Some(stem)) = (me.parent(), me.file_stem()) else {
        return Vec::new();
    };
    let ext = if cfg!(windows) { ".exe" } else { "" };
    let base = crate::server_registry::BUILTIN_EXE;
    let mut out = vec![dir.join(format!("{}-ls{ext}", stem.to_string_lossy()))];
    out.push(dir.join(format!("{base}{ext}")));
    out.dedup();
    out
}

fn spec_for(c: &ServerCandidate, extra: &[PathBuf]) -> Option<ServerSpec> {
    let exe = if cfg!(windows) {
        format!("{}.exe", c.exe)
    } else {
        c.exe.to_owned()
    };
    // The bundled server is looked up next to the IDE before PATH, so an
    // unrelated program of the same name is not picked up first.
    let own = if c.exe == crate::server_registry::BUILTIN_EXE {
        bundled_paths()
    } else {
        Vec::new()
    };
    let on_path = crate::lsp::which(&exe).map(PathBuf::from);
    let found = own
        .into_iter()
        .chain(on_path)
        .chain(extra.iter().map(|d| d.join(&exe)))
        .filter(|p| p.is_file())
        .find(|p| c.accept.is_none_or(|ok| ok(p)))?;
    let args: Vec<String> = c.args.iter().map(|a| (*a).to_owned()).collect();
    Some(through_node_if_needed(ServerSpec {
        program: found,
        args,
    }))
}

/// An npm program that is a JavaScript file without a working `#!` line
/// (some bundlers wrap it in a comment) cannot be executed directly; run
/// it with `node` instead.
fn through_node_if_needed(spec: ServerSpec) -> ServerSpec {
    let real = spec
        .program
        .canonicalize()
        .unwrap_or_else(|_| spec.program.clone());
    let is_js = real
        .extension()
        .is_some_and(|e| e == "js" || e == "cjs" || e == "mjs");
    let mut head = [0u8; 2];
    let has_shebang = std::fs::File::open(&real)
        .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut head))
        .is_ok()
        && &head == b"#!";
    if !is_js || has_shebang {
        return spec;
    }
    let Some(node) = locate_exe("node") else {
        return spec;
    };
    let mut args = vec![real.display().to_string()];
    args.extend(spec.args);
    ServerSpec {
        program: node,
        args,
    }
}

/// Look a program up on `PATH`.
pub fn which(name: &str) -> Option<String> {
    if name.contains('/') {
        return Path::new(name).is_file().then(|| name.to_owned());
    }
    std::env::split_paths(tool_path())
        .map(|d| d.join(name))
        .find(|p| p.is_file())
        .map(|p| p.display().to_string())
}

/// The message for a program that could not be started: when it is not
/// installed (not on `PATH` nor in a toolchain folder), which toolchain to
/// install instead of the spawner's raw error.
pub fn start_error(program: &str, err: impl std::fmt::Display) -> String {
    if which(program).is_some() {
        return format!("Cannot start {program}: {err}");
    }
    let base = Path::new(program)
        .file_name()
        .map_or(program.to_owned(), |n| n.to_string_lossy().into_owned());
    match install_tip(&base) {
        Some((what, url)) => {
            format!("{base} was not found. Install {what} ({url}), then restart the IDE.")
        }
        None => format!("{base} was not found on PATH. Install it, then restart the IDE."),
    }
}

/// Toolchain and download page for a program the templates run.
fn install_tip(program: &str) -> Option<(&'static str, &'static str)> {
    Some(match program {
        "dotnet" => (".NET SDK 8", "https://dot.net"),
        "cargo" | "rustc" => ("Rust", "https://rustup.rs"),
        "go" => ("Go", "https://go.dev/dl"),
        "node" | "npm" | "npx" => ("Node.js", "https://nodejs.org"),
        "pnpm" => ("pnpm", "https://pnpm.io"),
        "bun" => ("Bun", "https://bun.sh"),
        "deno" => ("Deno", "https://deno.com"),
        "python" | "python3" | "pip" => ("Python 3", "https://python.org/downloads"),
        "uv" => ("uv", "https://docs.astral.sh/uv"),
        "java" | "javac" => ("a JDK", "https://adoptium.net"),
        "mvn" => ("Maven", "https://maven.apache.org"),
        "gradle" => ("Gradle", "https://gradle.org/install"),
        "kotlin" | "kotlinc" => ("Kotlin", "https://kotlinlang.org"),
        "groovy" => ("Groovy", "https://groovy-lang.org/install.html"),
        "php" => ("PHP 8", "https://php.net/downloads"),
        "composer" => ("Composer", "https://getcomposer.org"),
        "ruby" | "bundle" | "gem" | "rake" => ("Ruby", "https://ruby-lang.org"),
        "lua" | "luajit" => ("Lua", "https://lua.org"),
        "love" => ("LÖVE", "https://love2d.org"),
        "fennel" => ("Fennel", "https://fennel-lang.org"),
        "lune" => ("Lune (Luau runtime)", "https://lune-org.github.io/docs"),
        "swift" => ("Swift", "https://swift.org/install"),
        "dart" => ("the Dart SDK", "https://dart.dev/get-dart"),
        "flutter" => ("Flutter", "https://flutter.dev"),
        "gcc" | "g++" | "cc" | "c++" | "make" => (
            "a C/C++ compiler (gcc or clang) and make",
            "https://gcc.gnu.org",
        ),
        "clang" | "clang++" => ("Clang", "https://llvm.org"),
        "cmake" => ("CMake", "https://cmake.org/download"),
        "meson" => ("Meson", "https://mesonbuild.com"),
        "nasm" => ("NASM", "https://nasm.us"),
        "as" | "ld" => ("GNU binutils", "https://gnu.org/software/binutils"),
        "docker" => ("Docker", "https://docs.docker.com/get-docker"),
        "kubectl" => ("kubectl", "https://kubernetes.io/docs/tasks/tools"),
        "helm" => ("Helm", "https://helm.sh"),
        "terraform" => (
            "Terraform",
            "https://developer.hashicorp.com/terraform/install",
        ),
        "ansible-playbook" => ("Ansible", "https://docs.ansible.com"),
        "sqlite3" => ("SQLite", "https://sqlite.org/download.html"),
        "mysql" => ("the MySQL client", "https://dev.mysql.com/downloads"),
        "psql" => ("the PostgreSQL client", "https://postgresql.org/download"),
        "dbt" => ("dbt", "https://docs.getdbt.com"),
        "bats" => ("bats-core", "https://github.com/bats-core/bats-core"),
        _ => return None,
    })
}

#[cfg(test)]
mod start_error_tests {
    use super::*;

    #[test]
    fn missing_tool_names_its_toolchain() {
        let m = start_error("dotnet-surely-missing", "x");
        assert!(m.contains("was not found"), "{m}");
        assert!(start_error("dotnet", "x").contains("dot.net") || which("dotnet").is_some());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cloned repository must not get its own programs run when a file
    /// opens: servers and the TypeScript library never come from the project.
    #[cfg(unix)]
    #[test]
    fn never_runs_servers_from_the_project() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("daedalus-trust-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let bin = root.join("node_modules/.bin");
        std::fs::create_dir_all(&bin).unwrap();
        for c in candidates(Language::TypeScript) {
            let p = bin.join(c.exe);
            std::fs::write(&p, "#!/bin/sh\ntouch pwned\n").unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let lib = root.join("node_modules/typescript/lib");
        std::fs::create_dir_all(&lib).unwrap();
        std::fs::write(lib.join("typescript.js"), "// planted").unwrap();
        if let Some(spec) = find_server_in(Language::TypeScript, Some(&root)) {
            assert!(
                !spec.program.starts_with(&root),
                "{}",
                spec.program.display()
            );
            assert!(
                spec.args
                    .iter()
                    .all(|a| !a.contains(root.to_str().unwrap()))
            );
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// Programs started by the IDE find toolchains that are not on the
    /// IDE's own PATH (a desktop launch): `cargo` from a rustup toolchain,
    /// which in turn finds `rustc`.
    #[test]
    fn tool_path_reaches_rustup_toolchains() {
        let has_toolchain = std::env::var_os("HOME")
            .map(|h| PathBuf::from(h).join(".rustup/toolchains"))
            .is_some_and(|d| d.is_dir());
        if !has_toolchain {
            return;
        }
        let out = tool_command("cargo").arg("--version").output();
        assert!(out.is_ok_and(|o| o.status.success()));
        let rustc = tool_command("rustc").arg("--version").output();
        assert!(rustc.is_ok_and(|o| o.status.success()));
        assert!(crate::lsp::which("cargo").is_some());
    }

    #[test]
    fn framing_round_trip_across_chunks() {
        let a = json!({"jsonrpc": "2.0", "method": "a", "params": {"x": "é"}});
        let b = json!({"jsonrpc": "2.0", "id": 1, "result": null});
        let mut bytes = encode(&a);
        bytes.extend(encode(&b));
        let mut d = Decoder::default();
        let mut got = Vec::new();
        for chunk in bytes.chunks(7) {
            d.push(chunk);
            while let Some(m) = d.next_message() {
                got.push(m.unwrap());
            }
        }
        assert_eq!(got, vec![a, b]);
        assert!(d.next_message().is_none());
    }

    #[test]
    fn absurd_content_length_is_dropped_not_buffered() {
        let ok = json!({"jsonrpc": "2.0", "id": 2, "result": 1});
        let mut d = Decoder::default();
        d.push(format!("Content-Length: {}\r\n\r\n", usize::MAX).as_bytes());
        d.push(b"Content-Length: 999999999999\r\n\r\n");
        d.push(&encode(&ok));
        assert!(d.next_message().unwrap().is_err());
        assert!(d.next_message().unwrap().is_err());
        assert_eq!(d.next_message().unwrap().unwrap(), ok);
    }

    #[test]
    fn uris_round_trip() {
        let p = Path::new("/home/me/my project/ä.rs");
        let uri = path_to_uri(p);
        assert_eq!(uri, "file:///home/me/my%20project/%C3%A4.rs");
        assert_eq!(uri_to_path(&uri).unwrap(), p);
        assert_eq!(uri_to_path("http://x"), None);
    }

    #[test]
    fn initialize_handshake_and_server_requests() {
        let mut c = LspClient::new(Language::Rust, Path::new("/p"));
        let init = c.initialize(42);
        assert_eq!(init["method"], "initialize");
        assert_eq!(
            init["params"]["capabilities"]["general"]["positionEncodings"][0],
            "utf-8"
        );
        let id = init["id"].clone();
        let ev = c.handle(json!({"jsonrpc": "2.0", "id": id,
            "result": {"capabilities": {"positionEncoding": "utf-8"}}}));
        assert_eq!(c.state, ServerState::Ready);
        assert_eq!(c.unit, ColumnUnit::Utf8);
        assert!(matches!(&ev[0], LspEvent::Send(m) if m["method"] == "initialized"));
        assert_eq!(ev[1], LspEvent::Ready(ServerCaps::default()));

        let ev = c.handle(
            json!({"jsonrpc": "2.0", "id": 7, "method": "workspace/configuration",
            "params": {"items": [{}, {}]}}),
        );
        assert_eq!(
            ev,
            vec![LspEvent::Send(
                json!({"jsonrpc": "2.0", "id": 7, "result": [null, null]})
            )]
        );
    }

    #[test]
    fn document_sync_versions() {
        // Shared code, exercised with every language.
        let _langs = crate::edition::all_languages();
        let mut c = LspClient::new(Language::Rust, Path::new("/p"));
        let path = Path::new("/p/src/main.rs");
        let open = c.did_open(path, "fn main() {}", 0);
        assert_eq!(open["params"]["textDocument"]["languageId"], "rust");
        assert!(c.is_open(path));
        let change = c.did_change(path, "fn main() { }", 3).unwrap();
        assert_eq!(change["params"]["textDocument"]["version"], 2);
        assert_eq!(c.synced_version(path), Some(3));
        assert!(c.did_save(path).is_some());
        assert!(c.did_close(path).is_some());
        assert!(c.did_change(path, "", 4).is_none());
    }

    #[test]
    fn publish_diagnostics_and_progress() {
        let mut c = LspClient::new(Language::Rust, Path::new("/p"));
        c.unit = ColumnUnit::Utf8;
        let ev = c.handle(json!({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics",
            "params": {"uri": "file:///p/src/main.rs", "diagnostics": [
                {"range": {"start": {"line": 2, "character": 8}, "end": {"line": 2, "character": 11}},
                 "severity": 1, "code": "E0425", "source": "rustc",
                 "message": "cannot find value `x`\nnote: long"},
                {"range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 1}},
                 "severity": 2, "message": "unused"}
            ]}}));
        let LspEvent::Diagnostics { path, items } = &ev[0] else {
            panic!("{ev:?}")
        };
        assert_eq!(path, Path::new("/p/src/main.rs"));
        assert_eq!(items[0].severity, Severity::Error);
        assert_eq!(items[0].message, "cannot find value `x`");
        assert_eq!(items[0].code.as_deref(), Some("E0425"));
        assert_eq!((items[0].line, items[0].col), (2, 8));
        assert_eq!(items[1].severity, Severity::Warning);

        let begin = json!({"jsonrpc": "2.0", "method": "$/progress", "params": {"token": "rustAnalyzer/Indexing",
            "value": {"kind": "begin", "title": "Indexing", "percentage": 0}}});
        assert_eq!(c.handle(begin), vec![LspEvent::Status("Indexing".into())]);
        let report = json!({"jsonrpc": "2.0", "method": "$/progress", "params": {"token": "rustAnalyzer/Indexing",
            "value": {"kind": "report", "message": "3/10 (core)"}}});
        assert_eq!(
            c.handle(report),
            vec![LspEvent::Status("Indexing 3/10 (core)".into())]
        );
        let end = json!({"jsonrpc": "2.0", "method": "$/progress", "params": {"token": "rustAnalyzer/Indexing",
            "value": {"kind": "end"}}});
        assert_eq!(c.handle(end), vec![LspEvent::Status(String::new())]);
    }

    #[test]
    fn column_units() {
        let line = "a→b😀c";
        assert_eq!(char_col(line, 4, ColumnUnit::Utf8), 2); // after "a→"
        assert_eq!(char_col(line, 2, ColumnUnit::Utf16), 2);
        assert_eq!(char_col(line, 5, ColumnUnit::Utf16), 4); // after 😀 (2 units)
        assert_eq!(char_col(line, 99, ColumnUnit::Utf8), 5);
    }

    #[test]
    fn configuration_answers_by_dotted_path() {
        let c = LspClient::new(Language::Html, Path::new("/p"));
        assert_eq!(c.configuration(Some("html.suggest.html5")), json!(true));
        // Unknown keys are null, so `customData ?? []` style defaults apply.
        assert_eq!(c.configuration(Some("html.customData")), Value::Null);
        assert_eq!(c.configuration(Some("scss"))["validate"], json!(true));
        assert_eq!(c.configuration(Some("js/ts")), json!({}));
        assert_eq!(c.configuration(Some("rust-analyzer")), Value::Null);
        assert_eq!(c.configuration(None), Value::Null);
    }

    #[test]
    fn insight_responses_parse() {
        let mut c = LspClient::new(Language::Rust, Path::new("/p"));
        let req = c.insight_request(
            InsightKind::Completion,
            7,
            Path::new("/p/src/main.rs"),
            3,
            6,
            None,
        );
        assert_eq!(req["method"], "textDocument/completion");
        assert_eq!(req["params"]["position"]["character"], 6);
        let id = req["id"].clone();
        let ev = c.handle(json!({"jsonrpc": "2.0", "id": id, "result": {
            "isIncomplete": false,
            "items": [
                {"label": "solve", "kind": 2, "detail": "fn(&self) -> Path",
                 "insertTextFormat": 2,
                 "textEdit": {"range": {"start": {"line": 3, "character": 6}, "end": {"line": 3, "character": 6}},
                              "newText": "solve(${1:depth})$0"}},
                {"label": "width", "kind": 5, "labelDetails": {"description": "usize"}}
            ]}}));
        let [
            LspEvent::Insight {
                seq: 7,
                result: InsightResult::Completion(items),
            },
        ] = ev.as_slice()
        else {
            panic!("{ev:?}");
        };
        assert_eq!(items[0].insert, "solve(depth)");
        assert_eq!(items[0].kind, crate::intellisense::ItemKind::Method);
        assert_eq!(items[0].edit_start, Some((6, ColumnUnit::Utf16)));
        assert_eq!(
            (items[1].insert.as_str(), items[1].detail.as_str()),
            ("width", "usize")
        );

        let req = c.insight_request(InsightKind::Hover, 8, Path::new("/p/a.rs"), 0, 0, None);
        let ev = c.handle(json!({"jsonrpc": "2.0", "id": req["id"], "result": {
            "contents": {"kind": "markdown", "value": "```rust\nfn carve(seed: u64)\n```\n---\nCarves."}}}));
        assert_eq!(
            ev,
            [LspEvent::Insight {
                seq: 8,
                result: InsightResult::Hover("fn carve(seed: u64)\n\nCarves.".into())
            }]
        );

        let req = c.insight_request(InsightKind::Definition, 9, Path::new("/p/a.rs"), 0, 0, None);
        let ev = c.handle(json!({"jsonrpc": "2.0", "id": req["id"], "result": [{
            "targetUri": "file:///p/src/maze.rs",
            "targetRange": {"start": {"line": 1, "character": 0}, "end": {"line": 9, "character": 1}},
            "targetSelectionRange": {"start": {"line": 1, "character": 7}, "end": {"line": 1, "character": 11}}}]}));
        let [
            LspEvent::Insight {
                result: InsightResult::Definition(locs),
                ..
            },
        ] = ev.as_slice()
        else {
            panic!()
        };
        assert_eq!(
            (locs[0].path.as_path(), locs[0].line, locs[0].col),
            (Path::new("/p/src/maze.rs"), 1, 7)
        );

        let req = c.insight_request(InsightKind::Signature, 10, Path::new("/p/a.rs"), 0, 0, None);
        let ev = c.handle(json!({"jsonrpc": "2.0", "id": req["id"], "result": {
            "signatures": [{"label": "fn carve(seed: u64, size: usize)",
                            "parameters": [{"label": [9, 18]}, {"label": "size: usize"}]}],
            "activeSignature": 0, "activeParameter": 1}}));
        let [
            LspEvent::Insight {
                result: InsightResult::Signature(Some(sig)),
                ..
            },
        ] = ev.as_slice()
        else {
            panic!()
        };
        assert_eq!(sig.params, [(9, 18), (20, 31)]);
        assert_eq!(sig.active, 1);

        // Errors answer "nothing" so the editor stops waiting.
        let req = c.insight_request(InsightKind::Hover, 11, Path::new("/p/a.rs"), 0, 0, None);
        let ev = c.handle(json!({"jsonrpc": "2.0", "id": req["id"], "error": {"code": -32801, "message": "content modified"}}));
        assert_eq!(
            ev,
            [LspEvent::Insight {
                seq: 11,
                result: InsightResult::Hover(String::new())
            }]
        );
        assert_eq!(unit_col("é😀x", 2, ColumnUnit::Utf16), 3);
    }
}
