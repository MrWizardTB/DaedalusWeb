//! Maven tool window: what `pom.xml` declares (coordinates, Java release,
//! modules, dependencies, plugins) and the lifecycle phases, which run
//! through the Run pipeline (`./mvnw` when present, else `mvn`).
//!
//! The POM is read with a small XML reader below — elements, text,
//! comments, CDATA and `${property}` references; no namespaces or DTDs,
//! which POMs do not need.

use std::path::{Path, PathBuf};

use crate::command::MavenAction;
use crate::run::{RunConfig, RunKind};
use crate::state::AppState;

/// The default lifecycle, plus `clean` and `site`, in the order IntelliJ
/// lists them.
pub const LIFECYCLE: [(&str, &str); 9] = [
    ("clean", "Delete the target directory"),
    ("validate", "Check the project is correct"),
    ("compile", "Compile the main sources"),
    ("test", "Run the unit tests"),
    ("package", "Build the jar / war"),
    ("verify", "Run integration checks"),
    ("install", "Install into ~/.m2"),
    ("site", "Generate the project site"),
    ("deploy", "Copy to the remote repository"),
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MavenInfo {
    /// `groupId:artifactId:version`.
    pub coordinates: String,
    /// `<name>`, else the artifactId.
    pub name: String,
    pub packaging: String,
    /// `maven.compiler.release` / `source`, or the compiler plugin's.
    pub java: Option<String>,
    pub modules: Vec<String>,
    /// `groupId:artifactId:version` plus ` (scope)` when not compile.
    pub dependencies: Vec<String>,
    pub plugins: Vec<String>,
    /// `mvnw` next to the POM.
    pub wrapper: bool,
    pub pom: PathBuf,
    /// Why the POM could not be read, if it could not.
    pub error: Option<String>,
}

pub fn is_maven(root: &Path) -> bool {
    root.join("pom.xml").is_file()
}

// ---- a minimal XML reader ------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Element {
    pub name: String,
    pub text: String,
    pub children: Vec<Element>,
}

impl Element {
    pub fn child(&self, name: &str) -> Option<&Element> {
        self.children.iter().find(|c| c.name == name)
    }

    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> {
        self.children.iter().filter(move |c| c.name == name)
    }

