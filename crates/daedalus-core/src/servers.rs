//! Getting language servers onto the machine: where the IDE looks for them
//! besides `PATH` (the project's `node_modules/.bin`, the IDE's own server
//! folder) and how it installs a missing one in the background with the
//! toolchain that ships it (npm or bun, pip in a private venv, rustup, go,
//! cargo), or by downloading the server's release (jdtls, Kotlin,
//! marksman) with curl or wget. Nothing is installed globally: npm and pip packages go into the
//! IDE's folder (one npm folder per language, so Vue's TypeScript 6 and
//! the TypeScript 7 server never overwrite each other), so removing that
//! folder removes them.

use std::path::{Path, PathBuf};

use crate::language::Language;

/// How a language's server is installed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recipe {
    /// npm packages, installed into the IDE's `node` folder.
    Npm(&'static [&'static str]),
    /// pip packages, installed into the IDE's private Python venv.
    Pip(&'static [&'static str]),
    /// `rustup component add …`.
    Rustup(&'static str),
    /// `go install …@latest`.
    Go(&'static str),
    /// `cargo install …`.
    Cargo(&'static [&'static str]),
    /// `dotnet tool update --tool-path …` (installs when missing).
    Dotnet(&'static str),
    /// Release archives (or single programs) downloaded into the IDE's
    /// folder and unpacked there, in order.
    Download(&'static [Download]),
    /// No automatic install; the text says what to do.
    Manual(&'static str),
}

/// What a downloaded release looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Archive {
    TarGz,
    /// `.tar.xz`, unpacked with `tar -xJf`.
    TarXz,
    Zip,
    /// One gzip-compressed program, named so after `gunzip`.
    GzExe(&'static str),
    /// The download is the program itself.
    Exe(&'static str),
}

/// A server (or the runtime it needs) shipped as a release download.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Download {
    /// Shown to the user ("Eclipse JDT LS").
    pub name: &'static str,
    pub url: &'static str,
    pub archive: Archive,
    /// Folder inside the IDE's server folder it is unpacked into.
    pub folder: &'static str,
    /// Leading path parts dropped when unpacking (a versioned top folder).
    pub strip: u8,
    /// Where the server's programs are, relative to `folder`; `None` for
    /// a runtime that is not searched for servers.
    pub bin: Option<&'static str>,
    /// Programs the server itself runs on, with a name for messages.
    pub needs: &'static [(&'static str, &'static str)],
}

const JDTLS: Download = Download {
    name: "Eclipse JDT LS",
    url: "https://download.eclipse.org/jdtls/snapshots/jdt-language-server-latest.tar.gz",
    archive: Archive::TarGz,
    folder: "jdtls",
    strip: 0,
    bin: Some("bin"),
    // The `jdtls` launcher is a Python script.
    needs: &[("python3", "Python 3")],
};

/// Current jdtls runs on Java 25, newer than most installed JDKs, so it
/// gets its own Eclipse Temurin runtime (`--java-executable`).
const JDTLS_JRE_FOLDER: &str = "jdtls-jre";

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const JRE_URL: Option<&str> =
    Some("https://api.adoptium.net/v3/binary/latest/25/ga/linux/x64/jre/hotspot/normal/eclipse");
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
const JRE_URL: Option<&str> = Some(
    "https://api.adoptium.net/v3/binary/latest/25/ga/linux/aarch64/jre/hotspot/normal/eclipse",
);
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const JRE_URL: Option<&str> =
    Some("https://api.adoptium.net/v3/binary/latest/25/ga/mac/aarch64/jre/hotspot/normal/eclipse");
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
const JRE_URL: Option<&str> =
    Some("https://api.adoptium.net/v3/binary/latest/25/ga/mac/x64/jre/hotspot/normal/eclipse");
#[cfg(not(any(
    all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ),
    target_os = "macos"
)))]
const JRE_URL: Option<&str> = None;

const JDTLS_JRE: Download = Download {
    name: "Java 25 runtime",
    url: match JRE_URL {
        Some(u) => u,
        None => "",
    },
    archive: Archive::TarGz,
    folder: JDTLS_JRE_FOLDER,
    strip: 1,
    bin: None,
    needs: &[],
};

