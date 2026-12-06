//! Live Edit: which editor text to send to the server, and when.
//!
//! Each open file is pushed once typing pauses for [`DEBOUNCE`]: its
//! unsaved text while it has changes, or "saved" (serve the disk again)
//! once it is saved. A tab that closes with text still pushed is reset the
//! same way, so the browser never keeps text the editor dropped.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use daedalus_core::state::EditorTab;

/// Quiet time after the last keystroke before the browser is updated.
pub const DEBOUNCE: Duration = Duration::from_millis(250);

/// What to tell the server about one file.
#[derive(Debug, PartialEq, Eq)]
pub enum Push {
    /// Serve this unsaved text.
    Text(PathBuf, String),
    /// Serve the file on disk again.
    Saved(PathBuf),
}

/// Editor state last seen for one file: buffer version and dirty flag
/// (saving keeps the version but clears the flag).
type Seen = (u64, bool);

#[derive(Debug)]
struct Tracked {
    seen: Seen,
    changed: Instant,
    sent: Option<Seen>,
}

#[derive(Debug, Default)]
pub struct LiveEditSync {
    tracked: HashMap<PathBuf, Tracked>,
}

impl LiveEditSync {
    /// Forget everything (no server, or a new one that needs every file).
    pub fn clear(&mut self) {
        self.tracked.clear();
    }

    /// The pushes due at `now`, and how long until the next one is due
    /// (`None` when nothing is waiting).
    pub fn poll(&mut self, tabs: &[EditorTab], now: Instant) -> (Vec<Push>, Option<Duration>) {
        let mut pushes = Vec::new();
        let mut wait: Option<Duration> = None;
        let mut open = std::collections::HashSet::with_capacity(tabs.len());
        for tab in tabs {
            let Some(path) = &tab.path else { continue };
            if !open.insert(path.as_path()) {
                continue;
            }
            let seen = (tab.buffer.version(), tab.buffer.is_dirty());
            let t = self.tracked.entry(path.clone()).or_insert(Tracked {
                seen,
                // Text typed before Live Edit started goes out at once.
                changed: now.checked_sub(DEBOUNCE).unwrap_or(now),
                sent: None,
            });
            if t.seen != seen {
                t.seen = seen;
                t.changed = now;
            }
            if t.sent == Some(t.seen) {
                continue;
            }
            let quiet = now.saturating_duration_since(t.changed);
            if quiet < DEBOUNCE {
                let left = DEBOUNCE - quiet;
                wait = Some(wait.map_or(left, |w| w.min(left)));
                continue;
            }
            // A clean file that was never sent needs nothing.
            if t.seen.1 {
                pushes.push(Push::Text(path.clone(), tab.buffer.rope().to_string()));
            } else if t.sent.is_some() {
                pushes.push(Push::Saved(path.clone()));
            }
            t.sent = Some(t.seen);
        }
        self.tracked.retain(|path, t| {
            let keep = open.contains(path.as_path());
            if !keep && t.sent.is_some_and(|(_, dirty)| dirty) {
                pushes.push(Push::Saved(path.clone()));
            }
            keep
        });
        (pushes, wait)
    }
}

/// Why a running Live Edit server must stop, if it must: its plugin was
/// switched off (which also hides the Stop button), or another project
/// opened in this window (the old folder would still be served).
pub fn stop_reason(
    enabled: bool,
    started_for: Option<&Path>,
    project: Option<&Path>,
) -> Option<&'static str> {
    if !enabled {
        Some("the plugin was turned off")
    } else if started_for != project {
        Some("another project was opened")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use daedalus_core::TextBuffer;

    #[test]
    fn stops_when_switched_off_or_the_project_changes() {
        let a = Path::new("/p/a");
        assert_eq!(stop_reason(true, Some(a), Some(a)), None);
        assert!(stop_reason(false, Some(a), Some(a)).is_some());
        assert!(stop_reason(true, Some(a), Some(Path::new("/p/b"))).is_some());
        assert!(stop_reason(true, Some(a), None).is_some());
    }

    fn tab(path: &str, text: &str) -> EditorTab {
        EditorTab::new(path, Some(PathBuf::from(path)), TextBuffer::from_text(text))
    }

    #[test]
    fn typing_is_debounced_then_sent_and_saving_resets() {
        let mut sync = LiveEditSync::default();
        let t0 = Instant::now();
        let mut tabs = vec![tab("/w/a.css", "p{}")];

        // A clean file is not sent.
        assert_eq!(sync.poll(&tabs, t0), (vec![], None));

        tabs[0].buffer.insert(0, "x");
        let (p, wait) = sync.poll(&tabs, t0);
        assert!(p.is_empty());
        assert_eq!(wait, Some(DEBOUNCE));
        let (p, _) = sync.poll(&tabs, t0 + DEBOUNCE);
        assert_eq!(p, vec![Push::Text("/w/a.css".into(), "xp{}".into())]);
        // Nothing new: nothing sent again.
        assert_eq!(sync.poll(&tabs, t0 + DEBOUNCE * 4), (vec![], None));

        tabs[0].buffer.mark_saved();
        let later = t0 + DEBOUNCE * 5;
        assert!(sync.poll(&tabs, later).0.is_empty());
        assert_eq!(
            sync.poll(&tabs, later + DEBOUNCE).0,
            vec![Push::Saved("/w/a.css".into())]
        );
    }

    #[test]
    fn closing_a_tab_with_sent_text_resets_it() {
        let mut sync = LiveEditSync::default();
        let t0 = Instant::now();
        let mut tabs = vec![tab("/w/i.html", "<p>")];
        tabs[0].buffer.insert(0, "x");
        // Typed before Live Edit started: sent on the first poll.
        assert_eq!(sync.poll(&tabs, t0).0.len(), 1);
        tabs.clear();
        assert_eq!(
            sync.poll(&tabs, t0).0,
            vec![Push::Saved("/w/i.html".into())]
        );
        assert!(sync.tracked.is_empty());
    }
}
