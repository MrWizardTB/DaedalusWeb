//! Rename Symbol for files that are not open in a tab: apply a server's
//! text edits to the files on disk, all of them or none.
//!
//! Only the user's Rename action gets here, with edits a language server
//! returned for this project. A file that changed shape since the server
//! read it (an edit past the end of a line) stops the whole rename before
//! anything is written: a half-renamed project does not build.

use std::io::Write;
use std::path::{Path, PathBuf};

use daedalus_core::lsp::{self, FileEdit};

/// Larger files are not rewritten.
const MAX_FILE: u64 = 16 << 20;

/// Apply every file's edits as one change. First each file's new text is
/// worked out (a missing, oversized or changed file → `Err`, nothing
/// written); then each is written through a synced temporary file. If a
/// write fails, the files already written get their old text back.
/// Returns how many files changed.
pub fn apply_all(files: &[FileEdit]) -> Result<usize, String> {
    let mut planned: Vec<(&Path, String, String)> = Vec::with_capacity(files.len());
    for f in files {
        let text = read_for_edit(&f.path).map_err(|e| format!("{}: {e}", f.path.display()))?;
        let out = edit_text(&text, f).map_err(|e| format!("{}: {e}", f.path.display()))?;
        if out != text {
            planned.push((&f.path, text, out));
        }
    }
    let mut written: Vec<(&Path, &str)> = Vec::with_capacity(planned.len());
    for (path, old, new) in &planned {
        if let Err(e) = write_replacing(path, new) {
            let lost: Vec<PathBuf> = written
                .iter()
                .rev()
                .filter(|(p, old)| write_replacing(p, old).is_err())
                .map(|(p, _)| p.to_path_buf())
                .collect();
            let mut msg = format!("{}: {e}", path.display());
            if !lost.is_empty() {
                let names: Vec<String> = lost.iter().map(|p| p.display().to_string()).collect();
                msg.push_str(&format!(
                    "; could not put back the old text of {}",
                    names.join(", ")
                ));
            }
            return Err(msg);
        }
        written.push((path, old));
    }
    Ok(planned.len())
}

fn read_for_edit(path: &Path) -> Result<String, String> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("not a regular file".into());
    }
    if meta.len() > MAX_FILE {
        return Err("file too large".into());
    }
    std::fs::read_to_string(path).map_err(|e| e.to_string())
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
    let written = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        // On disk before the rename makes it the file: a crash leaves the
        // old text or the new, never an empty file.
        f.sync_all()
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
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

    fn file_edit(p: &Path, line: usize, col: usize, end: usize) -> FileEdit {
        let mut e = edit(line, col, end, "dig");
        e.0.path = p.to_path_buf();
        FileEdit {
            path: p.to_path_buf(),
            edits: vec![e],
        }
    }

    #[test]
    fn apply_all_rewrites_every_file() {
        let dir = std::env::temp_dir().join(format!("daedalus-edits-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.rs"), dir.join("b.rs"));
        std::fs::write(&a, "carve();\n").unwrap();
        std::fs::write(&b, "fn carve() {}\n").unwrap();
        let n = apply_all(&[file_edit(&a, 0, 0, 5), file_edit(&b, 0, 3, 8)]).unwrap();
        assert_eq!(n, 2);
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "dig();\n");
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "fn dig() {}\n");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn apply_all_writes_nothing_when_one_file_changed() {
        let dir = std::env::temp_dir().join(format!("daedalus-edits-stale-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.rs"), dir.join("b.rs"));
        std::fs::write(&a, "carve();\n").unwrap();
        // b.rs is shorter than the server thought: its edit is stale.
        std::fs::write(&b, "x\n").unwrap();
        let err = apply_all(&[file_edit(&a, 0, 0, 5), file_edit(&b, 0, 3, 8)]).unwrap_err();
        assert!(err.contains("b.rs"), "{err}");
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "carve();\n");
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "x\n");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn apply_all_puts_back_written_files_when_a_write_fails() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("daedalus-edits-ro-{}", std::process::id()));
        let ro = dir.join("ro");
        std::fs::create_dir_all(&ro).unwrap();
        let (a, b) = (dir.join("a.rs"), ro.join("b.rs"));
        std::fs::write(&a, "carve();\n").unwrap();
        std::fs::write(&b, "fn carve() {}\n").unwrap();
        // b.rs can be read but its folder takes no new file: the write fails.
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o555)).unwrap();
        let result = apply_all(&[file_edit(&a, 0, 0, 5), file_edit(&b, 0, 3, 8)]);
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o755)).unwrap();
        // Root ignores folder permissions; the check means nothing there.
        if result.is_ok() {
            let _ = std::fs::remove_dir_all(dir);
            return;
        }
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "carve();\n");
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "fn carve() {}\n");
        let _ = std::fs::remove_dir_all(dir);
    }
}