static JAVA_DOWNLOADS: [Download; 2] = [JDTLS, JDTLS_JRE];
/// Without a runtime download for this platform, Java 25 must be installed.
static JAVA_DOWNLOADS_SYSTEM: [Download; 1] = [Download {
    needs: &[("java", "Java 25 or newer"), ("python3", "Python 3")],
    ..JDTLS
}];

static KOTLIN_LS: [Download; 1] = [Download {
    name: "kotlin-language-server",
    url: "https://github.com/fwcd/kotlin-language-server/releases/latest/download/server.zip",
    archive: Archive::Zip,
    folder: "kotlin",
    strip: 0,
    bin: Some("server/bin"),
    needs: &[("java", "Java")],
}];

/// marksman ships one self-contained program per platform.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const MARKSMAN_URL: Option<&str> =
    Some("https://github.com/artempyanykh/marksman/releases/latest/download/marksman-linux-x64");
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
const MARKSMAN_URL: Option<&str> =
    Some("https://github.com/artempyanykh/marksman/releases/latest/download/marksman-linux-arm64");
#[cfg(target_os = "macos")]
const MARKSMAN_URL: Option<&str> =
    Some("https://github.com/artempyanykh/marksman/releases/latest/download/marksman-macos");
#[cfg(all(windows, target_arch = "x86_64"))]
const MARKSMAN_URL: Option<&str> =
    Some("https://github.com/artempyanykh/marksman/releases/latest/download/marksman.exe");
#[cfg(not(any(
    all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ),
    target_os = "macos",
    all(windows, target_arch = "x86_64")
)))]
const MARKSMAN_URL: Option<&str> = None;

static MARKSMAN: [Download; 1] = [Download {
    name: "marksman",
    url: match MARKSMAN_URL {
        Some(u) => u,
        None => "",
    },
    archive: Archive::Exe(if cfg!(windows) {
        "marksman.exe"
    } else {
        "marksman"
    }),
    folder: "marksman",
    strip: 0,
    bin: Some("bin"),
    needs: &[],
}];

/// The Java runtime the IDE downloaded for jdtls, if any.
pub fn jdtls_java() -> Option<PathBuf> {
    let java = managed_dir()?
        .join(JDTLS_JRE_FOLDER)
        .join(if cfg!(target_os = "macos") {
            "Contents/Home/bin/java"
        } else {
            "bin/java"
        });
    java.is_file().then_some(java)
}

/// The install recipe for `lang`'s server family.
pub fn recipe(lang: Language) -> Recipe {
    match lang.server_family() {
        Language::Rust => Recipe::Rustup("rust-analyzer"),
        Language::Python => Recipe::Pip(&["basedpyright"]),
        // TypeScript 7 is its own language server (`tsc --lsp --stdio`).
        Language::TypeScript => Recipe::Npm(&["typescript@7"]),
        Language::Go => Recipe::Go("golang.org/x/tools/gopls"),
        Language::Shell => Recipe::Npm(&["bash-language-server"]),
        Language::Json | Language::Html | Language::Css => {
            Recipe::Npm(&["vscode-langservers-extracted"])
        }
        // Version 2 runs on its own (version 3 needs a TypeScript plugin
        // host). Both load TypeScript's JavaScript API, which ends at 6.
        Language::Vue => Recipe::Npm(&["typescript@6", "@vue/language-server@2"]),
        Language::Svelte => Recipe::Npm(&["typescript@6", "svelte-language-server"]),
        Language::Toml => Recipe::Cargo(&["taplo-cli", "--locked", "--features", "lsp"]),
        Language::Kotlin => Recipe::Download(&KOTLIN_LS),
        Language::Java if JRE_URL.is_some() => Recipe::Download(&JAVA_DOWNLOADS),
        Language::Java => Recipe::Download(&JAVA_DOWNLOADS_SYSTEM),
        // LLVM's clangd builds are published on PyPI: no root needed.
        Language::Cpp => Recipe::Pip(&["clangd"]),
        Language::Markdown if MARKSMAN_URL.is_some() => Recipe::Download(&MARKSMAN),
        Language::Markdown => {
            Recipe::Manual("Download marksman from its GitHub releases and put it on PATH.")
        }
        Language::Extra(_) => lang.extra().map_or(Recipe::Manual(""), |l| l.recipe),
        _ => Recipe::Manual(""),
    }
}

impl Recipe {
    pub fn is_automatic(self) -> bool {
        !matches!(self, Self::Manual(_))
    }

