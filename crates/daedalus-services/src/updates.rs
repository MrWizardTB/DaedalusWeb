//! Automatic updates: the feed every Daedalus IDE and Daedalus HUB reads
//! (`updates.json` on the website), version comparison, and installing a
//! release after its SHA-256 matches the release's `SHA256SUMS.txt`.
//!
//! Network access only through the system `curl` over HTTPS (the same as
//! the toolchain installer), only when the user allowed the startup check
//! (Settings › Appearance & Behavior › Updates) or asked (Help › Check for
//! Updates…). Installing always needs a click on Update.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

/// The update feed, written by the website build (`website-next`).
pub const FEED_URL: &str = "https://mrwizardtb.github.io/updates.json";

/// Feed schema this build understands.
const SCHEMA: u32 = 1;

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Feed {
    pub schema: u32,
    pub latest: String,
    pub products: BTreeMap<String, Product>,
    pub releases: Vec<Release>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Product {
    pub name: String,
    pub repo: String,
    pub version: String,
    pub page: String,
    /// URL of the release's `SHA256SUMS.txt`.
    pub sums: String,
    /// `windows` / `macos` / `linux` → installer.
    pub downloads: BTreeMap<String, Asset>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct Asset {
    pub url: String,
    pub file: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct Release {
    pub version: String,
    pub date: String,
    pub title: String,
    pub summary: String,
    pub notes: Vec<Note>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct Note {
    /// `new`, `better`, `fixed` or `security`.
    pub kind: String,
    /// An edition slug, `all`, `hub`, `plugins`, …
    #[serde(rename = "where")]
    pub place: String,
    pub text: String,
}

/// A newer version of this product, with the notes that concern it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateInfo {
    pub slug: String,
    pub name: String,
    pub current: String,
    pub version: String,
    /// Releases newer than `current`, newest first, notes filtered to this
    /// product (and `all`).
    pub releases: Vec<Release>,
    pub page: String,
    pub sums: String,
    /// Installer for this OS, if the release has one.
    pub asset: Option<Asset>,
}

/// `4.1.0` → (4, 1, 0); a leading `v` and a pre-release suffix are ignored.
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim().trim_start_matches('v');
    let core = s.split(['-', '+']).next()?;
    let mut it = core.split('.').map(|p| p.parse::<u64>().ok());
    let major = it.next()??;
    let minor = it.next().unwrap_or(Some(0))?;
    let patch = it.next().unwrap_or(Some(0))?;
    Some((major, minor, patch))
}

/// `candidate` is a strictly newer version than `current`.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// `windows`, `macos` or `linux`: the key in `Product::downloads`.
pub fn current_os() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

/// The update for product `slug` running `current`, if the feed has a newer one.
pub fn evaluate(feed: &Feed, slug: &str, current: &str, os: &str) -> Option<UpdateInfo> {
    if feed.schema > SCHEMA {
        return None;
    }
    let product = feed.products.get(slug)?;
    if !is_newer(&product.version, current) {
        return None;
    }
    let releases = feed
        .releases
        .iter()
        .filter(|r| is_newer(&r.version, current) && !is_newer(&r.version, &product.version))
        .map(|r| Release {
            notes: r
                .notes
                .iter()
                .filter(|n| n.place == "all" || n.place == slug)
                .cloned()
                .collect(),
            ..r.clone()
        })
        .collect();
    Some(UpdateInfo {
        slug: slug.to_owned(),
        name: product.name.clone(),
        current: current.to_owned(),
        version: product.version.clone(),
        releases,
        page: product.page.clone(),
        sums: product.sums.clone(),
        asset: product.downloads.get(os).cloned(),
    })
}

pub fn parse_feed(text: &str) -> Result<Feed, String> {
    serde_json::from_str(text).map_err(|e| format!("The update feed could not be read: {e}"))
}

/// Download the feed and look for an update of `slug`.
/// `DAEDALUS_UPDATE_FEED=<file>` reads a local feed instead (to try a feed
/// before publishing it; installing still downloads over HTTPS).
pub fn check(slug: &str, current: &str) -> Result<Option<UpdateInfo>, String> {
    let text = match std::env::var_os("DAEDALUS_UPDATE_FEED") {
        Some(file) => std::fs::read_to_string(&file)
            .map_err(|e| format!("{}: {e}", Path::new(&file).display()))?,
        None => fetch_text(FEED_URL)?,
    };
    let feed = parse_feed(&text)?;
    Ok(evaluate(&feed, slug, current, current_os()))
}

/// This edition's product slug and version.
pub fn this_product() -> (&'static str, &'static str) {
    let slug = crate::edition::current().map_or("all", |e| e.slug);
    (slug, env!("CARGO_PKG_VERSION"))
}

/// How an update can be installed for the running program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallPlan {
    /// Linux: copy the tarball's `bin/` and `share/` over this prefix.
    Prefix(PathBuf),
    /// Windows: run the installer (it closes the IDE and replaces it).
    Installer,
    /// macOS: open the disk image for the user to drag the app.
    DiskImage,
    /// Not installable from here; the reason (open the download page).
    Manual(String),
}

/// Where `exe` (the running program) can be updated in place.
pub fn plan_for(exe: &Path, os: &str) -> InstallPlan {
    let s = exe.to_string_lossy();
    if s.contains("/target/") || s.contains("\\target\\") {
        return InstallPlan::Manual(
            "This is a development build (it runs from a cargo target folder).".into(),
        );
    }
    match os {
        "windows" => InstallPlan::Installer,
        "macos" => InstallPlan::DiskImage,
        _ => {
            let Some(prefix) = exe.parent().and_then(Path::parent) else {
                return InstallPlan::Manual("Cannot tell where Daedalus is installed.".into());
            };
            if exe
                .parent()
                .and_then(Path::file_name)
                .is_none_or(|n| n != "bin")
            {
                return InstallPlan::Manual(format!(
                    "Daedalus is not in a bin folder ({}).",
                    exe.display()
                ));
            }
            if !writable(prefix) {
                return InstallPlan::Manual(format!(
                    "{} is a system folder (installed from a package); update it with your package manager.",
                    prefix.display()
                ));
            }
            InstallPlan::Prefix(prefix.to_path_buf())
        }
    }
}

fn writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".daedalus-write-test-{}", std::process::id()));
    let ok = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

