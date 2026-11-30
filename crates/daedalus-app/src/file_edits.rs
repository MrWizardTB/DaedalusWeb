//! Rename Symbol for files that are not open in a tab: apply a server's
//! text edits to the file on disk.
//!
//! Only the user's Rename action gets here, with edits a language server
//! returned for this project. A file that changed shape since the server
//! read it (an edit past the end of a line) is left untouched.

use std::path::Path;

use daedalus_core::lsp::{self, FileEdit};

/// Larger files are not rewritten.
const MAX_FILE: u64 = 16 << 20;

pub fn apply(f: &FileEdit) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(&f.path).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("not a regular file".into());
    }
    if meta.len() > MAX_FILE {
        return Err("file too large".into());
    }
    let text = std::fs::read_to_string(&f.path).map_err(|e| e.to_string())?;
    let out = edit_text(&text, f)?;
    if out != text {
        write_replacing(&f.path, &out).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// `text` with the edits applied (byte offsets resolved per line).
pub fn edit_text(text: &str, f: &FileEdit) -> Result<String, String> {
    // Byte offset where each line starts (after `\n`).
    let mut starts = vec![0];
    starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
    let offset = |line: usize, col: usize, unit: lsp::ColumnUnit| -> Result<usize, String> {
        let start = *starts.get(line).ok_or("the file has fewer lines")?;
        let end = starts.get(line + 1).map_or(text.len(), |&n| n - 1);
        let content = text[start..end].trim_end_matches('\r');
        if col > lsp::unit_col(content, content.chars().count(), unit) {
            return Err("the file changed since the server read it".into());
        }
        let chars = lsp::char_col(content, col, unit);
        Ok(start
            + content
                .char_indices()
                .nth(chars)
                .map_or(content.len(), |(i, _)| i))
    };
    let mut edits = Vec::with_capacity(f.edits.len());
    for (s, new) in &f.edits {
        let a = offset(s.line, s.col, s.unit)?;
        let z = offset(s.end_line, s.end_col, s.unit)?;
        if z < a {
            return Err("an edit ends before it starts".into());
        }
        edits.push((a, z, new.as_str()));
    }
    edits.sort_by_key(|&(a, z, _)| (a, z));
    if edits.windows(2).any(|w| w[1].0 < w[0].1) {
        return Err("the edits overlap".into());
    }
    let mut out = text.to_owned();
    for (a, z, new) in edits.into_iter().rev() {
        out.replace_range(a..z, new);
    }
    Ok(out)
}

/// Write through a temporary file in the same folder, then rename it over
/// the original, so a failed write never leaves half a file.
fn write_replacing(path: &Path, text: &str) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let tmp = dir.join(format!(".{name}.daedalus-rename"));
    std::fs::write(&tmp, text)?;
    if let Ok(meta) = std::fs::metadata(path) {
        let _ = std::fs::set_permissions(&tmp, meta.permissions());
    }
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use daedalus_core::lsp::{ColumnUnit, Span};
    use std::path::PathBuf;

    fn edit(line: usize, col: usize, end: usize, text: &str) -> (Span, String) {
        let span = Span {
            path: PathBuf::from("/p/a.rs"),
            line,
            col,
            end_line: line,
            end_col: end,
            unit: ColumnUnit::Utf16,
        };
        (span, text.to_owned())
    }

    #[test]
    fn edits_apply_per_line_in_utf16_and_keep_crlf() {
        let f = FileEdit {
            path: PathBuf::from("/p/a.rs"),
            edits: vec![
                edit(0, 3, 8, "dig"),
                edit(1, 5, 10, "dig"),
                edit(1, 11, 16, "dig"),
            ],
        };
        let text = "fn carve() {}\r\n/*é*/carve(carve);\r\n";
        assert_eq!(
            edit_text(text, &f).unwrap(),
            "fn dig() {}\r\n/*é*/dig(dig);\r\n"
        );
        // Past the end of a line: the file changed, nothing is written.
        let bad = FileEdit {
            path: PathBuf::from("/p/a.rs"),
            edits: vec![edit(0, 40, 45, "dig")],
        };
        assert!(edit_text(text, &bad).is_err());
    }

    #[test]
    fn apply_rewrites_the_file() {
        let dir = std::env::temp_dir().join(format!("daedalus-edits-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("m.rs");
        std::fs::write(&p, "carve();\n").unwrap();
        let mut e = edit(0, 0, 5, "dig");
        e.0.path = p.clone();
        apply(&FileEdit {
            path: p.clone(),
            edits: vec![e],
        })
        .unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "dig();\n");
        let _ = std::fs::remove_dir_all(dir);
    }
}