    /// The command, as a person would type it.
    pub fn describe(self) -> String {
        match self {
            Self::Npm(p) => format!("npm install {}", p.join(" ")),
            Self::Pip(p) => format!("pip install {}", p.join(" ")),
            Self::Rustup(c) => format!("rustup component add {c}"),
            Self::Go(m) => format!("go install {m}@latest"),
            Self::Cargo(a) => format!("cargo install {}", a.join(" ")),
            Self::Dotnet(t) => format!("dotnet tool install {t}"),
            Self::Download(d) => {
                let parts: Vec<String> = d
                    .iter()
                    .map(|d| format!("{} from {}", d.name, host(d.url)))
                    .collect();
                format!("download {}", parts.join(" and "))
            }
            Self::Manual(t) => t.to_owned(),
        }
    }

    /// The tool the recipe needs, for "needs npm" messages.
    fn tool(self) -> &'static str {
        match self {
            Self::Npm(_) => "Node.js (npm or bun)",
            Self::Pip(_) => "Python 3",
            Self::Rustup(_) => "rustup",
            Self::Go(_) => "Go",
            Self::Cargo(_) => "cargo",
            Self::Dotnet(_) => "the .NET SDK (dotnet)",
            Self::Download(_) => "curl or wget",
            Self::Manual(_) => "",
        }
    }
}

fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.split('/').next().unwrap_or(rest)
}

/// Why `lang`'s server cannot be installed automatically on this machine
/// (a toolchain is missing), or `None` when Install will work.
pub fn install_blocker(lang: Language) -> Option<String> {
    if !recipe(lang).is_automatic() {
        return None;
    }
    let dir = managed_dir().unwrap_or_default();
    plan(lang, &dir, crate::lsp::locate_exe).err()
}

/// One program run of an install.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
}

/// The IDE's own server folder: `$DAEDALUS_SERVERS_DIR`, else this
/// edition's data directory (`~/.local/share/daedalusIDEA[-<slug>]/servers`).
pub fn managed_dir() -> Option<PathBuf> {
    crate::edition::Dirs::current().map(|d| d.servers)
}

fn venv_bin(venv: &Path) -> PathBuf {
    if cfg!(windows) {
        venv.join("Scripts")
    } else {
        venv.join("bin")
    }
}

/// The npm folder for `lang`'s servers inside `dir`.
pub fn npm_folder(dir: &Path, lang: Language) -> PathBuf {
    dir.join("npm")
        .join(lang.server_family().lsp_id(Path::new("")))
}

/// Where installed servers' programs end up inside `dir`.
pub fn bin_dirs_in(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir.join("npm"))
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path().join("node_modules").join(".bin"))
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out.push(venv_bin(&dir.join("python")));
    out.push(dir.join("dotnet"));
    for lang in Language::every() {
        if let Recipe::Download(list) = recipe(lang) {
            for d in list {
                let Some(bin) = d.bin.map(|b| dir.join(d.folder).join(b)) else {
                    continue;
                };
                if !out.contains(&bin) {
                    out.push(bin);
                }
            }
        }
    }
    out
}

/// Directories searched for servers besides `PATH` and the toolchains:
/// the IDE's server folder. Never the project's own folders (see
/// [`crate::lsp::find_server_in`]); `project` is ignored.
pub fn search_dirs(project: Option<&Path>) -> Vec<PathBuf> {
    let _ = project;
    let mut out = Vec::new();
    if let Some(dir) = managed_dir() {
        out.extend(bin_dirs_in(&dir));
    }
    out
}

/// TypeScript's `lib` folder with its JavaScript API (TypeScript 6 and
/// older), for servers that load it (Vue, Svelte, typescript-language-
/// server): the one installed by the IDE for `lang`.
///
/// Security: not the project's `node_modules/typescript` — the server
/// loads and runs that code as soon as a file opens.
pub fn typescript_sdk(project: &Path, lang: Language) -> Option<PathBuf> {
    let _ = project;
    let mut places = Vec::new();
    if let Some(dir) = managed_dir() {
        places.push(npm_folder(&dir, lang).join("node_modules/typescript/lib"));
    }
    places
        .into_iter()
        .find(|p| p.join("typescript.js").is_file())
}

