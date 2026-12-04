//! Install language toolchains into the edition's vault (`<data>/toolchains/`).
//!
//! Only ever runs on an explicit Install click (the IDE never downloads on its
//! own). Uses the system `curl`, `tar`/`unzip` and `sha256sum`/`shasum`, so
//! there is no new dependency; every archive is checked against the SHA-256
//! its publisher lists before it is unpacked. Installed programs land in
//! folders [`crate::edition::child_env`] already puts first on `PATH`
//! (`toolchains/bin`, `toolchains/cargo/bin`, `toolchains/jdk/bin`), so they
//! work in Run, Terminal and language servers right after
//! [`crate::lsp::refresh_tool_path`]. Linux and macOS only for now.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// A toolchain the IDE can install.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool {
    Rust,
    Go,
    Node,
    Python,
    Jdk,
    Gradle,
}

impl Tool {
    pub const ALL: [Tool; 6] = [
        Tool::Rust,
        Tool::Go,
        Tool::Node,
        Tool::Python,
        Tool::Jdk,
        Tool::Gradle,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tool::Rust => "Rust (rustup, cargo, rust-analyzer)",
            Tool::Go => "Go",
            Tool::Node => "Node.js LTS (node, npm, npx)",
            Tool::Python => "Python (via uv)",
            Tool::Jdk => "Java JDK 25 (Eclipse Temurin)",
            Tool::Gradle => "Gradle",
        }
    }

    /// Short name for buttons ("Install Go").
    pub fn short(self) -> &'static str {
        match self {
            Tool::Rust => "Rust",
            Tool::Go => "Go",
            Tool::Node => "Node.js",
            Tool::Python => "Python",
            Tool::Jdk => "JDK",
            Tool::Gradle => "Gradle",
        }
    }

    /// The `SDK_TOOLS` rows this install provides.
    pub fn provides(self) -> &'static [&'static str] {
        match self {
            Tool::Rust => &["Rust compiler", "Cargo", "rust-analyzer"],
            Tool::Go => &["Go"],
            Tool::Node => &["Node.js"],
            Tool::Python => &["Python", "uv"],
            Tool::Jdk => &["Java"],
            Tool::Gradle => &["Gradle"],
        }
    }
}

/// Toolchains offered by the edition `slug` (`None` = all-languages build).
pub fn for_edition(slug: Option<&str>) -> &'static [Tool] {
    match slug {
        None => &Tool::ALL,
        Some("rust") => &[Tool::Rust],
        Some("go") => &[Tool::Go],
        Some("python") => &[Tool::Python],
        Some("java") => &[Tool::Jdk, Tool::Gradle],
        Some("web") => &[Tool::Node],
        Some("mobile") => &[Tool::Jdk, Tool::Gradle, Tool::Node],
        Some("scripting") => &[Tool::Python, Tool::Node],
        Some("devops") => &[Tool::Go, Tool::Python],
        // C#, C/C++ and PHP: no checksummed official archive yet.
        Some(_) => &[],
    }
}

/// Toolchains this build offers.
pub fn available() -> &'static [Tool] {
    for_edition(crate::edition::current().map(|e| e.slug))
}

/// The toolchain that installs SDK row `name`, if this build offers one.
pub fn tool_for_sdk(name: &str) -> Option<Tool> {
    available()
        .iter()
        .copied()
        .find(|t| t.provides().contains(&name))
}

/// The vault folder, or an error when there is no data folder.
pub fn vault() -> Result<PathBuf, String> {
    crate::edition::Dirs::current()
        .map(|d| d.toolchains)
        .ok_or_else(|| "No data folder for toolchains (HOME is not set).".to_owned())
}

