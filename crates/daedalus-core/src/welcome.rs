//! Welcome screen model: recent projects with their description, branch and
//! age, refreshed whenever the screen is shown (so the view does no I/O).

use std::path::{Path, PathBuf};

use crate::config::RecentProject;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentEntry {
    pub name: String,
    pub path: PathBuf,
    /// "Rust · Cargo"
    pub detail: String,
    pub branch: Option<String>,
    /// The folder no longer exists.
    pub missing: bool,
    pub opened_at: u64,
}

#[derive(Clone, Debug, Default)]
pub struct WelcomeState {
    pub filter: String,
    pub entries: Vec<RecentEntry>,
}

impl WelcomeState {
    pub fn refresh(&mut self, recent: &[RecentProject]) {
        self.entries = recent
            .iter()
            .map(|r| {
                let missing = !r.path.is_dir();
                RecentEntry {
                    name: r.name.clone(),
                    path: r.path.clone(),
                    detail: if missing {
                        "Folder not found".into()
                    } else {
                        crate::structure::describe(&r.path)
                    },
                    branch: if missing {
                        None
                    } else {
                        crate::state::read_git_branch(&r.path)
                    },
                    missing,
                    opened_at: r.opened_at,
                }
            })
            .collect();
    }

    /// Entries whose name or path contains the filter (case-insensitive).
    pub fn visible(&self) -> impl Iterator<Item = &RecentEntry> {
        let f = self.filter.trim().to_lowercase();
        self.entries.iter().filter(move |e| {
            f.is_empty()
                || e.name.to_lowercase().contains(&f)
                || e.path.to_string_lossy().to_lowercase().contains(&f)
        })
    }
}

/// "LC" for "labyrinth-core", "M" for "maze".
pub fn initials(name: &str) -> String {
    let words: Vec<&str> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let s: String = match words.as_slice() {
        [] => "?".into(),
        [one] => one.chars().take(2).collect(),
        [a, .., b] => a.chars().take(1).chain(b.chars().take(1)).collect(),
    };
    s.to_uppercase()
}

/// Initials for a list of names, unique where possible: a clash keeps the
/// first letter and takes the next letter that is still free
/// ("labyrinth" → LA, then "lua-app" → LU instead of a second LA).
pub fn distinct_initials(names: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(names.len());
    for name in names {
        let base = initials(name);
        let pick = if out.contains(&base) {
            let letters: Vec<char> = name.chars().filter(|c| c.is_alphanumeric()).collect();
            letters
                .split_first()
                .and_then(|(f, rest)| {
                    rest.iter()
                        .map(|c| format!("{f}{c}").to_uppercase())
                        .find(|s| !out.contains(s))
                })
                .unwrap_or(base)
        } else {
            base
        };
        out.push(pick);
    }
    out
}

/// "just now", "2 min ago", "yesterday", "3 days ago", "5 weeks ago"…
pub fn relative_time(now: u64, then: u64) -> String {
    let secs = now.saturating_sub(then);
    let min = secs / 60;
    let hours = min / 60;
    let days = hours / 24;
    match () {
        _ if then == 0 => String::new(),
        _ if secs < 60 => "just now".into(),
        _ if min < 60 => format!("{min} min ago"),
        _ if hours < 24 => format!("{hours} h ago"),
        _ if days == 1 => "yesterday".into(),
        _ if days < 14 => format!("{days} days ago"),
        _ if days < 60 => format!("{} weeks ago", days / 7),
        _ if days < 365 => format!("{} months ago", days / 30),
        _ => format!("{} years ago", days / 365),
    }
}

/// Stable small index for the avatar colour of a project.
pub fn avatar_index(path: &Path, palette: usize) -> usize {
    let h = path
        .to_string_lossy()
        .bytes()
        .fold(5381u32, |h, b| h.wrapping_mul(33) ^ u32::from(b));
    h as usize % palette.max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initials_and_times() {
        assert_eq!(initials("labyrinth-core"), "LC");
        assert_eq!(initials("ariadne-thread-api"), "AA");
        assert_eq!(initials("maze"), "MA");
        assert_eq!(initials("--"), "?");
        assert_eq!(
            distinct_initials(&["labyrinth", "lua-app", "maze", "maze"]),
            ["LA", "LU", "MA", "MZ"]
        );
        let now = 1_000_000;
        assert_eq!(relative_time(now, now - 5), "just now");
        assert_eq!(relative_time(now, now - 120), "2 min ago");
        assert_eq!(relative_time(now, now - 3 * 3600), "3 h ago");
        assert_eq!(relative_time(now, now - 30 * 3600), "yesterday");
        assert_eq!(relative_time(now, now - 3 * 86400), "3 days ago");
        assert_eq!(relative_time(now, 0), "");
    }

    #[test]
    fn refresh_describes_and_filters() {
        let d = std::env::temp_dir().join(format!("daedalus-welcome-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join(".git")).unwrap();
        std::fs::write(d.join("Cargo.toml"), "[package]\nname='x'\n").unwrap();
        std::fs::write(d.join(".git/HEAD"), "ref: refs/heads/feature/spool\n").unwrap();
        let recent = vec![
            RecentProject {
                path: d.clone(),
                name: "ariadne".into(),
                opened_at: 1,
            },
            RecentProject {
                path: "/nonexistent/minotaur".into(),
                name: "minotaur".into(),
                opened_at: 2,
            },
        ];
        let mut w = WelcomeState::default();
        w.refresh(&recent);
        assert_eq!(w.entries[0].detail, "Rust · Cargo");
        assert_eq!(w.entries[0].branch.as_deref(), Some("feature/spool"));
        assert!(w.entries[1].missing);
        w.filter = "MINO".into();
        assert_eq!(
            w.visible().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            ["minotaur"]
        );
        let _ = std::fs::remove_dir_all(d);
    }
}