/// Major version of the npm package a program in `node_modules/.bin`
/// (or a global symlink to it) belongs to.
pub fn npm_package_major(program: &Path) -> Option<u64> {
    let real = program.canonicalize().ok()?;
    // …/<package>/bin/<exe> → …/<package>/package.json
    let pkg = real.parent()?.parent()?.join("package.json");
    let text = std::fs::read_to_string(pkg).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    v.get("version")?.as_str()?.split('.').next()?.parse().ok()
}

/// The programs to run to install `recipe` into `dir`, located with
/// `locate` (PATH and toolchain folders). An error says what is missing.
pub fn plan(
    lang: Language,
    dir: &Path,
    locate: impl Fn(&str) -> Option<PathBuf>,
) -> Result<Vec<Step>, String> {
    let recipe = recipe(lang);
    let need = || format!("Installing needs {}, which was not found", recipe.tool());
    let strs = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    Ok(match recipe {
        Recipe::Npm(pkgs) => {
            let node = npm_folder(dir, lang);
            if let Some(npm) = locate("npm") {
                let mut args = strs(&[
                    "install",
                    "--prefix",
                    &node.to_string_lossy(),
                    "--no-fund",
                    "--no-audit",
                    "--loglevel=error",
                ]);
                args.extend(strs(pkgs));
                vec![Step {
                    program: npm,
                    args,
                    cwd: Some(node),
                }]
            } else if let Some(bun) = locate("bun") {
                let mut args = strs(&["add", "--cwd", &node.to_string_lossy()]);
                args.extend(strs(pkgs));
                vec![Step {
                    program: bun,
                    args,
                    cwd: Some(node),
                }]
            } else {
                return Err(need());
            }
        }
        Recipe::Pip(pkgs) => {
            let python = locate("python3")
                .or_else(|| locate("python"))
                .ok_or_else(need)?;
            let venv = dir.join("python");
            let mut steps = Vec::new();
            let venv_python = venv_bin(&venv).join(if cfg!(windows) {
                "python.exe"
            } else {
                "python"
            });
            if !venv_python.is_file() {
                steps.push(Step {
                    program: python,
                    args: strs(&["-m", "venv", &venv.to_string_lossy()]),
                    cwd: Some(dir.to_path_buf()),
                });
            }
            let mut args = strs(&["-m", "pip", "install", "--quiet", "--upgrade"]);
            args.extend(strs(pkgs));
            steps.push(Step {
                program: venv_python,
                args,
                cwd: Some(dir.to_path_buf()),
            });
            steps
        }
        Recipe::Rustup(component) => vec![Step {
            program: locate("rustup").ok_or_else(need)?,
            args: strs(&["component", "add", component]),
            cwd: None,
        }],
        Recipe::Go(module) => vec![Step {
            program: locate("go").ok_or_else(need)?,
            args: vec!["install".into(), format!("{module}@latest")],
            cwd: None,
        }],
        Recipe::Cargo(args) => {
            let mut a = vec!["install".to_owned()];
            a.extend(strs(args));
            vec![Step {
                program: locate("cargo").ok_or_else(need)?,
                args: a,
                cwd: None,
            }]
        }
        Recipe::Dotnet(tool) => {
            let path = dir.join("dotnet");
            vec![Step {
                program: locate("dotnet").ok_or_else(need)?,
                args: vec![
                    "tool".into(),
                    "update".into(),
                    "--tool-path".into(),
                    path.to_string_lossy().into_owned(),
                    tool.into(),
                ],
                cwd: Some(dir.to_path_buf()),
            }]
        }
        Recipe::Download(list) => {
            let mut steps = Vec::new();
            for d in list {
                steps.extend(download_steps(d, dir, &locate)?);
            }
            steps
        }
        Recipe::Manual(text) => return Err(text.to_owned()),
    })
}