/// Install `tool` into `vault`, reporting each step through `progress`.
/// Returns a one-line summary on success.
pub fn install(tool: Tool, vault: &Path, progress: &dyn Fn(&str)) -> Result<String, String> {
    let p = Platform::current()?;
    for dir in ["bin", "sdk", ".download"] {
        std::fs::create_dir_all(vault.join(dir)).map_err(|e| format!("{dir}: {e}"))?;
    }
    let work = vault
        .join(".download")
        .join(format!("{tool:?}").to_lowercase());
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let result = match tool {
        Tool::Rust => rust(&p, vault, &work, progress),
        Tool::Go => go(&p, vault, &work, progress),
        Tool::Node => node(&p, vault, &work, progress),
        Tool::Python => python(&p, vault, &work, progress),
        Tool::Jdk => jdk(&p, vault, &work, progress),
        Tool::Gradle => gradle(vault, &work, progress),
    };
    let _ = std::fs::remove_dir_all(&work);
    result
}

// ---- recipes -------------------------------------------------------------------

fn rust(
    p: &Platform,
    vault: &Path,
    work: &Path,
    progress: &dyn Fn(&str),
) -> Result<String, String> {
    let url = format!(
        "https://static.rust-lang.org/rustup/dist/{}/rustup-init",
        p.triple()
    );
    let sum = first_word(&fetch_text(&format!("{url}.sha256"))?)?;
    let init = work.join("rustup-init");
    download(&url, &init, &sum, progress)?;
    chmod_x(&init)?;
    progress("Running rustup-init (stable, with rust-analyzer)…");
    run(Command::new(&init)
        .args(["-y", "--no-modify-path", "--profile", "default"])
        .args(["--component", "rust-analyzer"])
        .env("CARGO_HOME", vault.join("cargo"))
        .env("RUSTUP_HOME", vault.join("rustup")))?;
    Ok(format!(
        "Rust installed in {}",
        vault.join("cargo").display()
    ))
}

fn go(p: &Platform, vault: &Path, work: &Path, progress: &dyn Fn(&str)) -> Result<String, String> {
    progress("Looking up the latest Go release…");
    let list: serde_json::Value =
        serde_json::from_str(&fetch_text("https://go.dev/dl/?mode=json")?)
            .map_err(|e| format!("go.dev answer: {e}"))?;
    let (os, arch) = (p.go_os(), p.go_arch());
    let file = list
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["stable"].as_bool() == Some(true))
        .flat_map(|r| r["files"].as_array().into_iter().flatten())
        .find(|f| f["os"] == os && f["arch"] == arch && f["kind"] == "archive")
        .ok_or_else(|| format!("No Go archive for {os}/{arch}."))?;
    let name = file["filename"].as_str().unwrap_or_default();
    let sum = file["sha256"].as_str().unwrap_or_default().to_owned();
    let archive = work.join(name);
    download(
        &format!("https://go.dev/dl/{name}"),
        &archive,
        &sum,
        progress,
    )?;
    let sdk = unpack_single_dir(&archive, work, &vault.join("sdk/go"), progress)?;
    link_all(&sdk.join("bin"), &["go", "gofmt"], vault)?;
    Ok(format!(
        "{} installed in {}",
        name.trim_end_matches(".tar.gz"),
        sdk.display()
    ))
}

fn node(
    p: &Platform,
    vault: &Path,
    work: &Path,
    progress: &dyn Fn(&str),
) -> Result<String, String> {
    progress("Looking up the current Node.js LTS…");
    let list: serde_json::Value =
        serde_json::from_str(&fetch_text("https://nodejs.org/dist/index.json")?)
            .map_err(|e| format!("nodejs.org answer: {e}"))?;
    let version = list
        .as_array()
        .into_iter()
        .flatten()
        .find(|r| r["lts"].is_string())
        .and_then(|r| r["version"].as_str())
        .ok_or("No Node.js LTS release listed.")?
        .to_owned();
    let name = format!("node-{version}-{}-{}.tar.gz", p.node_os(), p.node_arch());
    let sums = fetch_text(&format!("https://nodejs.org/dist/{version}/SHASUMS256.txt"))?;
    let sum = sums
        .lines()
        .find(|l| l.ends_with(&format!(" {name}")))
        .and_then(|l| l.split_whitespace().next())
        .ok_or_else(|| format!("{name} is not in SHASUMS256.txt"))?
        .to_owned();
    let archive = work.join(&name);
    download(
        &format!("https://nodejs.org/dist/{version}/{name}"),
        &archive,
        &sum,
        progress,
    )?;
    let sdk = unpack_single_dir(&archive, work, &vault.join("sdk/node"), progress)?;
    link_all(&sdk.join("bin"), &["node", "npm", "npx", "corepack"], vault)?;
    Ok(format!("Node.js {version} installed in {}", sdk.display()))
}

