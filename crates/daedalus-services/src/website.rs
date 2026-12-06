//! Website projects: the Daedalus Next.js site template (`website-next`),
//! whose content is two JSON files the Website tool window edits:
//! - `src/content/site.json`: `version` (the released suite version) and the rest;
//! - `src/content/updates.json`: releases, newest first; `"version": "next"`
//!   is the release being written.
//!
//! Unknown fields are kept: both files are edited as JSON values.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

const SITE: &str = "src/content/site.json";
const UPDATES: &str = "src/content/updates.json";
/// The entry being written.
pub const NEXT: &str = "next";
/// Note kinds, in the order the site shows them.
pub const KINDS: [&str; 4] = ["new", "better", "fixed", "security"];

/// The site folder for a project: the project itself, its `web/site/`
/// (the official site in the suite workspace), `daedalus-site/` (its
/// former place) or `website-next/` (the previous site).
pub fn detect(root: &Path) -> Option<PathBuf> {
    [
        root.to_path_buf(),
        root.join("web").join("site"),
        root.join("daedalus-site"),
        root.join("website-next"),
    ]
    .into_iter()
    .find(|d| d.join(SITE).is_file() && d.join(UPDATES).is_file())
}

/// Commands the window runs in a Terminal tab (after a click).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SiteTask {
    Install,
    Preview,
    Build,
    Publish,
}

impl SiteTask {
    pub const ALL: [Self; 4] = [Self::Install, Self::Preview, Self::Build, Self::Publish];