/// Fetch `d` with curl (or wget) and unpack it into its folder.
fn download_steps(
    d: &Download,
    dir: &Path,
    locate: &impl Fn(&str) -> Option<PathBuf>,
) -> Result<Vec<Step>, String> {
    for (program, what) in d.needs {
        if locate(program).is_none() {
            return Err(format!("{} needs {what}, which was not found", d.name));
        }
    }
    let need = |what: &str| format!("Installing needs {what}, which was not found");
    let dest = dir.join(d.folder);
    let s = |p: &Path| p.to_string_lossy().into_owned();
    // Archives are fetched next to their folder, which is emptied before
    // unpacking so an update never mixes old and new files.
    let file = match d.archive {
        Archive::TarGz => dir.join(format!("{}.download.tar.gz", d.folder)),
        Archive::TarXz => dir.join(format!("{}.download.tar.xz", d.folder)),
        Archive::Zip => dir.join(format!("{}.download.zip", d.folder)),
        Archive::Exe(exe) => dest.join(d.bin.unwrap_or("")).join(exe),
        Archive::GzExe(exe) => dest.join(d.bin.unwrap_or("")).join(format!("{exe}.gz")),
    };
    let fetch_cwd = file.parent().map(Path::to_path_buf);
    let mut steps = vec![if let Some(curl) = locate("curl") {
        Step {
            program: curl,
            args: vec![
                "-fsSL".into(),
                // https only, redirects included.
                "--proto".into(),
                "=https".into(),
                "--proto-redir".into(),
                "=https".into(),
                "--retry".into(),
                "2".into(),
                "-o".into(),
                s(&file),
                d.url.into(),
            ],
            cwd: fetch_cwd,
        }
    } else if let Some(wget) = locate("wget") {
        Step {
            program: wget,
            args: vec![
                "-q".into(),
                "--https-only".into(),
                "-O".into(),
                s(&file),
                d.url.into(),
            ],
            cwd: fetch_cwd,
        }
    } else {
        return Err(need("curl or wget"));
    }];
    let single = matches!(d.archive, Archive::Exe(_) | Archive::GzExe(_));
    if !single {
        let rm = locate("rm").ok_or_else(|| need("rm"))?;
        steps.push(Step {
            program: rm,
            args: vec!["-rf".into(), s(&dest)],
            cwd: Some(dir.to_path_buf()),
        });
    }
    match d.archive {
        Archive::TarGz | Archive::TarXz => {
            let flag = if d.archive == Archive::TarGz {
                "-xzf"
            } else {
                "-xJf"
            };
            let mut args = vec![flag.into(), s(&file), "-C".into(), s(&dest)];
            if d.strip > 0 {
                args.push(format!("--strip-components={}", d.strip));
            }
            steps.push(Step {
                program: locate("tar").ok_or_else(|| need("tar"))?,
                args,
                cwd: Some(dest.clone()),
            })
        }
        Archive::Zip => steps.push(Step {
            program: locate("unzip").ok_or_else(|| need("unzip"))?,
            args: vec!["-q".into(), "-o".into(), s(&file), "-d".into(), s(&dest)],
            cwd: Some(dest.clone()),
        }),
        Archive::Exe(_) => {}
        Archive::GzExe(_) => steps.push(Step {
            program: locate("gunzip").ok_or_else(|| need("gunzip"))?,
            args: vec!["-f".into(), s(&file)],
            cwd: file.parent().map(Path::to_path_buf),
        }),
    }
    if !single && let Some(rm) = locate("rm") {
        steps.push(Step {
            program: rm,
            args: vec!["-f".into(), s(&file)],
            cwd: None,
        });
    }
    if single
        && !cfg!(windows)
        && let Some(chmod) = locate("chmod")
    {
        let program = match d.archive {
            Archive::GzExe(exe) => file.with_file_name(exe),
            _ => file.clone(),
        };
        steps.push(Step {
            program: chmod,
            args: vec!["+x".into(), s(&program)],
            cwd: None,
        });
    }
    Ok(steps)
}