/// Download, verify and install `info`. Returns what happened, for the
/// dialog ("Restart to use 4.1.0", "The installer is running", …).
pub fn install(info: &UpdateInfo, work: &Path, progress: &dyn Fn(&str)) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let plan = plan_for(&exe, current_os());
    if let InstallPlan::Manual(why) = &plan {
        return Err(format!(
            "{why} Download {} from {}.",
            info.version, info.page
        ));
    }
    let asset = info.asset.as_ref().ok_or_else(|| {
        format!(
            "{} {} has no installer for this system yet.",
            info.name, info.version
        )
    })?;
    if asset.file.contains(['/', '\\']) || asset.file.starts_with('.') {
        return Err(format!("Refusing a suspicious file name: {}", asset.file));
    }
    progress("Reading checksums…");
    let sums = fetch_text(&info.sums)?;
    let sha = checksum_for(&sums, &asset.file).ok_or_else(|| {
        format!(
            "{} is not listed in SHA256SUMS.txt; not installing.",
            asset.file
        )
    })?;
    std::fs::create_dir_all(work).map_err(|e| format!("{}: {e}", work.display()))?;
    let file = work.join(&asset.file);
    crate::toolchains::download(&asset.url, &file, &sha, progress)?;
    match plan {
        InstallPlan::Prefix(prefix) => {
            progress("Unpacking…");
            let unpacked = work.join("unpacked");
            let _ = std::fs::remove_dir_all(&unpacked);
            std::fs::create_dir_all(&unpacked).map_err(|e| e.to_string())?;
            run(Command::new("tar")
                .arg("-xzf")
                .arg(&file)
                .arg("-C")
                .arg(&unpacked))?;
            let top = single_dir(&unpacked).unwrap_or(unpacked.clone());
            progress(&format!("Installing into {}…", prefix.display()));
            for sub in ["bin", "share"] {
                let from = top.join(sub);
                if from.is_dir() {
                    replace_tree(&from, &prefix.join(sub))?;
                }
            }
            let _ = std::fs::remove_dir_all(work);
            Ok(format!(
                "{} {} is installed. Restart to use it.",
                info.name, info.version
            ))
        }
        InstallPlan::Installer => {
            progress("Starting the installer…");
            Command::new(&file)
                .args(["/SILENT", "/NORESTART", "/CLOSEAPPLICATIONS"])
                .stdin(Stdio::null())
                .spawn()
                .map_err(|e| format!("Cannot start the installer: {e}"))?;
            Ok(format!(
                "The {} installer is running; it closes {} and starts it again.",
                info.version, info.name
            ))
        }
        InstallPlan::DiskImage => {
            run(Command::new("open").arg(&file))?;
            Ok(format!(
                "The disk image is open: drag {} to Applications, then restart it.",
                info.name
            ))
        }
        InstallPlan::Manual(why) => Err(why),
    }
}