    /// Trimmed text of a direct child.
    pub fn text_of(&self, name: &str) -> Option<&str> {
        self.child(name)
            .map(|c| c.text.trim())
            .filter(|t| !t.is_empty())
    }
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// Parse a document; returns its root element.
pub fn parse_xml(src: &str) -> Result<Element, String> {
    let mut stack: Vec<Element> = vec![Element::default()];
    let mut rest = src;
    while !rest.is_empty() {
        let Some(lt) = rest.find('<') else {
            stack
                .last_mut()
                .expect("root")
                .text
                .push_str(&unescape(rest));
            break;
        };
        stack
            .last_mut()
            .expect("root")
            .text
            .push_str(&unescape(&rest[..lt]));
        rest = &rest[lt..];
        if let Some(r) = rest.strip_prefix("<!--") {
            let end = r.find("-->").ok_or("unterminated comment")?;
            rest = &r[end + 3..];
        } else if let Some(r) = rest.strip_prefix("<![CDATA[") {
            let end = r.find("]]>").ok_or("unterminated CDATA")?;
            stack.last_mut().expect("root").text.push_str(&r[..end]);
            rest = &r[end + 3..];
        } else if rest.starts_with("<?") || rest.starts_with("<!") {
            let end = rest.find('>').ok_or("unterminated declaration")?;
            rest = &rest[end + 1..];
        } else if let Some(r) = rest.strip_prefix("</") {
            let end = r.find('>').ok_or("unterminated end tag")?;
            let name = r[..end].trim();
            let done = stack
                .pop()
                .filter(|_| !stack.is_empty())
                .ok_or("unexpected end tag")?;
            if done.name != name {
                return Err(format!("</{name}> closes <{}>", done.name));
            }
            stack.last_mut().expect("parent").children.push(done);
            rest = &r[end + 1..];
        } else {
            let end = rest.find('>').ok_or("unterminated tag")?;
            let tag = &rest[1..end];
            let self_closing = tag.ends_with('/');
            let tag = tag.trim_end_matches('/');
            let name = tag.split_whitespace().next().unwrap_or("").to_owned();
            if name.is_empty() {
                return Err("empty tag name".into());
            }
            let el = Element {
                name,
                ..Default::default()
            };
            if self_closing {
                stack.last_mut().expect("parent").children.push(el);
            } else {
                stack.push(el);
            }
            rest = &rest[end + 1..];
        }
    }
    if stack.len() != 1 {
        return Err(format!(
            "<{}> is not closed",
            stack.last().map_or("", |e| e.name.as_str())
        ));
    }
    let doc = stack.pop().expect("document");
    doc.children
        .into_iter()
        .next()
        .ok_or_else(|| "no root element".into())
}

// ---- POM -------------------------------------------------------------------------

/// Replace `${name}` with POM properties and project coordinates.
fn interpolate(s: &str, props: &[(String, String)]) -> String {
    let mut out = s.to_owned();
    for _ in 0..4 {
        let Some(start) = out.find("${") else { break };
        let Some(len) = out[start..].find('}') else {
            break;
        };
        let key = &out[start + 2..start + len];
        let Some((_, v)) = props.iter().find(|(k, _)| k == key) else {
            break;
        };
        out = format!("{}{}{}", &out[..start], v, &out[start + len + 1..]);
    }
    out
}

fn coords(el: &Element, props: &[(String, String)]) -> String {
    let g = el.text_of("groupId").unwrap_or("");
    let a = el.text_of("artifactId").unwrap_or("?");
    let mut s = if g.is_empty() {
        a.to_owned()
    } else {
        format!("{g}:{a}")
    };
    if let Some(v) = el.text_of("version") {
        s.push(':');
        s.push_str(v);
    }
    interpolate(&s, props)
}

/// What the tool window shows for the POM at `root/pom.xml`.
pub fn inspect(root: &Path) -> MavenInfo {
    let pom = root.join("pom.xml");
    let mut info = MavenInfo {
        wrapper: root
            .join(if cfg!(windows) { "mvnw.cmd" } else { "mvnw" })
            .is_file(),
        name: root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        packaging: "jar".into(),
        pom: pom.clone(),
        ..Default::default()
    };
    let text = match std::fs::read_to_string(&pom) {
        Ok(t) => t,
        Err(e) => {
            info.error = Some(e.to_string());
            return info;
        }
    };
    let project = match parse_xml(&text) {
        Ok(p) if p.name == "project" => p,
        Ok(p) => {
            info.error = Some(format!("root element is <{}>, not <project>", p.name));
            return info;
        }
        Err(e) => {
            info.error = Some(format!("pom.xml: {e}"));
            return info;
        }
    };
    let parent = project.child("parent");
    let inherit = |k: &str| {
        project
            .text_of(k)
            .or_else(|| parent.and_then(|p| p.text_of(k)))
            .unwrap_or("")
            .to_owned()
    };
    let (group, artifact, version) = (
        inherit("groupId"),
        inherit("artifactId"),
        inherit("version"),
    );
    let mut props: Vec<(String, String)> = project
        .child("properties")
        .map(|p| {
            p.children
                .iter()
                .map(|c| (c.name.clone(), c.text.trim().to_owned()))
                .collect()
        })
        .unwrap_or_default();
    for (k, v) in [
        ("project.groupId", &group),
        ("project.artifactId", &artifact),
        ("project.version", &version),
    ] {
        props.push((k.into(), v.clone()));
    }
    info.coordinates = [group.as_str(), artifact.as_str(), version.as_str()]
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(":");
    if let Some(n) = project
        .text_of("name")
        .or(Some(artifact.as_str()).filter(|a| !a.is_empty()))
    {
        info.name = interpolate(n, &props);
    }
    if let Some(p) = project.text_of("packaging") {
        info.packaging = p.to_owned();
    }
    let prop = |k: &str| props.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    info.java = prop("maven.compiler.release")
        .or_else(|| prop("maven.compiler.source"))
        .or_else(|| prop("java.version"));
    if let Some(m) = project.child("modules") {
        info.modules = m
            .children_named("module")
            .map(|c| c.text.trim().to_owned())
            .collect();
    }
    if let Some(d) = project.child("dependencies") {
        info.dependencies = d
            .children_named("dependency")
            .map(|dep| {
                let mut s = coords(dep, &props);
                if let Some(scope) = dep.text_of("scope").filter(|s| *s != "compile") {
                    s.push_str(&format!(" ({scope})"));
                }
                s
            })
            .collect();
    }
    if let Some(plugins) = project.child("build").and_then(|b| b.child("plugins")) {
        for p in plugins.children_named("plugin") {
            info.plugins.push(coords(p, &props));
            if info.java.is_none()
                && p.text_of("artifactId") == Some("maven-compiler-plugin")
                && let Some(c) = p.child("configuration")
            {
                info.java = c
                    .text_of("release")
                    .or_else(|| c.text_of("source"))
                    .map(|v| interpolate(v, &props));
            }
        }
    }
    info.java = info.java.map(|j| interpolate(&j, &props));
    info
}

// ---- state -----------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MavenState {
    pub info: Option<MavenInfo>,
    pub expanded: std::collections::BTreeSet<String>,
    pub selected: Option<String>,
    /// Seconds since the epoch of the last phase started here.
    pub last_run: Option<u64>,
}

impl AppState {
    pub(crate) fn refresh_maven(&mut self) {
        let Some(root) = self.project.root.clone().filter(|r| is_maven(r)) else {
            self.maven = MavenState::default();
            return;
        };
        if self.maven.expanded.is_empty() {
            self.maven.expanded.insert("Lifecycle".into());
        }
        self.maven.info = Some(inspect(&root));
    }