/// Run `steps` one after another; the last lines of a failing step's
/// output make the error.
pub fn run_steps(steps: &[Step]) -> Result<(), String> {
    for s in steps {
        if let Some(cwd) = &s.cwd {
            std::fs::create_dir_all(cwd).map_err(|e| format!("{}: {e}", cwd.display()))?;
        }
        let mut cmd = crate::lsp::tool_command(&s.program);
        cmd.args(&s.args)
            .stdin(std::process::Stdio::null())
            .env("NO_UPDATE_NOTIFIER", "1")
            .env("PIP_DISABLE_PIP_VERSION_CHECK", "1");
        if let Some(cwd) = &s.cwd {
            cmd.current_dir(cwd);
        }
        let out = cmd
            .output()
            .map_err(|e| format!("{}: {e}", s.program.display()))?;
        if !out.status.success() {
            let text = String::from_utf8_lossy(&out.stderr).into_owned()
                + &String::from_utf8_lossy(&out.stdout);
            let tail: Vec<&str> = text
                .lines()
                .filter(|l| !l.trim().is_empty())
                .rev()
                .take(4)
                .collect();
            let tail: Vec<&str> = tail.into_iter().rev().collect();
            let name = s
                .program
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            return Err(format!("{name} failed: {}", tail.join(" · ")));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_languages_install_with_npm() {
        assert_eq!(
            recipe(Language::Scss),
            Recipe::Npm(&["vscode-langservers-extracted"])
        );
        assert_eq!(recipe(Language::Html), recipe(Language::Css));
        assert!(recipe(Language::Vue).is_automatic());
        assert!(recipe(Language::Java).is_automatic());
        assert_eq!(
            recipe(Language::JavaScript).describe(),
            "npm install typescript@7"
        );
    }

    #[test]
    fn server_only_languages_plan_their_installs() {
        let dir = Path::new("/srv/ide");
        let found = |exe: &str| Some(PathBuf::from(format!("/usr/bin/{exe}")));
        let lang = |n| Language::named(n).unwrap();
        let progs = |steps: &[Step]| -> Vec<String> {
            steps
                .iter()
                .map(|s| {
                    s.program
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .into_owned()
                })
                .collect()
        };
        // dotnet tools go into the IDE's folder.
        let steps = plan(lang("C#"), dir, found).unwrap();
        assert_eq!(steps[0].args[..2], ["tool".to_owned(), "update".to_owned()]);
        assert!(steps[0].args.contains(&"/srv/ide/dotnet".to_owned()));
        assert!(bin_dirs_in(dir).contains(&dir.join("dotnet")));
        // npm folder per language id.
        let steps = plan(lang("YAML"), dir, found).unwrap();
        assert_eq!(
            steps[0].cwd.as_deref(),
            Some(Path::new("/srv/ide/npm/yaml"))
        );
        if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            // .tar.xz unpacks with -J; a gzip program is gunzipped and made executable.
            let steps = plan(lang("Zig"), dir, found).unwrap();
            assert!(
                steps
                    .iter()
                    .any(|s| s.args.first().is_some_and(|a| a == "-xJf"))
            );
            let steps = plan(lang("Standard ML"), dir, found).unwrap();
            assert_eq!(progs(&steps), ["curl", "gunzip", "chmod"]);
            assert!(steps[2].args[1].ends_with("millet/bin/millet-ls"));
            // A runtime the server needs is checked first.
            let no_crystal = |exe: &str| (exe != "crystal").then(|| found(exe)).flatten();
            let e = plan(lang("Crystal"), dir, no_crystal).unwrap_err();
            assert!(e.contains("Crystal compiler"), "{e}");
        }
        // Manual ones say what to do.
        let e = plan(lang("Haskell"), dir, found).unwrap_err();
        assert!(e.contains("ghcup"), "{e}");
    }

    #[test]
    fn plans_use_the_ide_folder() {
        let dir = Path::new("/srv/ide");
        let found = |exe: &str| Some(PathBuf::from(format!("/usr/bin/{exe}")));
        let steps = plan(Language::Scss, dir, found).unwrap();
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].program, Path::new("/usr/bin/npm"));
        assert!(steps[0].args.contains(&"/srv/ide/npm/css".to_owned()));
        assert!(
            steps[0]
                .args
                .contains(&"vscode-langservers-extracted".to_owned())
        );
        // No npm: bun does the same job.
        let only_bun = |exe: &str| (exe == "bun").then(|| PathBuf::from("/b/bun"));
        let steps = plan(Language::Html, dir, only_bun).unwrap();
        assert_eq!(steps[0].args[0], "add");
        // Python servers get a private venv first.
        let steps = plan(Language::Python, dir, found).unwrap();
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].args[..2], ["-m".to_owned(), "venv".to_owned()]);
        assert!(steps[1].program.starts_with("/srv/ide/python"));
        // Nothing to run with: a clear error.
        let none = |_: &str| None;
        let e = plan(Language::Html, dir, none).unwrap_err();
        assert!(e.contains("Node.js"), "{e}");
        // jdtls is downloaded and unpacked into its own folder.
        let steps = plan(Language::Java, dir, found).unwrap();
        assert_eq!(steps[0].program, Path::new("/usr/bin/curl"));
        assert!(
            steps[0]
                .args
                .iter()
                .any(|a| a.contains("jdt-language-server"))
        );
        assert_eq!(steps[1].args, ["-rf", "/srv/ide/jdtls"]);
        assert_eq!(steps[2].program, Path::new("/usr/bin/tar"));
        assert!(steps[2].args.contains(&"/srv/ide/jdtls".to_owned()));
        assert!(bin_dirs_in(dir).contains(&dir.join("jdtls/bin")));
        assert!(bin_dirs_in(dir).contains(&dir.join("kotlin/server/bin")));
        // …with its own Java 25 runtime (version folder stripped).
        let jre = steps.iter().find(|s| {
            s.program.ends_with("tar") && s.args.contains(&"/srv/ide/jdtls-jre".to_owned())
        });
        assert!(
            jre.is_some_and(|s| s.args.contains(&"--strip-components=1".to_owned())),
            "{steps:?}"
        );
        // Kotlin runs on the system Java: without it, say so before downloading.
        let no_java = |exe: &str| (exe != "java").then(|| PathBuf::from(format!("/usr/bin/{exe}")));
        let e = plan(Language::Kotlin, dir, no_java).unwrap_err();
        assert!(e.contains("needs Java"), "{e}");
        // No curl: wget.
        let no_curl = |exe: &str| (exe != "curl").then(|| PathBuf::from(format!("/usr/bin/{exe}")));
        let steps = plan(Language::Kotlin, dir, no_curl).unwrap();
        assert_eq!(steps[0].program, Path::new("/usr/bin/wget"));
        assert_eq!(steps[2].program, Path::new("/usr/bin/unzip"));
        // clangd comes from PyPI into the private venv (no sudo).
        assert_eq!(recipe(Language::C), Recipe::Pip(&["clangd"]));
        assert_eq!(
            recipe(Language::Java).describe(),
            "download Eclipse JDT LS from download.eclipse.org and Java 25 runtime from api.adoptium.net"
        );
        // Each language installs into its own npm folder.
        assert_ne!(
            npm_folder(dir, Language::Vue),
            npm_folder(dir, Language::JavaScript)
        );
        assert_eq!(npm_folder(dir, Language::Less), dir.join("npm/css"));
    }

    #[test]
    fn failing_step_reports_its_output() {
        let sh = PathBuf::from("/bin/sh");
        if !sh.is_file() {
            return;
        }
        let ok = Step {
            program: sh.clone(),
            args: vec!["-c".into(), "true".into()],
            cwd: None,
        };
        assert!(run_steps(&[ok]).is_ok());
        let bad = Step {
            program: sh,
            args: vec!["-c".into(), "echo 'E404 not found' >&2; exit 1".into()],
            cwd: None,
        };
        let e = run_steps(&[bad]).unwrap_err();
        assert!(e.contains("E404"), "{e}");
    }
}