/// uv into `toolchains/bin`, then `uv python install` (uv checks the hashes
/// of the Python builds itself).
fn python(
    p: &Platform,
    vault: &Path,
    work: &Path,
    progress: &dyn Fn(&str),
) -> Result<String, String> {
    let uv = vault.join("bin/uv");
    if !uv.is_file() {
        let name = format!("uv-{}.tar.gz", p.triple());
        let url = format!("https://github.com/astral-sh/uv/releases/latest/download/{name}");
        let sum = first_word(&fetch_text(&format!("{url}.sha256"))?)?;
        let archive = work.join(&name);
        download(&url, &archive, &sum, progress)?;
        let dir = unpack_single_dir(&archive, work, &work.join("uv"), progress)?;
        for exe in ["uv", "uvx"] {
            std::fs::copy(dir.join(exe), vault.join("bin").join(exe))
                .map_err(|e| format!("copy {exe}: {e}"))?;
            chmod_x(&vault.join("bin").join(exe))?;
        }
    }
    progress("Installing the latest Python with uv…");
    run(Command::new(&uv)
        .args(["python", "install", "--preview", "--default"])
        .env("UV_PYTHON_INSTALL_DIR", vault.join("sdk/python"))
        .env("UV_PYTHON_BIN_DIR", vault.join("bin"))
        .env("UV_NO_MODIFY_PATH", "1"))?;
    Ok(format!(
        "uv and Python installed in {}",
        vault.join("bin").display()
    ))
}

fn jdk(p: &Platform, vault: &Path, work: &Path, progress: &dyn Fn(&str)) -> Result<String, String> {
    progress("Looking up Eclipse Temurin 25…");
    let api = format!(
        "https://api.adoptium.net/v3/assets/latest/25/hotspot?architecture={}&image_type=jdk&os={}&vendor=eclipse",
        p.adoptium_arch(),
        p.adoptium_os()
    );
    let list: serde_json::Value = serde_json::from_str(&fetch_text(&api)?)
        .map_err(|e| format!("adoptium.net answer: {e}"))?;
    let pkg = &list[0]["binary"]["package"];
    let (url, sum, name) = (
        pkg["link"]
            .as_str()
            .ok_or("No Temurin 25 package listed.")?,
        pkg["checksum"].as_str().unwrap_or_default().to_owned(),
        pkg["name"].as_str().unwrap_or("jdk.tar.gz"),
    );
    let archive = work.join(name);
    download(url, &archive, &sum, progress)?;
    // `toolchains/jdk` becomes JAVA_HOME; macOS archives keep it in Contents/Home.
    let staged = unpack_single_dir(&archive, work, &work.join("jdk"), progress)?;
    let home = if staged.join("Contents/Home").is_dir() {
        staged.join("Contents/Home")
    } else {
        staged
    };
    replace_dir(&home, &vault.join("jdk"))?;
    Ok(format!(
        "{} installed in {}",
        name,
        vault.join("jdk").display()
    ))
}

fn gradle(vault: &Path, work: &Path, progress: &dyn Fn(&str)) -> Result<String, String> {
    progress("Looking up the current Gradle release…");
    let cur: serde_json::Value =
        serde_json::from_str(&fetch_text("https://services.gradle.org/versions/current")?)
            .map_err(|e| format!("gradle.org answer: {e}"))?;
    let url = cur["downloadUrl"]
        .as_str()
        .ok_or("No Gradle download listed.")?;
    let sum = first_word(&fetch_text(
        cur["checksumUrl"]
            .as_str()
            .ok_or("No Gradle checksum listed.")?,
    )?)?;
    let version = cur["version"].as_str().unwrap_or("?");
    let archive = work.join("gradle.zip");
    download(url, &archive, &sum, progress)?;
    let sdk = unpack_single_dir(&archive, work, &vault.join("sdk/gradle"), progress)?;
    link_all(&sdk.join("bin"), &["gradle"], vault)?;
    Ok(format!("Gradle {version} installed in {}", sdk.display()))
}