    pub fn label(self) -> &'static str {
        match self {
            Self::Install => "Install packages",
            Self::Preview => "Preview",
            Self::Build => "Build",
            Self::Publish => "Publish",
        }
    }

    pub fn command(self) -> &'static str {
        match self {
            Self::Install => "npm install",
            Self::Preview => "npm run dev",
            Self::Build => "npm run build",
            Self::Publish => "npm run publish:pages",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Install => "Once, before the first build",
            Self::Preview => "Local preview at http://localhost:3000",
            Self::Build => "Static site in out/",
            Self::Publish => {
                "Build and copy into the GitHub Pages folder (../pages); commit there"
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Site {
    pub dir: PathBuf,
    site: Value,
    updates: Vec<Value>,
}

/// One note of the release being written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub kind: String,
    pub place: String,
    pub text: String,
}

fn read_json(path: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

fn write_json(path: &Path, v: &Value) -> Result<(), String> {
    let mut text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    text.push('\n');
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text)
        .and_then(|()| std::fs::rename(&tmp, path))
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

impl Site {
    pub fn load(dir: &Path) -> Result<Self, String> {
        let site = read_json(&dir.join(SITE))?;
        if !site.is_object() {
            return Err(format!("{SITE}: not a JSON object"));
        }
        let Value::Array(updates) = read_json(&dir.join(UPDATES))? else {
            return Err(format!("{UPDATES}: not a JSON array"));
        };
        Ok(Self {
            dir: dir.to_path_buf(),
            site,
            updates,
        })
    }

    pub fn save(&self) -> Result<(), String> {
        write_json(&self.dir.join(SITE), &self.site)?;
        write_json(&self.dir.join(UPDATES), &Value::Array(self.updates.clone()))
    }

    /// The released version (`site.json`).
    pub fn version(&self) -> &str {
        str_of(&self.site, "version")
    }

    /// Product slugs a note can be tagged with: `all`, each IDE, `hub`, `plugins`.
    pub fn places(&self) -> Vec<String> {
        let mut out = vec!["all".to_string()];
        if let Some(ides) = self.site.get("ides").and_then(Value::as_array) {
            out.extend(ides.iter().map(|i| str_of(i, "slug").to_string()));
        }
        out.extend(["hub".to_string(), "plugins".to_string()]);
        out.retain(|s| !s.is_empty());
        out.dedup();
        out
    }

    /// Released versions with their titles, newest first.
    pub fn released(&self) -> Vec<(String, String)> {
        self.updates
            .iter()
            .filter(|u| str_of(u, "version") != NEXT)
            .map(|u| (str_of(u, "version").into(), str_of(u, "title").into()))
            .collect()
    }

    fn next_index(&self) -> Option<usize> {
        self.updates
            .iter()
            .position(|u| str_of(u, "version") == NEXT)
    }

    /// The release being written, created at the top when missing.
    fn next_mut(&mut self) -> &mut Map<String, Value> {
        let i = match self.next_index() {
            Some(i) => i,
            None => {
                self.updates.insert(
                    0,
                    json!({"version": NEXT, "date": "", "title": "", "summary": "", "notes": []}),
                );
                0
            }
        };
        if !self.updates[i].is_object() {
            self.updates[i] = json!({});
        }
        self.updates[i].as_object_mut().expect("object")
    }

    fn next(&self) -> Option<&Value> {
        self.next_index().map(|i| &self.updates[i])
    }

    pub fn title(&self) -> &str {
        self.next().map_or("", |n| str_of(n, "title"))
    }

    pub fn summary(&self) -> &str {
        self.next().map_or("", |n| str_of(n, "summary"))
    }

    pub fn notes(&self) -> Vec<Note> {
        self.next()
            .and_then(|n| n.get("notes"))
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|n| Note {
                        kind: str_of(n, "kind").into(),
                        place: str_of(n, "where").into(),
                        text: str_of(n, "text").into(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn set_title(&mut self, title: &str) {
        self.next_mut().insert("title".into(), title.trim().into());
    }

    pub fn set_summary(&mut self, summary: &str) {
        self.next_mut()
            .insert("summary".into(), summary.trim().into());
    }

    fn notes_mut(&mut self) -> &mut Vec<Value> {
        let next = self.next_mut();
        if !next.get("notes").is_some_and(Value::is_array) {
            next.insert("notes".into(), json!([]));
        }
        next.get_mut("notes")
            .and_then(Value::as_array_mut)
            .expect("array")
    }

    /// Add a note at the end of the release being written.
    pub fn add_note(&mut self, note: &Note) -> Result<(), String> {
        let text = note.text.trim();
        if text.is_empty() {
            return Err("Write the note first".into());
        }
        if !KINDS.contains(&note.kind.as_str()) {
            return Err(format!("Unknown kind {:?}", note.kind));
        }
        let place = if note.place.trim().is_empty() {
            "all"
        } else {
            note.place.trim()
        };
        self.notes_mut()
            .push(json!({"kind": note.kind, "where": place, "text": text}));
        Ok(())
    }

    pub fn remove_note(&mut self, i: usize) {
        let notes = self.notes_mut();
        if i < notes.len() {
            notes.remove(i);
        }
    }

    /// Move note `i` one place up (`up`) or down.
    pub fn move_note(&mut self, i: usize, up: bool) {
        let notes = self.notes_mut();
        let j = if up { i.checked_sub(1) } else { Some(i + 1) };
        if let Some(j) = j.filter(|&j| j < notes.len() && i < notes.len()) {
            notes.swap(i, j);
        }
    }

    /// Publish the release being written as `version` on `date`
    /// (`YYYY-MM-DD`): the update feed then offers it to every IDE.
    pub fn release(&mut self, version: &str, date: &str) -> Result<(), String> {
        let version = version.trim().trim_start_matches('v');
        if crate::updates::parse_version(version).is_none() {
            return Err(format!("{version:?} is not a version such as 4.2.0"));
        }
        let current = self.version().to_string();
        if !current.is_empty() && !crate::updates::is_newer(version, &current) {
            return Err(format!("{version} is not newer than {current}"));
        }
        if self.released().iter().any(|(v, _)| v == version) {
            return Err(format!("{version} was already released"));
        }
        if self.title().is_empty() || self.notes().is_empty() {
            return Err("Give the release a title and at least one note".into());
        }
        let next = self.next_mut();
        next.insert("version".into(), version.into());
        next.insert("date".into(), date.into());
        // Products released with the previous version move along; ones
        // behind it or never released keep their `released` (set by hand
        // once their files are uploaded).
        for list in ["ides", "apps"] {
            let products = self.site.get_mut(list).and_then(Value::as_array_mut);
            for p in products.into_iter().flatten() {
                if !current.is_empty()
                    && p.get("released").and_then(Value::as_str) == Some(&current)
                {
                    p["released"] = version.into();
                }
            }
        }
        if let Some(site) = self.site.as_object_mut() {
            site.insert("version".into(), version.into());
        }
        Ok(())
    }
}

/// Today as `YYYY-MM-DD` (UTC), from the system clock.
pub fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    civil_date(secs / 86_400)
}

/// Days since 1970-01-01 → `YYYY-MM-DD` (Howard Hinnant's algorithm).
fn civil_date(days: u64) -> String {
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh folder per test, removed on drop.
    struct Tmp(PathBuf);
    impl Tmp {
        fn new(tag: &str) -> Self {
            let d =
                std::env::temp_dir().join(format!("daedalus-site-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Self(d)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn site_dir() -> Tmp {
        let t = Tmp::new("edit");
        let c = t.path().join("website-next/src/content");
        std::fs::create_dir_all(&c).unwrap();
        std::fs::write(
            c.join("site.json"),
            r#"{"version":"4.0.0","owner":"x","ides":[{"slug":"rust"},{"slug":"go"}]}"#,
        )
        .unwrap();
        std::fs::write(
            c.join("updates.json"),
            r#"[{"version":"4.0.0","date":"2026-12-04","title":"Plugins","summary":"","notes":[]}]"#,
        )
        .unwrap();
        t
    }

    #[test]
    fn detects_and_edits_the_release_being_written() {
        let t = site_dir();
        let dir = detect(t.path()).expect("website-next found");
        let mut s = Site::load(&dir).unwrap();
        assert_eq!(s.version(), "4.0.0");
        assert_eq!(s.places(), ["all", "rust", "go", "hub", "plugins"]);
        assert!(s.notes().is_empty());
        s.set_title("Input");
        let note = |kind: &str, text: &str| Note {
            kind: kind.into(),
            place: String::new(),
            text: text.into(),
        };
        s.add_note(&note("fixed", "  Typing works ")).unwrap();
        s.add_note(&note("new", "Updates")).unwrap();
        assert!(s.add_note(&note("new", " ")).is_err());
        assert!(s.add_note(&note("odd", "x")).is_err());
        s.move_note(1, true);
        assert_eq!(s.notes()[0].text, "Updates");
        assert_eq!(s.notes()[1].place, "all");
        s.save().unwrap();

        let mut s = Site::load(&dir).unwrap();
        assert_eq!(s.title(), "Input");
        assert_eq!(s.notes().len(), 2);
        assert!(s.release("3.9.0", "2026-12-05").is_err(), "older");
        assert!(s.release("4.0.0", "2026-12-05").is_err(), "same");
        assert!(s.release("four", "2026-12-05").is_err());
        s.release("v4.1.0", "2026-12-05").unwrap();
        assert_eq!(s.version(), "4.1.0");
        assert_eq!(s.released()[0], ("4.1.0".into(), "Input".into()));
        s.save().unwrap();
        // Unknown fields survive.
        let text = std::fs::read_to_string(dir.join(SITE)).unwrap();
        assert!(text.contains("\"owner\": \"x\""));
    }

    #[test]
    fn not_a_site() {
        let t = Tmp::new("none");
        assert!(detect(t.path()).is_none());
    }

    #[test]
    fn release_moves_current_products_only() {
        let mut s = Site {
            dir: PathBuf::new(),
            site: json!({"version": "4.0.0", "ides": [
                {"slug": "rust", "released": "4.0.0"},
                {"slug": "java", "released": "3.1.0"},
                {"slug": "data", "released": null}
            ], "apps": [{"slug": "pad", "released": null}]}),
            updates: vec![
                json!({"version": "next", "date": "", "title": "T", "summary": "",
                "notes": [{"kind": "new", "where": "all", "text": "x"}]}),
            ],
        };
        s.release("4.1.0", "2026-12-05").unwrap();
        let r = |i: usize| s.site["ides"][i]["released"].clone();
        assert_eq!(r(0), json!("4.1.0"));
        assert_eq!(r(1), json!("3.1.0"));
        assert_eq!(r(2), Value::Null);
        assert_eq!(s.site["apps"][0]["released"], Value::Null);
        assert_eq!(s.version(), "4.1.0");
    }

    #[test]
    fn dates() {
        assert_eq!(civil_date(0), "1970-01-01");
        assert_eq!(civil_date(20_791), "2026-12-04");
        assert_eq!(civil_date(11_016), "2000-02-29");
    }
}
