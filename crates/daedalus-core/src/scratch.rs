//! Scratch files (File › New › Scratch File, Ctrl+Shift+N): a starter file
//! in the edition's cache folder, opened at once and ready for F5 (Run
//! Current File). No project needed; files older than a week are removed.

use std::path::{Path, PathBuf};

use crate::state::AppState;

/// A scratchpad language: menu label, file extension, starter code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScratchLang {
    pub label: &'static str,
    pub ext: &'static str,
    pub template: &'static str,
}

pub const SCRATCH_LANGS: &[ScratchLang] = &[
    ScratchLang {
        label: "Rust",
        ext: "rs",
        template: "fn main() {\n    println!(\"Hello from a Rust scratchpad\");\n}\n",
    },
    ScratchLang {
        label: "C++",
        ext: "cpp",
        template: "#include <iostream>\n\nint main() {\n    std::cout << \"Hello from a C++ scratchpad\\n\";\n    return 0;\n}\n",
    },
    ScratchLang {
        label: "Assembly",
        ext: "asm",
        template: "; x86-64 Linux, NASM syntax\nsection .data\n    msg db \"Hello from an Assembly scratchpad\", 10\n    len equ $ - msg\n\nsection .text\n    global main\nmain:\n    mov rax, 1          ; write\n    mov rdi, 1          ; stdout\n    lea rsi, [rel msg]\n    mov rdx, len\n    syscall\n    xor eax, eax        ; return 0\n    ret\n",
    },
    ScratchLang {
        label: "Python",
        ext: "py",
        template: "print(\"Hello from a Python scratchpad\")\n",
    },
    ScratchLang {
        label: "JS",
        ext: "js",
        template: "console.log(\"Hello from a JavaScript scratchpad\");\n",
    },
    ScratchLang {
        label: "Go",
        ext: "go",
        template: "package main\n\nimport \"fmt\"\n\nfunc main() {\n\tfmt.Println(\"Hello from a Go scratchpad\")\n}\n",
    },
    ScratchLang {
        label: "SQL",
        ext: "sql",
        template: "-- Runs in an in-memory SQLite database\nCREATE TABLE langs (name TEXT, year INTEGER);\nINSERT INTO langs VALUES ('C', 1972), ('Rust', 2015), ('Go', 2009);\nSELECT name, year FROM langs ORDER BY year;\n",
    },
];

impl ScratchLang {
    /// Whether this edition can run it (an edition runs only its languages).
    pub fn runs_here(&self) -> bool {
        let probe = PathBuf::from(format!("scratch.{}", self.ext));
        let lang = crate::run::file_language(&probe, "");
        !crate::edition::is_curated() || crate::edition::allows(lang)
    }
}

/// Scratch files older than this are removed when a new one is made.
const SCRATCH_MAX_AGE: std::time::Duration = std::time::Duration::from_secs(7 * 24 * 3600);

/// Folder for scratch files: the edition's cache, else the temp folder.
pub fn scratch_dir() -> PathBuf {
    crate::edition::Dirs::current().map_or_else(
        || std::env::temp_dir().join("daedalus-scratch"),
        |d| d.cache.join("scratch"),
    )
}

/// Write a new `scratch-N.<ext>` with the starter code; old ones are cleaned.
pub fn create_scratch(dir: &Path, lang: &ScratchLang) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            let old = e
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age > SCRATCH_MAX_AGE);
            if old && e.file_name().to_string_lossy().starts_with("scratch-") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    for n in 1..10_000u32 {
        let path = dir.join(format!("scratch-{n}.{}", lang.ext));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut f) => {
                use std::io::Write;
                f.write_all(lang.template.as_bytes())?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("too many scratch files"))
}

impl AppState {
    /// New scratch file in `SCRATCH_LANGS[i]`, opened in the editor.
    pub(crate) fn new_scratch(&mut self, i: usize) {
        let Some(lang) = SCRATCH_LANGS.get(i) else {
            return;
        };
        if !lang.runs_here() {
            self.report(format!("{} is not part of this edition", lang.label), true);
            return;
        }
        match create_scratch(&scratch_dir(), lang) {
            Ok(path) => {
                self.welcome = false;
                self.open_file(&path);
                self.report(
                    format!("{} scratch file: press F5 to run it", lang.label),
                    false,
                );
            }
            Err(e) => self.report(format!("Cannot create a scratch file: {e}"), true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scratch_files_get_fresh_names_and_starter_code() {
        let dir =
            std::env::temp_dir().join(format!("daedalus-scratch-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let a = create_scratch(&dir, &SCRATCH_LANGS[0]).unwrap();
        let b = create_scratch(&dir, &SCRATCH_LANGS[0]).unwrap();
        assert_ne!(a, b);
        assert!(std::fs::read_to_string(&a).unwrap().contains("fn main"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