// ---- shell PATH (opt-in) -------------------------------------------------------

const BEGIN: &str = "# >>> daedalus toolchains";
const END: &str = "# <<< daedalus toolchains";

/// The profile file the login shell reads: `~/.zprofile` on macOS, else `~/.profile`.
pub fn shell_profile() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    Some(home.join(if cfg!(target_os = "macos") {
        ".zprofile"
    } else {
        ".profile"
    }))
}

/// The block that puts this edition's vault on the user's own `PATH`.
pub fn profile_block(slug: &str, vars: &[(String, PathBuf)], bins: &[PathBuf]) -> String {
    let mut out = format!("{BEGIN} ({slug}) >>>\n");
    for (k, v) in vars {
        out.push_str(&format!("export {k}=\"{}\"\n", v.display()));
    }
    let path: Vec<String> = bins.iter().map(|b| b.display().to_string()).collect();
    out.push_str(&format!("export PATH=\"{}:$PATH\"\n", path.join(":")));
    out.push_str(&format!("{END} ({slug}) <<<\n"));
    out
}

/// `text` with this edition's block replaced by `block` (or appended).
pub fn with_block(text: &str, slug: &str, block: &str) -> String {
    let (begin, end) = (
        format!("{BEGIN} ({slug}) >>>"),
        format!("{END} ({slug}) <<<"),
    );
    if let (Some(a), Some(b)) = (text.find(&begin), text.find(&end))
        && a < b
    {
        let after = b + end.len();
        let after = after + usize::from(text[after..].starts_with('\n'));
        return format!("{}{block}{}", &text[..a], &text[after..]);
    }
    let mut out = text.to_owned();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(block);
    out
}

/// Add (or update) this edition's block in the shell profile. Returns the file.
pub fn add_to_shell_path() -> Result<PathBuf, String> {
    let file = shell_profile().ok_or("HOME is not set.")?;
    let dirs = crate::edition::Dirs::current().ok_or("No data folder.")?;
    let slug = crate::edition::current().map_or("all", |e| e.slug);
    let (vars, bins) = crate::edition::child_env(crate::edition::current(), &dirs, &|p| p.is_dir());
    let vars: Vec<(String, PathBuf)> = vars
        .into_iter()
        .filter(|(k, _)| crate::edition::VAULT_HOMES.iter().any(|(v, _, _)| v == k))
        .map(|(k, v)| (k, PathBuf::from(v)))
        .collect();
    let mut bins = bins;
    let own_bin = dirs.toolchains.join("bin");
    if !bins.contains(&own_bin) {
        bins.insert(0, own_bin);
    }
    let old = std::fs::read_to_string(&file).unwrap_or_default();
    let new = with_block(&old, slug, &profile_block(slug, &vars, &bins));
    if new != old {
        std::fs::write(&file, new).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    Ok(file)
}

// ---- helpers -------------------------------------------------------------------

struct Platform {
    macos: bool,
    arm: bool,
}

impl Platform {
    fn current() -> Result<Self, String> {
        let macos = match std::env::consts::OS {
            "linux" => false,
            "macos" => true,
            other => {
                return Err(format!(
                    "Installing toolchains is not supported on {other} yet."
                ));
            }
        };
        let arm = match std::env::consts::ARCH {
            "x86_64" => false,
            "aarch64" => true,
            other => return Err(format!("No toolchain downloads for {other} processors.")),
        };
        Ok(Self { macos, arm })
    }
    fn triple(&self) -> String {
        let arch = if self.arm { "aarch64" } else { "x86_64" };
        let os = if self.macos {
            "apple-darwin"
        } else {
            "unknown-linux-gnu"
        };
        format!("{arch}-{os}")
    }
    fn go_os(&self) -> &'static str {
        if self.macos { "darwin" } else { "linux" }
    }
    fn go_arch(&self) -> &'static str {
        if self.arm { "arm64" } else { "amd64" }
    }
    fn node_os(&self) -> &'static str {
        self.go_os()
    }
    fn node_arch(&self) -> &'static str {
        if self.arm { "arm64" } else { "x64" }
    }
    fn adoptium_os(&self) -> &'static str {
        if self.macos { "mac" } else { "linux" }
    }
    fn adoptium_arch(&self) -> &'static str {
        if self.arm { "aarch64" } else { "x64" }
    }
}