/// The SHA-256 of `file` in a `sha256sum` listing (`<hex>  <name>` or `<hex> *<name>`).
pub fn checksum_for(sums: &str, file: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let mut it = l.split_whitespace();
        let hex = it.next()?;
        let name = it.next()?.trim_start_matches('*');
        (name == file && hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit()))
            .then(|| hex.to_ascii_lowercase())
    })
}

fn single_dir(dir: &Path) -> Option<PathBuf> {
    let entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .collect();
    match entries.as_slice() {
        [one] if one.is_dir() => Some(one.clone()),
        _ => None,
    }
}

/// Copy every file under `from` into `to`. Each file is written next to its
/// target and renamed over it, so a running program (the IDE itself) is
/// replaced instead of failing with "Text file busy".
fn replace_tree(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for entry in std::fs::read_dir(from)
        .map_err(|e| e.to_string())?
        .flatten()
    {
        let src = entry.path();
        let dst = to.join(entry.file_name());
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            replace_tree(&src, &dst)?;
        } else {
            let tmp = to.join(format!(
                ".{}.daedalus-new",
                entry.file_name().to_string_lossy()
            ));
            std::fs::copy(&src, &tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
            std::fs::rename(&tmp, &dst).map_err(|e| {
                let _ = std::fs::remove_file(&tmp);
                format!("{}: {e}", dst.display())
            })?;
        }
    }
    Ok(())
}