#[cfg(test)]
mod install_tests {
    use super::*;

    /// Installs the web servers for real with npm into
    /// `$DAEDALUS_SERVERS_DIR` (network needed), then finds them.
    /// `DAEDALUS_SERVERS_DIR=/tmp/x cargo test -p daedalus-core -- --ignored real_install`
    #[test]
    #[ignore]
    fn real_install_of_web_servers() {
        let Some(dir) = std::env::var_os("DAEDALUS_SERVERS_DIR").map(PathBuf::from) else {
            eprintln!("set DAEDALUS_SERVERS_DIR; skipping");
            return;
        };
        let langs: Vec<Language> = match std::env::var("DAEDALUS_INSTALL_LANGS") {
            Ok(v) => Language::every()
                .filter(|l| {
                    v.split(',')
                        .any(|n| n.eq_ignore_ascii_case(l.display_name()))
                })
                .collect(),
            Err(_) => vec![
                Language::Html,
                Language::TypeScript,
                Language::Vue,
                Language::Svelte,
            ],
        };
        for lang in langs {
            let steps = plan(lang, &dir, crate::lsp::locate_exe).expect("plan");
            run_steps(&steps).expect("install");
            // Found: the one just installed, or one already on the machine.
            let spec = crate::lsp::find_server_in(lang, None).expect("installed server found");
            assert!(install_blocker(lang).is_none());
            assert!(
                bin_dirs_in(&dir).iter().any(|d| d.is_dir()),
                "nothing installed"
            );
            eprintln!("{lang:?}: {} {:?}", spec.program.display(), spec.args);
        }
    }
}