/// HTTPS only, TLS 1.2+, fail on HTTP errors, follow redirects.
fn curl() -> Command {
    let mut c = crate::lsp::tool_command("curl");
    c.args(["--proto", "=https", "--tlsv1.2", "-fsSL", "--retry", "2"]);
    c
}

fn fetch_text(url: &str) -> Result<String, String> {
    let out = curl()
        .arg(url)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("curl not found ({e}); install curl first."))?;
    if !out.status.success() {
        return Err(format!(
            "Download failed: {url}\n{}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    String::from_utf8(out.stdout).map_err(|e| e.to_string())
}

pub(crate) fn download(
    url: &str,
    to: &Path,
    sha256: &str,
    progress: &dyn Fn(&str),
) -> Result<(), String> {
    if sha256.len() != 64 || !sha256.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!(
            "No valid SHA-256 published for {url}; not installing."
        ));
    }
    progress(&format!("Downloading {url}…"));
    run(curl().arg("-o").arg(to).arg(url))?;
    progress("Checking SHA-256…");
    let got = sha256_of(to)?;
    if !got.eq_ignore_ascii_case(sha256) {
        let _ = std::fs::remove_file(to);
        return Err(format!(
            "Checksum mismatch for {url}\nexpected {sha256}\ngot      {got}\nThe download was deleted."
        ));
    }
    Ok(())
}

fn sha256_of(file: &Path) -> Result<String, String> {
    let try_cmd = |mut c: Command| -> Option<String> {
        let out = c.arg(file).stdin(Stdio::null()).output().ok()?;
        out.status.success().then(|| {
            String::from_utf8_lossy(&out.stdout)
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .to_owned()
        })
    };
    try_cmd(Command::new("sha256sum"))
        .or_else(|| {
            let mut c = Command::new("shasum");
            c.args(["-a", "256"]);
            try_cmd(c)
        })
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Neither sha256sum nor shasum is available.".to_owned())
}

/// Unpack `archive` (one top folder inside) and move that folder to `dest`.
fn unpack_single_dir(
    archive: &Path,
    work: &Path,
    dest: &Path,
    progress: &dyn Fn(&str),
) -> Result<PathBuf, String> {
    progress("Unpacking…");
    let out = work.join("unpacked");
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let name = archive.to_string_lossy();
    if name.ends_with(".zip") {
        run(Command::new("unzip")
            .arg("-q")
            .arg(archive)
            .arg("-d")
            .arg(&out))?;
    } else {
        run(Command::new("tar")
            .arg("-xf")
            .arg(archive)
            .arg("-C")
            .arg(&out))?;
    }
    let mut entries: Vec<PathBuf> = std::fs::read_dir(&out)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .collect();
    let top = match entries.len() {
        1 if entries[0].is_dir() => entries.remove(0),
        _ => out,
    };
    replace_dir(&top, dest)?;
    Ok(dest.to_path_buf())
}

fn replace_dir(from: &Path, to: &Path) -> Result<(), String> {
    if to.exists() {
        std::fs::remove_dir_all(to).map_err(|e| format!("remove {}: {e}", to.display()))?;
    }
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::rename(from, to).map_err(|e| format!("move to {}: {e}", to.display()))
}

/// Symlink each of `names` from `bin` into `vault/bin`.
fn link_all(bin: &Path, names: &[&str], vault: &Path) -> Result<(), String> {
    for name in names {
        let target = bin.join(name);
        if !target.exists() {
            continue;
        }
        let link = vault.join("bin").join(name);
        let _ = std::fs::remove_file(&link);
        #[cfg(unix)]
        std::os::unix::fs::symlink(&target, &link).map_err(|e| format!("link {name}: {e}"))?;
        #[cfg(not(unix))]
        std::fs::copy(&target, &link)
            .map(|_| ())
            .map_err(|e| format!("copy {name}: {e}"))?;
    }
    Ok(())
}