fn fetch_text(url: &str) -> Result<String, String> {
    let out = crate::lsp::tool_command("curl")
        .args([
            "--proto",
            "=https",
            "--tlsv1.2",
            "-fsSL",
            "--max-time",
            "20",
        ])
        .arg(url)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("curl not found ({e}); install curl to check for updates."))?;
    if !out.status.success() {
        return Err(format!(
            "Could not reach {url}: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    String::from_utf8(out.stdout).map_err(|e| e.to_string())
}

fn run(cmd: &mut Command) -> Result<(), String> {
    let out = cmd
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{:?}: {e}", cmd.get_program()))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{:?} failed: {}",
            cmd.get_program(),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &str = r#"{
      "schema": 1, "latest": "4.1.0",
      "products": {
        "rust": {"name": "Daedalus Rust", "repo": "DaedalusRust", "version": "4.1.0",
                 "page": "https://x/ides/rust/", "sums": "https://x/SHA256SUMS.txt",
                 "downloads": {"linux": {"url": "https://x/a.tar.gz", "file": "a.tar.gz"}}}
      },
      "releases": [
        {"version": "4.1.0", "date": "2026-12-05", "title": "Input", "summary": "s",
         "notes": [{"kind": "fixed", "where": "all", "text": "stdin"},
                   {"kind": "new", "where": "web", "text": "web only"},
                   {"kind": "new", "where": "rust", "text": "rust only"}]},
        {"version": "4.0.0", "date": "2026-12-04", "title": "Plugins", "summary": "s", "notes": []}
      ]
    }"#;

    #[test]
    fn versions_compare() {
        assert!(is_newer("4.1.0", "4.0.0"));
        assert!(is_newer("v10.0", "9.9.9"));
        assert!(!is_newer("4.0.0", "4.0.0"));
        assert!(!is_newer("next", "4.0.0"));
        assert_eq!(parse_version("4.1.0-beta.1"), Some((4, 1, 0)));
    }

    #[test]
    fn finds_the_update_and_its_notes() {
        let feed = parse_feed(FEED).unwrap();
        let u = evaluate(&feed, "rust", "4.0.0", "linux").unwrap();
        assert_eq!(u.version, "4.1.0");
        assert_eq!(u.releases.len(), 1);
        let texts: Vec<_> = u.releases[0]
            .notes
            .iter()
            .map(|n| n.text.as_str())
            .collect();
        assert_eq!(texts, ["stdin", "rust only"]);
        assert_eq!(u.asset.unwrap().file, "a.tar.gz");
        assert!(evaluate(&feed, "rust", "4.1.0", "linux").is_none());
        assert!(evaluate(&feed, "go", "4.0.0", "linux").is_none());
        assert!(
            evaluate(&feed, "rust", "4.0.0", "windows")
                .unwrap()
                .asset
                .is_none()
        );
    }

    #[test]
    fn newer_schema_is_ignored() {
        let mut feed = parse_feed(FEED).unwrap();
        feed.schema = 99;
        assert!(evaluate(&feed, "rust", "4.0.0", "linux").is_none());
    }

    #[test]
    fn checksums_are_matched_by_file_name() {
        let h = "a".repeat(64);
        let sums = format!(
            "{h}  daedalus-rust-4.1.0-linux-x86_64.tar.gz\n{}  other\n",
            "b".repeat(64)
        );
        assert_eq!(
            checksum_for(&sums, "daedalus-rust-4.1.0-linux-x86_64.tar.gz"),
            Some(h)
        );
        assert_eq!(checksum_for(&sums, "missing"), None);
        assert_eq!(checksum_for("zz  f", "f"), None);
    }

    #[test]
    fn install_plan_by_location() {
        assert!(matches!(
            plan_for(
                Path::new("/home/u/src/daedalus/target/debug/daedalus"),
                "linux"
            ),
            InstallPlan::Manual(_)
        ));
        assert_eq!(
            plan_for(Path::new("C:\\Daedalus\\daedalus.exe"), "windows"),
            InstallPlan::Installer
        );
        let tmp = std::env::temp_dir().join(format!("daedalus-plan-{}", std::process::id()));
        std::fs::create_dir_all(tmp.join("bin")).unwrap();
        assert_eq!(
            plan_for(&tmp.join("bin/daedalus-rust"), "linux"),
            InstallPlan::Prefix(tmp.clone())
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    #[cfg(unix)]
    fn replace_tree_swaps_a_busy_file() {
        let root = std::env::temp_dir().join(format!("daedalus-replace-{}", std::process::id()));
        let (from, to) = (root.join("new/bin"), root.join("old/bin"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::create_dir_all(&to).unwrap();
        std::fs::write(from.join("tool"), b"v2").unwrap();
        std::fs::write(to.join("tool"), b"v1").unwrap();
        // An open handle on the old file (like a running binary) keeps working.
        let held = std::fs::File::open(to.join("tool")).unwrap();
        replace_tree(&from, &to).unwrap();
        assert_eq!(std::fs::read(to.join("tool")).unwrap(), b"v2");
        drop(held);
        let _ = std::fs::remove_dir_all(&root);
    }
}
