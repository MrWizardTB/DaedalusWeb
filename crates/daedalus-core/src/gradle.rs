//! Gradle tool window: project facts read from the build files (wrapper
//! version, JDK toolchain, plugins, dependencies), the task list parsed
//! from `gradle tasks --all`, and running a task through the Run pipeline.

use std::path::{Path, PathBuf};

use crate::command::{Command, GradleAction};
use crate::run::{RunConfig, RunKind};
use crate::state::AppState;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    pub name: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskGroup {
    pub name: String,
    pub tasks: Vec<Task>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GradleInfo {
    pub name: String,
    pub build_file: Option<PathBuf>,
    pub wrapper: bool,
    /// From gradle/wrapper/gradle-wrapper.properties ("8.10").
    pub gradle_version: Option<String>,
    /// From `jvmToolchain(21)` / `languageVersion.set(JavaLanguageVersion.of(21))`.
    pub jdk: Option<String>,
    pub plugins: Vec<String>,
    pub dependencies: Vec<String>,
}

pub fn is_gradle(root: &Path) -> bool {
    [
        "settings.gradle.kts",
        "settings.gradle",
        "build.gradle.kts",
        "build.gradle",
    ]
    .iter()
    .any(|f| root.join(f).is_file())
}

fn between<'a>(s: &'a str, open: &str) -> Option<&'a str> {
    let start = s.find(open)? + open.len();
    let rest = &s[start..];
    let mut depth = 1;
    for (i, c) in rest.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&rest[..i]);
                }
            }
            _ => {}
        }
    }
    None
}

fn quoted(s: &str) -> Option<String> {
    let q = s.find(['"', '\''])?;
    let c = s[q..].chars().next()?;
    let rest = &s[q + 1..];
    Some(rest[..rest.find(c)?].to_owned())
}

pub fn inspect(root: &Path) -> GradleInfo {
    let build_file = ["build.gradle.kts", "build.gradle"]
        .iter()
        .map(|f| root.join(f))
        .find(|p| p.is_file());
    let text = build_file
        .as_ref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default();
    let mut info = GradleInfo {
        name: crate::run::gradle_project_name(root).unwrap_or_else(|| {
            root.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        }),
        wrapper: root.join("gradlew").is_file() || root.join("gradlew.bat").is_file(),
        build_file,
        ..Default::default()
    };
    if let Ok(props) =
        std::fs::read_to_string(root.join("gradle/wrapper/gradle-wrapper.properties"))
        && let Some(url) = props
            .lines()
            .find_map(|l| l.trim().strip_prefix("distributionUrl="))
        && let Some(v) = url.rsplit("gradle-").next()
    {
        info.gradle_version = Some(
            v.trim_end_matches(".zip")
                .trim_end_matches("-bin")
                .trim_end_matches("-all")
                .to_owned(),
        );
    }
    for line in text.lines().map(str::trim) {
        let num = |s: &str| s.chars().filter(char::is_ascii_digit).collect::<String>();
        if let Some((_, rest)) = line.split_once("jvmToolchain(") {
            info.jdk = Some(num(rest.split(')').next().unwrap_or("")));
        } else if let Some((_, rest)) = line.split_once("JavaLanguageVersion.of(") {
            info.jdk = Some(num(rest.split(')').next().unwrap_or("")));
        }
    }
    if let Some(block) = between(&text, "plugins {") {
        for line in block
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with("//"))
        {
            let id = if let Some(rest) = line
                .strip_prefix("id(")
                .or_else(|| line.strip_prefix("id "))
            {
                quoted(rest)
            } else if let Some(rest) = line.strip_prefix("kotlin(") {
                quoted(rest).map(|k| format!("org.jetbrains.kotlin.{k}"))
            } else if let Some(rest) = line.strip_prefix("alias(") {
                Some(
                    rest.trim_end_matches(')')
                        .trim_start_matches("libs.plugins.")
                        .to_owned(),
                )
            } else {
                Some(line.split_whitespace().next().unwrap_or(line).to_owned())
            };
            if let Some(id) = id.filter(|i| !i.is_empty()) {
                info.plugins.push(id);
            }
        }
    }
    if let Some(block) = between(&text, "dependencies {") {
        for line in block
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with("//"))
        {
            let (conf, rest) = line.split_once('(').unwrap_or((line, ""));
            let dep = quoted(rest)
                .or_else(|| {
                    let r = rest.trim_end_matches(')').trim();
                    r.strip_prefix("libs.").map(str::to_owned)
                })
                .unwrap_or_else(|| rest.trim_end_matches(')').to_owned());
            if !dep.is_empty() {
                info.dependencies.push(format!("{} · {dep}", conf.trim()));
            }
        }
    }
    info
}