fn chmod_x(file: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }
    let _ = file;
    Ok(())
}

fn first_word(text: &str) -> Result<String, String> {
    text.split_whitespace()
        .next()
        .map(str::to_owned)
        .ok_or_else(|| "Empty checksum file.".to_owned())
}

fn run(cmd: &mut Command) -> Result<(), String> {
    let out = cmd
        .env("PATH", crate::lsp::tool_path())
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{:?}: {e}", cmd.get_program()))?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        let tail: Vec<&str> = err.lines().rev().take(6).collect();
        Err(format!(
            "{:?} failed ({}):\n{}",
            cmd.get_program(),
            out.status,
            tail.into_iter().rev().collect::<Vec<_>>().join("\n")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editions_offer_only_their_languages() {
        assert_eq!(for_edition(Some("rust")), &[Tool::Rust]);
        assert_eq!(for_edition(Some("java")), &[Tool::Jdk, Tool::Gradle]);
        assert!(for_edition(Some("cs")).is_empty());
        assert_eq!(for_edition(None).len(), Tool::ALL.len());
    }

    #[test]
    fn profile_block_is_added_once_and_replaced() {
        let block = |p: &str| {
            profile_block(
                "go",
                &[("GOPATH".into(), PathBuf::from("/v/go"))],
                &[PathBuf::from(p)],
            )
        };
        let start = "export EDITOR=vi";
        let once = with_block(start, "go", &block("/v/bin"));
        assert!(once.starts_with("export EDITOR=vi\n# >>> daedalus toolchains (go) >>>\n"));
        assert!(once.contains("export PATH=\"/v/bin:$PATH\"\n"));
        let twice = with_block(&once, "go", &block("/w/bin"));
        assert_eq!(twice.matches("daedalus toolchains (go) >>>").count(), 1);
        assert!(twice.contains("/w/bin") && !twice.contains("/v/bin"));
        // Another edition's block is left alone.
        let both = with_block(&twice, "rust", &profile_block("rust", &[], &[]));
        assert_eq!(with_block(&both, "go", &block("/w/bin")), both);
    }

    /// Real downloads into a temp vault. Run with
    /// `DAEDALUS_TEST_TOOLS=go,node cargo test -p daedalus-services -- --ignored live_install`.
    #[test]
    #[ignore = "network: downloads real toolchains"]
    fn live_install() {
        let vault = std::env::temp_dir().join(format!("daedalus-vault-{}", std::process::id()));
        let wanted = std::env::var("DAEDALUS_TEST_TOOLS").unwrap_or_else(|_| "go".into());
        for tool in Tool::ALL {
            if !wanted
                .split(',')
                .any(|w| w.eq_ignore_ascii_case(&format!("{tool:?}")))
            {
                continue;
            }
            let msg = install(tool, &vault, &|m| eprintln!("  {m}")).unwrap();
            eprintln!("{tool:?}: {msg}");
            let (exe, arg) = match tool {
                Tool::Rust => ("cargo/bin/cargo", "--version"),
                Tool::Go => ("bin/go", "version"),
                Tool::Node => ("bin/node", "--version"),
                Tool::Python => ("bin/python3", "--version"),
                Tool::Jdk => ("jdk/bin/java", "-version"),
                Tool::Gradle => continue,
            };
            let out = Command::new(vault.join(exe)).arg(arg).output().unwrap();
            assert!(out.status.success(), "{exe} {arg} failed");
            eprintln!(
                "  runs: {}",
                String::from_utf8_lossy(&[out.stdout, out.stderr].concat())
                    .lines()
                    .next()
                    .unwrap_or("")
            );
        }
        let _ = std::fs::remove_dir_all(&vault);
    }

    #[test]
    fn bad_checksum_is_refused_before_download() {
        let err = download(
            "https://example.invalid/x",
            Path::new("/nonexistent"),
            "abc",
            &|_| {},
        )
        .unwrap_err();
        assert!(err.contains("No valid SHA-256"));
    }
}