    pub(crate) fn maven_action(&mut self, action: MavenAction) {
        match action {
            MavenAction::Refresh => self.refresh_maven(),
            MavenAction::Toggle(g) => {
                if !self.maven.expanded.remove(&g) {
                    self.maven.expanded.insert(g);
                }
            }
            MavenAction::Select(p) => self.maven.selected = Some(p),
            MavenAction::Run(goals) => {
                let Some(root) = self.project.root.clone() else {
                    return;
                };
                let mut cfg = RunConfig::new(format!("mvn {goals}"), RunKind::Maven);
                cfg.command = goals.clone();
                cfg.activate_tool_window = false;
                match cfg.launch(&root, &self.config) {
                    Ok(launch) => {
                        self.maven.selected = Some(goals);
                        self.maven.last_run = Some(crate::config::unix_now());
                        self.launch_adhoc(&cfg.name, launch, false);
                    }
                    Err(e) => self.report(format!("Cannot run mvn {goals}: {e}"), true),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POM: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!-- maze solver -->
<project xmlns="http://maven.apache.org/POM/4.0.0">
  <modelVersion>4.0.0</modelVersion>
  <parent>
    <groupId>dev.daedalus</groupId>
    <artifactId>labyrinth-parent</artifactId>
    <version>1.2.0</version>
  </parent>
  <artifactId>labyrinth-core</artifactId>
  <name>Labyrinth &amp; Core</name>
  <properties>
    <maven.compiler.release>21</maven.compiler.release>
    <junit.version>5.10.2</junit.version>
  </properties>
  <modules><module>solver</module><module>render</module></modules>
  <dependencies>
    <dependency>
      <groupId>org.junit.jupiter</groupId>
      <artifactId>junit-jupiter</artifactId>
      <version>${junit.version}</version>
      <scope>test</scope>
    </dependency>
    <dependency>
      <groupId>${project.groupId}</groupId>
      <artifactId>maze-model</artifactId>
      <version>${project.version}</version>
    </dependency>
  </dependencies>
  <build><plugins>
    <plugin><artifactId>maven-surefire-plugin</artifactId><version>3.2.5</version></plugin>
    <plugin><groupId>org.codehaus.mojo</groupId><artifactId>exec-maven-plugin</artifactId>
      <configuration><mainClass><![CDATA[dev.daedalus.Main]]></mainClass></configuration>
    </plugin>
  </plugins></build>
</project>
"#;

    #[test]
    fn xml_reader_handles_comments_cdata_and_nesting() {
        let e = parse_xml("<a><!-- x --><b>1 &lt; 2</b><c/><d><![CDATA[<raw>]]></d></a>").unwrap();
        assert_eq!(e.name, "a");
        assert_eq!(e.text_of("b"), Some("1 < 2"));
        assert!(e.child("c").is_some());
        assert_eq!(e.text_of("d"), Some("<raw>"));
        assert!(parse_xml("<a><b></a>").is_err());
        assert!(parse_xml("<a>").is_err());
        assert!(parse_xml("").is_err());
    }

    #[test]
    fn reads_a_pom() {
        let d = std::env::temp_dir().join(format!("daedalus-maven-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        assert!(!is_maven(&d));
        std::fs::write(d.join("pom.xml"), POM).unwrap();
        assert!(is_maven(&d));
        let i = inspect(&d);
        assert_eq!(i.error, None);
        assert_eq!(i.coordinates, "dev.daedalus:labyrinth-core:1.2.0");
        assert_eq!(i.name, "Labyrinth & Core");
        assert_eq!(i.packaging, "jar");
        assert_eq!(i.java.as_deref(), Some("21"));
        assert_eq!(i.modules, ["solver", "render"]);
        assert_eq!(
            i.dependencies,
            [
                "org.junit.jupiter:junit-jupiter:5.10.2 (test)",
                "dev.daedalus:maze-model:1.2.0"
            ]
        );
        assert_eq!(
            i.plugins,
            [
                "maven-surefire-plugin:3.2.5",
                "org.codehaus.mojo:exec-maven-plugin"
            ]
        );
        assert!(!i.wrapper);
        std::fs::write(d.join("pom.xml"), "<project><artifactId>x</project>").unwrap();
        assert!(inspect(&d).error.is_some());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    #[cfg_attr(edition_build, ignore = "tests the all-languages build")]
    fn running_a_phase_uses_the_run_pipeline() {
        let d = std::env::temp_dir().join(format!("daedalus-maven-run-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("pom.xml"), POM).unwrap();
        let mut s = AppState::default();
        s.apply(crate::Command::OpenProject(d.clone()));
        s.apply(crate::Command::ShowWindow(crate::WindowId::Maven));
        assert!(s.maven.info.is_some());
        assert!(s.maven.expanded.contains("Lifecycle"));
        let fx = s.apply(crate::Command::Maven(MavenAction::Run(
            "clean package".into(),
        )));
        let launch = fx
            .iter()
            .find_map(|c| match c {
                crate::Command::StartRun(l) => Some(l),
                _ => None,
            })
            .expect("StartRun");
        assert!(launch.program.ends_with("mvn"));
        assert_eq!(launch.args[..3], ["-B", "clean", "package"]);
        assert_eq!(s.maven.selected.as_deref(), Some("clean package"));
        let _ = std::fs::remove_dir_all(d);
    }
}