/// What the tree shows before `gradle tasks` answers: the usual tasks.
pub fn default_groups(info: &GradleInfo) -> Vec<TaskGroup> {
    let app = info
        .plugins
        .iter()
        .any(|p| p == "application" || p.ends_with("application"));
    let mut tasks = vec![Task {
        name: "build".into(),
        description: "Assembles and tests this project.".into(),
    }];
    if app {
        tasks.push(Task {
            name: "run".into(),
            description: "Runs this project as a JVM application".into(),
        });
    }
    tasks.push(Task {
        name: "test".into(),
        description: "Runs the test suite.".into(),
    });
    tasks.push(Task {
        name: "clean".into(),
        description: "Deletes the build directory.".into(),
    });
    vec![TaskGroup {
        name: "Tasks".into(),
        tasks,
    }]
}

/// Parse `gradle tasks --all --console=plain` output into groups.
pub fn parse_tasks(output: &str) -> Vec<TaskGroup> {
    let lines: Vec<&str> = output.lines().collect();
    let mut groups: Vec<TaskGroup> = Vec::new();
    let mut i = 0;
    while i + 1 < lines.len() {
        let (head, rule) = (lines[i].trim(), lines[i + 1].trim());
        let is_rule = !rule.is_empty() && rule.chars().all(|c| c == '-');
        if is_rule
            && !head.is_empty()
            && !head.starts_with("Tasks runnable")
            && !head.starts_with("All tasks")
        {
            let name = head.trim_end_matches(" tasks").to_owned();
            let mut tasks = Vec::new();
            i += 2;
            while i < lines.len() && !lines[i].trim().is_empty() {
                let l = lines[i].trim();
                let (n, d) = l.split_once(" - ").unwrap_or((l, ""));
                if !n.contains(' ') {
                    tasks.push(Task {
                        name: n.to_owned(),
                        description: d.to_owned(),
                    });
                }
                i += 1;
            }
            if !tasks.is_empty() && name != "Rules" {
                groups.push(TaskGroup { name, tasks });
            }
            continue;
        }
        i += 1;
    }
    groups
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GradleState {
    pub info: Option<GradleInfo>,
    /// From `gradle tasks`; `None` while not loaded.
    pub groups: Option<Result<Vec<TaskGroup>, String>>,
    pub loading: bool,
    pub expanded: std::collections::BTreeSet<String>,
    pub selected: Option<String>,
    /// Seconds since the epoch of the last task started here.
    pub last_run: Option<u64>,
}

impl GradleState {
    /// Groups to draw: loaded ones, else the defaults.
    pub fn shown_groups(&self) -> Vec<TaskGroup> {
        match (&self.groups, &self.info) {
            (Some(Ok(g)), _) if !g.is_empty() => g.clone(),
            (_, Some(info)) => default_groups(info),
            _ => Vec::new(),
        }
    }
}

impl AppState {
    pub(crate) fn refresh_gradle(&mut self, load_tasks: bool) {
        let Some(root) = self.project.root.clone().filter(|r| is_gradle(r)) else {
            self.gradle = GradleState::default();
            return;
        };
        let info = inspect(&root);
        if self.gradle.expanded.is_empty() {
            self.gradle.expanded.insert("Tasks".into());
        }
        self.gradle.info = Some(info);
        if load_tasks && !self.gradle.loading {
            let mut cfg = RunConfig::new("gradle tasks", RunKind::Gradle);
            cfg.command = "tasks --all --console=plain".into();
            match cfg.launch(&root, &self.config) {
                Ok(launch) => {
                    self.gradle.loading = true;
                    self.effects.push(Command::GradleLoadTasks(launch));
                }
                Err(e) => self.gradle.groups = Some(Err(e)),
            }
        }
    }

    pub(crate) fn gradle_action(&mut self, action: GradleAction) {
        match action {
            GradleAction::Refresh => self.refresh_gradle(true),
            GradleAction::Toggle(g) => {
                if !self.gradle.expanded.remove(&g) {
                    self.gradle.expanded.insert(g);
                }
            }
            GradleAction::Select(t) => self.gradle.selected = Some(t),
            GradleAction::Run(task) => {
                let Some(root) = self.project.root.clone() else {
                    return;
                };
                let mut cfg = RunConfig::new(format!("gradle {task}"), RunKind::Gradle);
                cfg.command = task.clone();
                cfg.activate_tool_window = false;
                match cfg.launch(&root, &self.config) {
                    Ok(launch) => {
                        self.gradle.selected = Some(task);
                        self.gradle.last_run = Some(crate::config::unix_now());
                        self.launch_adhoc(&cfg.name, launch, false);
                    }
                    Err(e) => self.report(format!("Cannot run {task}: {e}"), true),
                }
            }
        }
    }

    pub(crate) fn gradle_tasks_loaded(&mut self, result: Result<String, String>) {
        self.gradle.loading = false;
        self.gradle.groups = Some(result.and_then(|out| {
            let g = parse_tasks(&out);
            if g.is_empty() {
                Err(out
                    .lines()
                    .rev()
                    .find(|l| !l.trim().is_empty())
                    .unwrap_or("No tasks")
                    .to_owned())
            } else {
                Ok(g)
            }
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TASKS: &str = "\
> Task :tasks

------------------------------------------------------------
Tasks runnable from root project 'labyrinth-core'
------------------------------------------------------------

Application tasks
-----------------
run - Runs this project as a JVM application

Build tasks
-----------
assemble - Assembles the outputs of this project.
build - Assembles and tests this project.
clean - Deletes the build directory.

Verification tasks
------------------
check - Runs all checks.
test - Runs the test suite.

Rules
-----
Pattern: clean<TaskName>: Cleans the output files of a task.

To see all tasks and more detail, run gradle tasks --all
";

    #[test]
    fn parses_groups_and_reads_build_files() {
        let g = parse_tasks(TASKS);
        let names: Vec<&str> = g.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["Application", "Build", "Verification"]);
        assert_eq!(
            g[1].tasks[1],
            Task {
                name: "build".into(),
                description: "Assembles and tests this project.".into()
            }
        );

        let d = std::env::temp_dir().join(format!("daedalus-gradle-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("gradle/wrapper")).unwrap();
        std::fs::write(
            d.join("settings.gradle.kts"),
            "rootProject.name = \"labyrinth-core\"\n",
        )
        .unwrap();
        std::fs::write(
            d.join("build.gradle.kts"),
            "plugins {\n    kotlin(\"jvm\") version \"2.0.21\"\n    application\n}\nkotlin {\n    jvmToolchain(21)\n}\ndependencies {\n    implementation(\"org.example:maze:1.0\")\n    testImplementation(kotlin(\"test\"))\n}\n",
        )
        .unwrap();
        std::fs::write(
            d.join("gradle/wrapper/gradle-wrapper.properties"),
            "distributionUrl=https\\://services.gradle.org/distributions/gradle-8.10-bin.zip\n",
        )
        .unwrap();
        let info = inspect(&d);
        assert_eq!(info.name, "labyrinth-core");
        assert_eq!(info.gradle_version.as_deref(), Some("8.10"));
        assert_eq!(info.jdk.as_deref(), Some("21"));
        assert_eq!(info.plugins, ["org.jetbrains.kotlin.jvm", "application"]);
        assert_eq!(
            info.dependencies[0],
            "implementation · org.example:maze:1.0"
        );
        let defaults: Vec<String> = default_groups(&info)[0]
            .tasks
            .iter()
            .map(|t| t.name.clone())
            .collect();
        assert_eq!(defaults, ["build", "run", "test", "clean"]);
        let _ = std::fs::remove_dir_all(d);
    }
}
