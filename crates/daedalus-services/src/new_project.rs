//! New Project wizard: templates, the wizard's draft, validation and the
//! files each template writes.
//!
//! [`generate`] is pure (spec → relative paths and contents) so templates are
//! testable without touching disk; [`create`] writes them and initialises Git,
//! reporting each step for the wizard's progress panel.

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Template {
    KotlinConsole,
    JavaApplication,
    PythonPackage,
    TypeScriptWeb,
    GoService,
    RustCli,
    CppCmake,
    /// A data-driven starter: an index into [`crate::starters::STARTERS`].
    Starter(u8),
    Empty,
}

impl Template {
    pub const ALL: [Self; 8] = [
        Self::KotlinConsole,
        Self::JavaApplication,
        Self::PythonPackage,
        Self::TypeScriptWeb,
        Self::GoService,
        Self::RustCli,
        Self::CppCmake,
        Self::Empty,
    ];

    /// Every template in display order: the built-in ones, the starters,
    /// then Empty.
    pub fn all() -> Vec<Self> {
        let n = Self::ALL.len();
        Self::ALL[..n - 1]
            .iter()
            .copied()
            .chain((0..crate::starters::STARTERS.len()).map(|i| Self::Starter(i as u8)))
            .chain([Self::Empty])
            .collect()
    }

    pub fn starter(self) -> Option<&'static crate::starters::Starter> {
        match self {
            Self::Starter(i) => crate::starters::STARTERS.get(i as usize).copied(),
            _ => None,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Starter(_) => self.starter().map_or("", |s| s.title),
            Self::KotlinConsole => "Kotlin Console",
            Self::JavaApplication => "Java Application",
            Self::PythonPackage => "Python Package",
            Self::TypeScriptWeb => "TypeScript Web",
            Self::GoService => "Go Service",
            Self::RustCli => "Rust CLI",
            Self::CppCmake => "C++ CMake",
            Self::Empty => "Any Language",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Starter(_) => self.starter().map_or("", |s| s.subtitle),
            Self::KotlinConsole => "Kotlin · Gradle",
            Self::JavaApplication => "Java 21 · Maven",
            Self::PythonPackage => "Python 3.13 · uv",
            Self::TypeScriptWeb => "TypeScript · Vite",
            Self::GoService => "Go 1.23 · modules",
            Self::RustCli => "Rust · Cargo",
            Self::CppCmake => "C++20 · CMake",
            Self::Empty => "src/, tests/, docs/ for any language",
        }
    }

    /// Language used by the "Language:" filter ("" for Empty).
    pub fn language(self) -> &'static str {
        match self {
            Self::Starter(_) => self.starter().map_or("", |s| s.language),
            Self::KotlinConsole => "Kotlin",
            Self::JavaApplication => "Java",
            Self::PythonPackage => "Python",
            Self::TypeScriptWeb => "TypeScript",
            Self::GoService => "Go",
            Self::RustCli => "Rust",
            Self::CppCmake => "C++",
            Self::Empty => "",
        }
    }

    pub fn build_options(self) -> &'static [&'static str] {
        match self {
            Self::Starter(_) => self
                .starter()
                .map_or(&["None"], |s| std::slice::from_ref(&s.build)),
            Self::KotlinConsole => &["Gradle (Kotlin DSL)", "Gradle (Groovy DSL)"],
            Self::JavaApplication => &["Maven", "Gradle (Kotlin DSL)"],
            Self::PythonPackage => &["uv"],
            Self::TypeScriptWeb => &["Vite"],
            Self::GoService => &["Go modules"],
            Self::RustCli => &["Cargo"],
            Self::CppCmake => &["CMake"],
            Self::Empty => &["None"],
        }
    }

    pub fn is_jvm(self) -> bool {
        matches!(self, Self::KotlinConsole | Self::JavaApplication)
    }

    pub fn is_kotlin(self) -> bool {
        matches!(self, Self::KotlinConsole)
    }

    /// Label of the group field, if the template has one.
    pub fn group_label(self) -> Option<&'static str> {
        match self {
            t if t.is_jvm() => Some("Group / package"),
            Self::GoService => Some("Module path"),
            _ => None,
        }
    }

    pub fn default_name(self) -> &'static str {
        match self {
            Self::GoService => "thread-service",
            Self::TypeScriptWeb => "minotaur-web",
            Self::Starter(_) => self.starter().map_or("untitled", |s| s.default_name),
            _ => "untitled",
        }
    }

    pub fn has_tests(self) -> bool {
        match self.starter() {
            Some(s) => !s.tests.is_empty() || s.test_run.is_some(),
            None => self != Self::Empty,
        }
    }
}

pub const JDK_VERSIONS: [&str; 3] = ["21", "17", "23"];
pub const KOTLIN_VERSIONS: [&str; 2] = ["2.1.0", "2.0.21"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WizardStep {
    #[default]
    Template,
    Details,
    Review,
}

impl WizardStep {
    pub const ALL: [Self; 3] = [Self::Template, Self::Details, Self::Review];

    pub fn title(self) -> &'static str {
        match self {
            Self::Template => "Language & template",
            Self::Details => "Project details",
            Self::Review => "Review & create",
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }
}

/// Everything needed to create a project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectSpec {
    pub template: Template,
    pub name: String,
    /// JVM package or Go module path.
    pub group: String,
    /// Directory to create (includes the name).
    pub location: PathBuf,
    /// Index into [`Template::build_options`].
    pub build: usize,
    pub jdk: String,
    pub kotlin: String,
    pub sample_tests: bool,
    pub git_init: bool,
    /// Language of an Any Language project (from the wizard's Language filter).
    pub language: Option<crate::language::Language>,
}

impl ProjectSpec {
    pub fn new(template: Template, parent: &Path) -> Self {
        let name = unique_name(parent, template.default_name());
        Self {
            template,
            location: parent.join(&name),
            group: default_group(template, &name),
            name,
            build: 0,
            jdk: JDK_VERSIONS[0].into(),
            kotlin: KOTLIN_VERSIONS[0].into(),
            sample_tests: false,
            git_init: true,
            language: None,
        }
    }

    pub fn build_label(&self) -> &'static str {
        let opts = self.template.build_options();
        opts.get(self.build).copied().unwrap_or(opts[0])
    }

    fn groovy(&self) -> bool {
        self.build_label().contains("Groovy")
    }

    fn gradle(&self) -> bool {
        self.build_label().starts_with("Gradle")
    }

    /// Rename, keeping the location's last component in step when it still
    /// matches the old name.
    pub fn set_name(&mut self, name: String) {
        if self.location.file_name() == Some(std::ffi::OsStr::new(&self.name))
            && let Some(parent) = self.location.parent()
        {
            self.location = parent.join(&name);
        }
        if self.group == default_group(self.template, &self.name) {
            self.group = default_group(self.template, &name);
        }
        self.name = name;
    }

    /// The first problem with the spec, for the field it concerns.
    pub fn validate(&self) -> Result<(), (Field, String)> {
        // A template or language from another edition is never created here.
        let lang = match self.language {
            Some(l) if self.template == Template::Empty => l.display_name(),
            _ => self.template.language(),
        };
        if !lang.is_empty() && !crate::edition::offers_language(lang) {
            return Err((
                Field::Name,
                format!(
                    "{lang} projects are not part of {}",
                    crate::edition::PRODUCT_NAME
                ),
            ));
        }
        let n = self.name.trim();
        if n.is_empty() {
            return Err((Field::Name, "Enter a project name".into()));
        }
        if n.starts_with(['.', '-'])
            || !n
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        {
            return Err((
                Field::Name,
                "Use letters, digits, '-', '_' or '.' (not first)".into(),
            ));
        }
        if self.template.is_jvm() && !is_java_package(&self.group) {
            return Err((
                Field::Group,
                "Use a dotted package name such as com.example.app".into(),
            ));
        }
        if self.template == Template::GoService
            && (self.group.trim().is_empty() || self.group.contains(char::is_whitespace))
        {
            return Err((
                Field::Group,
                "Enter a module path such as example.com/thread".into(),
            ));
        }
        if !self.location.is_absolute() {
            return Err((Field::Location, "Location must be an absolute path".into()));
        }
        match std::fs::read_dir(&self.location).map(|mut rd| rd.next().is_some()) {
            Ok(true) => {
                return Err((Field::Location, "Folder exists and is not empty".into()));
            }
            Ok(false) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) if self.location.exists() => {
                return Err((Field::Location, "A file with that name exists".into()));
            }
            Err(e) => return Err((Field::Location, e.to_string())),
        }
        Ok(())
    }

    /// File the editor opens after creation (relative to the location).
    pub fn main_file(&self) -> Option<PathBuf> {
        if let Some(s) = self.template.starter() {
            let names = crate::starters::Names::new(self.name.trim());
            return Some(PathBuf::from(names.fill(s.main)));
        }
        generate(self)
            .into_iter()
            .find(|(p, _)| {
                let n = p.file_name().map(|n| n.to_string_lossy().into_owned());
                matches!(
                    n.as_deref(),
                    Some(
                        "Main.kt"
                            | "App.java"
                            | "__main__.py"
                            | "main.ts"
                            | "main.go"
                            | "main.rs"
                            | "main.cpp"
                    )
                )
            })
            .map(|(p, _)| p)
            .or_else(|| Some(PathBuf::from("README.md")))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Name,
    Group,
    Location,
}

fn is_java_package(s: &str) -> bool {
    !s.is_empty()
        && s.split('.').all(|seg| {
            let mut c = seg.chars();
            c.next()
                .is_some_and(|f| f.is_ascii_alphabetic() || f == '_')
                && c.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        })
}

/// `dev.daedalus.<name>` for JVM templates, `example.com/<name>` for Go.
pub fn default_group(t: Template, name: &str) -> String {
    let ident: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect::<String>()
        .to_lowercase();
    let ident = match ident.chars().next() {
        Some(c) if c.is_ascii_alphabetic() => ident,
        _ => format!("app{ident}"),
    };
    match t {
        Template::GoService => format!("example.com/{name}"),
        t if t.is_jvm() => format!("dev.daedalus.{ident}"),
        _ => String::new(),
    }
}

/// `base`, or `base-2`, `base-3`… if a folder of that name exists.
pub fn unique_name(parent: &Path, base: &str) -> String {
    if !parent.join(base).exists() {
        return base.to_owned();
    }
    (2..1000)
        .map(|i| format!("{base}-{i}"))
        .find(|n| !parent.join(n).exists())
        .unwrap_or_else(|| base.to_owned())
}

/// The wizard's draft, kept in `AppState` while the dialog is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WizardState {
    pub step: WizardStep,
    pub filter: String,
    /// `None`: all languages.
    pub language: Option<&'static str>,
    pub spec: ProjectSpec,
    /// Parent folder new projects go into by default.
    pub parent: PathBuf,
    /// Progress lines once Create was pressed.
    pub progress: Vec<Progress>,
    pub creating: bool,
    /// Steps expected in total (for the progress bar).
    pub total_steps: usize,
    /// The sidebar's "New Project" entry is selected: the template is the
    /// main one of the language picked with the Language buttons.
    pub generic: bool,
    /// Details › Advanced Settings is expanded.
    pub advanced: bool,
    /// Open the created project in a new window (when one is open here).
    pub new_window: bool,
    /// Parent folders projects were created in before, newest first.
    pub recent_parents: Vec<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    pub text: String,
    pub state: ProgressState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressState {
    Done,
    Running,
    Failed,
}

impl WizardState {
    pub fn new(parent: PathBuf) -> Self {
        // New Project with the edition's first language, like IntelliJ.
        let first = new_project_languages()
            .first()
            .and_then(|l| Template::primary_for(l));
        Self {
            step: WizardStep::Template,
            filter: String::new(),
            language: None,
            spec: ProjectSpec::new(first.unwrap_or(Template::Empty), &parent),
            parent,
            progress: Vec::new(),
            creating: false,
            total_steps: 0,
            generic: first.is_some(),
            advanced: false,
            new_window: false,
            recent_parents: Vec::new(),
        }
    }

    /// A new wizard with last time's choices (folder, language, build
    /// system, JDK, window) where they still apply.
    pub fn with_prefs(parent: PathBuf, p: &crate::config::NewProjectConfig) -> Self {
        let recent: Vec<PathBuf> = p
            .recent_parents
            .iter()
            .filter(|d| d.is_dir())
            .cloned()
            .collect();
        let mut w = Self::new(recent.first().cloned().unwrap_or(parent));
        w.recent_parents = recent;
        w.new_window = p.open_in_new_window;
        if let Some(l) = new_project_languages()
            .into_iter()
            .find(|l| *l == p.language)
        {
            w.pick_language(l);
        }
        if let Some(i) = w
            .spec
            .template
            .build_options()
            .iter()
            .position(|b| *b == p.build)
        {
            w.spec.build = i;
        }
        if JDK_VERSIONS.contains(&p.jdk.as_str()) {
            w.spec.jdk = p.jdk.clone();
        }
        w
    }

    /// The "New Project" entry's Language button: that language's main
    /// template, keeping the build system when it has the same one.
    pub fn pick_language(&mut self, l: &str) {
        let Some(t) = Template::primary_for(l) else {
            return;
        };
        let build = self.spec.build_label();
        self.select_template(t);
        self.generic = true;
        if let Some(i) = t.build_options().iter().position(|b| *b == build) {
            self.spec.build = i;
        }
    }

    /// Sidebar "New Project".
    pub fn select_new_project(&mut self) {
        let l = match self.spec.template.language() {
            l if Template::primary_for(l).is_some() => l,
            _ => new_project_languages().first().copied().unwrap_or(""),
        };
        self.pick_language(l);
    }

    /// Whether this edition lists `language`.
    pub fn offers(&self, language: &str) -> bool {
        crate::edition::offers_language(language)
    }

    /// Templates passing the search box and language filter.
    pub fn visible_templates(&self) -> Vec<Template> {
        let f = self.filter.trim().to_lowercase();
        Template::all()
            .into_iter()
            .filter(|t| self.offers(t.language()) || *t == Template::Empty)
            .filter(|t| {
                self.language
                    .is_none_or(|l| t.language() == l || *t == Template::Empty)
            })
            .filter(|t| {
                f.is_empty()
                    || t.title().to_lowercase().contains(&f)
                    || t.subtitle().to_lowercase().contains(&f)
                    || t.language().to_lowercase().contains(&f)
            })
            .collect()
    }

    pub fn select_template(&mut self, t: Template) {
        self.generic = false;
        if t == self.spec.template {
            return;
        }
        let keep_name =
            self.spec.name != unique_name(&self.parent, self.spec.template.default_name());
        let mut spec = ProjectSpec::new(t, &self.parent);
        if keep_name {
            spec.set_name(self.spec.name.clone());
        }
        spec.git_init = self.spec.git_init;
        spec.sample_tests = self.spec.sample_tests;
        spec.jdk = self.spec.jdk.clone();
        spec.language = self.language.and_then(language_named);
        self.spec = spec;
    }

    /// The Language filter; it also sets an Any Language project's language.
    pub fn set_language(&mut self, l: Option<&'static str>) {
        self.language = l;
        self.spec.language = l.and_then(language_named);
    }

    pub fn can_advance(&self) -> bool {
        match self.step {
            WizardStep::Template => true,
            WizardStep::Details | WizardStep::Review => self.spec.validate().is_ok(),
        }
    }

    pub fn fraction(&self) -> f32 {
        if self.total_steps == 0 {
            return 0.0;
        }
        let done = self
            .progress
            .iter()
            .filter(|p| p.state == ProgressState::Done)
            .count();
        (done as f32 / self.total_steps as f32).min(1.0)
    }
}

/// Rows of the Review step.
pub fn review_rows(spec: &ProjectSpec) -> Vec<(&'static str, String)> {
    let mut rows = vec![
        ("Template", spec.template.title().to_owned()),
        ("Location", crate::project::tilde(&spec.location)),
    ];
    if let Some(label) = spec.template.group_label() {
        rows.push((
            if spec.template.is_jvm() {
                "Package"
            } else {
                label
            },
            spec.group.clone(),
        ));
    }
    if spec.template == Template::Empty {
        rows.push((
            "Language",
            spec.language
                .map_or("None chosen".to_owned(), |l| l.display_name().to_owned()),
        ));
    }
    rows.push(("Build system", spec.build_label().to_owned()));
    if spec.template.is_kotlin() {
        rows.push(("JDK / Kotlin", format!("{} / {}", spec.jdk, spec.kotlin)));
    } else if spec.template.is_jvm() {
        rows.push(("JDK", spec.jdk.clone()));
    }
    let mut starter = Vec::new();
    if spec.sample_tests && spec.template.has_tests() {
        starter.push("sample tests");
    }
    if !starter.is_empty() {
        rows.push(("Starter content", starter.join(", ")));
    }
    rows.push((
        "Git",
        if spec.git_init {
            "Initialise repository".into()
        } else {
            "No repository".into()
        },
    ));
    rows
}

// ---- generation -------------------------------------------------------------------

fn snake(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    match s.chars().next() {
        Some(c) if c.is_ascii_digit() => format!("_{s}"),
        _ => s,
    }
}

/// Relative path and contents of every file the template writes.
pub fn generate(spec: &ProjectSpec) -> Vec<(PathBuf, String)> {
    let mut files: Vec<(String, String)> = Vec::new();
    let name = spec.name.trim();
    let mut f = |path: &str, text: String| files.push((path.to_owned(), text));
    let readme = format!(
        "# {name}\n\nCreated with {} from the {} template.\n",
        crate::edition::PRODUCT_NAME,
        spec.template.title()
    );
    let tests = spec.sample_tests;
    match spec.template {
        Template::KotlinConsole => {
            kotlin_project(spec, &mut f);
        }
        Template::JavaApplication => java_project(spec, &mut f),
        Template::PythonPackage => {
            let module = snake(name);
            f(
                "pyproject.toml",
                format!(
                    "[project]\nname = \"{name}\"\nversion = \"0.1.0\"\ndescription = \"\"\nreadme = \"README.md\"\nrequires-python = \">=3.13\"\ndependencies = []\n\n[project.scripts]\n\"{name}\" = \"{module}.__main__:main\"\n\n[build-system]\nrequires = [\"hatchling\"]\nbuild-backend = \"hatchling.build\"\n{}",
                    if tests {
                        "\n[dependency-groups]\ndev = [\"pytest>=8\"]\n"
                    } else {
                        ""
                    }
                ),
            );
            f(".python-version", "3.13\n".into());
            f(
                &format!("src/{module}/__init__.py"),
                "def greeting(name: str) -> str:\n    return f\"Hello, {name}!\"\n".into(),
            );
            f(
                &format!("src/{module}/__main__.py"),
                format!(
                    "from {module} import greeting\n\n\ndef main() -> None:\n    print(greeting(\"{name}\"))\n\n\nif __name__ == \"__main__\":\n    main()\n"
                ),
            );
            if tests {
                f(
                    &format!("tests/test_{module}.py"),
                    format!(
                        "from {module} import greeting\n\n\ndef test_greeting() -> None:\n    assert greeting(\"Ada\") == \"Hello, Ada!\"\n"
                    ),
                );
            }
        }
        Template::TypeScriptWeb => {
            let test_script = if tests {
                ",\n    \"test\": \"vitest run\""
            } else {
                ""
            };
            let test_dep = if tests {
                ",\n    \"vitest\": \"^2.1.8\""
            } else {
                ""
            };
            f(
                "package.json",
                format!(
                    "{{\n  \"name\": \"{name}\",\n  \"private\": true,\n  \"version\": \"0.1.0\",\n  \"type\": \"module\",\n  \"scripts\": {{\n    \"dev\": \"vite\",\n    \"build\": \"tsc && vite build\",\n    \"preview\": \"vite preview\"{test_script}\n  }},\n  \"devDependencies\": {{\n    \"typescript\": \"~5.6.3\",\n    \"vite\": \"^6.0.3\"{test_dep}\n  }}\n}}\n"
                ),
            );
            f(
                "tsconfig.json",
                "{\n  \"compilerOptions\": {\n    \"target\": \"ES2022\",\n    \"module\": \"ESNext\",\n    \"moduleResolution\": \"bundler\",\n    \"lib\": [\"ES2022\", \"DOM\"],\n    \"strict\": true,\n    \"noEmit\": true,\n    \"skipLibCheck\": true\n  },\n  \"include\": [\"src\"]\n}\n".into(),
            );
            f(
                "index.html",
                format!(
                    "<!doctype html>\n<html lang=\"en\">\n  <head>\n    <meta charset=\"UTF-8\" />\n    <meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\" />\n    <title>{name}</title>\n  </head>\n  <body>\n    <div id=\"app\"></div>\n    <script type=\"module\" src=\"/src/main.ts\"></script>\n  </body>\n</html>\n"
                ),
            );
            f(
                "src/greeting.ts",
                "export function greeting(name: string): string {\n  return `Hello, ${name}!`;\n}\n".into(),
            );
            f(
                "src/main.ts",
                format!(
                    "import {{ greeting }} from \"./greeting\";\n\nconst app = document.querySelector<HTMLDivElement>(\"#app\")!;\napp.textContent = greeting(\"{name}\");\n"
                ),
            );
            if tests {
                f(
                    "src/greeting.test.ts",
                    "import { expect, test } from \"vitest\";\nimport { greeting } from \"./greeting\";\n\ntest(\"greets by name\", () => {\n  expect(greeting(\"Ada\")).toBe(\"Hello, Ada!\");\n});\n".into(),
                );
            }
        }
        Template::GoService => {
            f(
                "go.mod",
                format!("module {}\n\ngo 1.23\n", spec.group.trim()),
            );
            f(
                "main.go",
                "package main\n\nimport (\n\t\"fmt\"\n\t\"log\"\n\t\"net/http\"\n)\n\nfunc healthz(w http.ResponseWriter, _ *http.Request) {\n\tfmt.Fprintln(w, \"ok\")\n}\n\nfunc main() {\n\thttp.HandleFunc(\"/healthz\", healthz)\n\tlog.Println(\"listening on :8080\")\n\tlog.Fatal(http.ListenAndServe(\":8080\", nil))\n}\n".into(),
            );
            if tests {
                f(
                    "main_test.go",
                    "package main\n\nimport (\n\t\"net/http/httptest\"\n\t\"testing\"\n)\n\nfunc TestHealthz(t *testing.T) {\n\trec := httptest.NewRecorder()\n\thealthz(rec, httptest.NewRequest(\"GET\", \"/healthz\", nil))\n\tif got := rec.Body.String(); got != \"ok\\n\" {\n\t\tt.Fatalf(\"body = %q\", got)\n\t}\n}\n".into(),
                );
            }
        }
        Template::RustCli => {
            f(
                "Cargo.toml",
                format!(
                    "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\n"
                ),
            );
            let test_mod = if tests {
                "\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn greets_by_name() {\n        assert_eq!(greeting(\"Ada\"), \"Hello, Ada!\");\n    }\n}\n"
            } else {
                ""
            };
            f(
                "src/main.rs",
                format!(
                    "fn greeting(name: &str) -> String {{\n    format!(\"Hello, {{name}}!\")\n}}\n\nfn main() {{\n    println!(\"{{}}\", greeting(\"{name}\"));\n}}\n{test_mod}"
                ),
            );
        }
        Template::CppCmake => {
            let test_part = if tests {
                format!(
                    "\nenable_testing()\nadd_executable({name}_tests tests/greeting_test.cpp)\ntarget_include_directories({name}_tests PRIVATE src)\nadd_test(NAME greeting COMMAND {name}_tests)\n"
                )
            } else {
                String::new()
            };
            f(
                "CMakeLists.txt",
                format!(
                    "cmake_minimum_required(VERSION 3.20)\nproject({name} LANGUAGES CXX)\n\nset(CMAKE_CXX_STANDARD 20)\nset(CMAKE_CXX_STANDARD_REQUIRED ON)\nset(CMAKE_EXPORT_COMPILE_COMMANDS ON)\n\nadd_executable({name} src/main.cpp)\n{test_part}"
                ),
            );
            f(
                "src/greeting.hpp",
                "#pragma once\n#include <string>\n\ninline std::string greeting(const std::string& name) {\n    return \"Hello, \" + name + \"!\";\n}\n".into(),
            );
            f(
                "src/main.cpp",
                format!(
                    "#include <iostream>\n#include \"greeting.hpp\"\n\nint main() {{\n    std::cout << greeting(\"{name}\") << '\\n';\n}}\n"
                ),
            );
            if tests {
                f(
                    "tests/greeting_test.cpp",
                    "#include <cassert>\n#include \"greeting.hpp\"\n\nint main() {\n    assert(greeting(\"Ada\") == \"Hello, Ada!\");\n}\n".into(),
                );
            }
        }
        Template::Starter(_) => {
            if let Some(st) = spec.template.starter() {
                starter_project(st, spec, &mut f);
            }
        }
        Template::Empty => any_language_project(spec, &mut f),
    }
    // A starter's own README wins.
    let own_readme = spec
        .template
        .starter()
        .is_some_and(|s| s.files.iter().any(|(p, _)| *p == "README.md"));
    if !own_readme {
        f("README.md", readme);
    }
    if spec.git_init {
        f(".gitignore", gitignore(spec));
    }
    // Base files every project gets unless its template wrote its own.
    for (path, text) in [
        (".editorconfig", EDITORCONFIG.to_owned()),
        (
            "docs/README.md",
            format!("# {name} docs\n\nNotes and design documents go here.\n"),
        ),
    ] {
        if !files.iter().any(|(p, _)| p == path) {
            files.push((path.to_owned(), text));
        }
    }
    files
        .into_iter()
        .map(|(p, t)| (PathBuf::from(p), t))
        .collect()
}

const EDITORCONFIG: &str = "root = true\n\n[*]\ncharset = utf-8\nend_of_line = lf\ninsert_final_newline = true\ntrim_trailing_whitespace = true\nindent_style = space\nindent_size = 4\n\n[*.{md,yml,yaml,json,html,css,scss,js,jsx,ts,tsx,vue,svelte}]\nindent_size = 2\n\n[{Makefile,*.mk,*.go,go.mod}]\nindent_style = tab\n\n[*.md]\ntrim_trailing_whitespace = false\n";

/// A language of this edition, by its display name (`None` outside it).
pub fn language_named(name: &str) -> Option<crate::language::Language> {
    crate::language::Language::offered().find(|l| l.display_name() == name)
}

/// Any Language layout:
/// `src/main.<ext>` source, `tests/`, `scripts/` (helper scripts),
/// `assets/` (data, images), `build/` output (ignored) and a run
/// configuration when the language has a known one-line run command.
/// README, `docs/` and `.editorconfig` come from [`generate`].
fn any_language_project(spec: &ProjectSpec, f: &mut impl FnMut(&str, String)) {
    use crate::language::Language as L;
    let name = spec.name.trim();
    match spec.language {
        Some(l) if l != L::PlainText => {
            let hello = match l {
                L::Rust => format!("fn main() {{\n    println!(\"Hello from {name}!\");\n}}\n"),
                L::Go => format!(
                    "package main\n\nimport \"fmt\"\n\nfunc main() {{\n\tfmt.Println(\"Hello from {name}!\")\n}}\n"
                ),
                L::Python => format!(
                    "def main() -> None:\n    print(\"Hello from {name}!\")\n\n\nif __name__ == \"__main__\":\n    main()\n"
                ),
                L::JavaScript | L::TypeScript => format!("console.log(\"Hello from {name}!\");\n"),
                L::Shell => format!(
                    "#!/usr/bin/env bash\nset -euo pipefail\n\necho \"Hello from {name}!\"\n"
                ),
                L::C => format!(
                    "#include <stdio.h>\n\nint main(void) {{\n    printf(\"Hello from {name}!\\n\");\n    return 0;\n}}\n"
                ),
                L::Cpp => format!(
                    "#include <iostream>\n\nint main() {{\n    std::cout << \"Hello from {name}!\\n\";\n}}\n"
                ),
                L::Kotlin => format!("fun main() {{\n    println(\"Hello from {name}!\")\n}}\n"),
                _ => match (l.line_comment(), l.block_comment()) {
                    (Some(c), _) => format!("{c} {name}: start here.\n"),
                    (None, Some((a, b))) => format!("{a} {name}: start here. {b}\n"),
                    _ => String::new(),
                },
            };
            f(&format!("src/main.{}", l.primary_extension()), hello);
        }
        _ => f("src/.gitkeep", String::new()),
    }
    f("tests/.gitkeep", String::new());
    f("scripts/.gitkeep", String::new());
    f("assets/.gitkeep", String::new());
    let run = match spec.language {
        Some(L::Python) => Some("python3 src/main.py"),
        Some(L::JavaScript) => Some("node src/main.js"),
        Some(L::Shell) => Some("bash src/main.sh"),
        Some(L::Go) => Some("go run ./src"),
        Some(L::Rust) => {
            Some("sh -c \"mkdir -p build && rustc src/main.rs -o build/main && ./build/main\"")
        }
        Some(L::C) => {
            Some("sh -c \"mkdir -p build && cc src/main.c -o build/main && ./build/main\"")
        }
        Some(L::Cpp) => Some(
            "sh -c \"mkdir -p build && c++ -std=c++20 src/main.cpp -o build/main && ./build/main\"",
        ),
        _ => None,
    };
    if let Some(cmd) = run {
        use crate::run::{RunConfig, RunFile, RunKind};
        let mut c = RunConfig::new(name, RunKind::Shell);
        c.command = cmd.into();
        let file = RunFile {
            selected: c.name.clone(),
            configs: vec![c],
        };
        if let Ok(text) = toml::to_string_pretty(&file) {
            f(".daedalus/run.toml", text);
        }
    }
}

fn gitignore(spec: &ProjectSpec) -> String {
    let body = match spec.template {
        Template::KotlinConsole | Template::JavaApplication => {
            if spec.gradle() {
                ".gradle/\nbuild/\n*.class\n"
            } else {
                "target/\n*.class\n"
            }
        }
        Template::PythonPackage => "__pycache__/\n*.py[cod]\n.venv/\ndist/\n.pytest_cache/\n",
        Template::TypeScriptWeb => "node_modules/\ndist/\n",
        Template::GoService => "/bin/\n*.test\n",
        Template::RustCli => "/target\n",
        Template::CppCmake => "/build/\n",
        Template::Starter(_) => {
            let names = crate::starters::Names::new(spec.name.trim());
            let body = spec
                .template
                .starter()
                .map(|s| names.fill(s.gitignore))
                .unwrap_or_default();
            return format!("{body}.daedalus/workspace/\n.DS_Store\n");
        }
        Template::Empty => "/build/\n",
    };
    format!("{body}.daedalus/workspace/\n.DS_Store\n")
}

/// A starter's files, its sample tests, and its run configurations.
fn starter_project(
    st: &crate::starters::Starter,
    spec: &ProjectSpec,
    f: &mut impl FnMut(&str, String),
) {
    use crate::run::{RunConfig, RunFile, RunKind};
    let names = crate::starters::Names::new(spec.name.trim());
    for (path, text) in st.files {
        f(&names.fill(path), names.fill(text));
    }
    if spec.sample_tests {
        for (path, text) in st.tests {
            f(&names.fill(path), names.fill(text));
        }
    }
    // Without its own run command the IDE detects one (an npm script);
    // a stored file would hide that, so none is written.
    let Some(cmd) = st.run else {
        return;
    };
    let mut c = RunConfig::new(spec.name.trim(), RunKind::Shell);
    c.command = names.fill(cmd);
    let mut configs = vec![c];
    if spec.sample_tests
        && let Some(cmd) = st.test_run
    {
        let mut c = RunConfig::new("tests", RunKind::Shell);
        c.command = names.fill(cmd);
        configs.push(c);
    }
    let file = RunFile {
        selected: configs[0].name.clone(),
        configs,
    };
    if let Ok(text) = toml::to_string_pretty(&file) {
        f(".daedalus/run.toml", text);
    }
}

fn kotlin_project(spec: &ProjectSpec, f: &mut impl FnMut(&str, String)) {
    let name = spec.name.trim();
    let pkg = spec.group.trim();
    let dir = pkg.replace('.', "/");
    f(
        "gradle/libs.versions.toml",
        format!(
            "[versions]\nkotlin = \"{}\"\njdk = \"{}\"\n\n[plugins]\nkotlin-jvm = {{ id = \"org.jetbrains.kotlin.jvm\", version.ref = \"kotlin\" }}\n",
            spec.kotlin, spec.jdk
        ),
    );
    if spec.groovy() {
        f("settings.gradle", format!("rootProject.name = '{name}'\n"));
        f(
            "build.gradle",
            format!(
                "plugins {{\n    alias(libs.plugins.kotlin.jvm)\n    id 'application'\n}}\n\ngroup = '{pkg}'\nversion = '0.1.0'\n\nrepositories {{\n    mavenCentral()\n}}\n\ndependencies {{\n    testImplementation 'org.jetbrains.kotlin:kotlin-test'\n}}\n\nkotlin {{\n    jvmToolchain(libs.versions.jdk.get().toInteger())\n}}\n\napplication {{\n    mainClass = '{pkg}.MainKt'\n}}\n\ntest {{\n    useJUnitPlatform()\n}}\n"
            ),
        );
    } else {
        f(
            "settings.gradle.kts",
            format!("rootProject.name = \"{name}\"\n"),
        );
        f(
            "build.gradle.kts",
            format!(
                "plugins {{\n    alias(libs.plugins.kotlin.jvm)\n    application\n}}\n\ngroup = \"{pkg}\"\nversion = \"0.1.0\"\n\nrepositories {{\n    mavenCentral()\n}}\n\ndependencies {{\n    testImplementation(kotlin(\"test\"))\n}}\n\nkotlin {{\n    jvmToolchain(libs.versions.jdk.get().toInt())\n}}\n\napplication {{\n    mainClass.set(\"{pkg}.MainKt\")\n}}\n\ntasks.test {{\n    useJUnitPlatform()\n}}\n"
            ),
        );
    }
    let src = format!("src/main/kotlin/{dir}");
    let test = format!("src/test/kotlin/{dir}");
    f(
        &format!("{src}/Main.kt"),
        format!(
            "package {pkg}\n\nfun greeting(name: String) = \"Hello, $name!\"\n\nfun main() {{\n    println(greeting(\"{name}\"))\n}}\n"
        ),
    );
    if spec.sample_tests {
        f(
            &format!("{test}/MainTest.kt"),
            format!(
                "package {pkg}\n\nimport kotlin.test.Test\nimport kotlin.test.assertEquals\n\nclass MainTest {{\n    @Test\n    fun greetsByName() {{\n        assertEquals(\"Hello, Ada!\", greeting(\"Ada\"))\n    }}\n}}\n"
            ),
        );
    }
}

fn java_project(spec: &ProjectSpec, f: &mut impl FnMut(&str, String)) {
    let name = spec.name.trim();
    let pkg = spec.group.trim();
    let dir = pkg.replace('.', "/");
    let jdk = &spec.jdk;
    if spec.gradle() {
        f(
            "settings.gradle.kts",
            format!("rootProject.name = \"{name}\"\n"),
        );
        f(
            "build.gradle.kts",
            format!(
                "plugins {{\n    application\n}}\n\ngroup = \"{pkg}\"\nversion = \"0.1.0\"\n\nrepositories {{\n    mavenCentral()\n}}\n\ndependencies {{\n    testImplementation(\"org.junit.jupiter:junit-jupiter:5.11.3\")\n    testRuntimeOnly(\"org.junit.platform:junit-platform-launcher\")\n}}\n\njava {{\n    toolchain {{\n        languageVersion = JavaLanguageVersion.of({jdk})\n    }}\n}}\n\napplication {{\n    mainClass = \"{pkg}.App\"\n}}\n\ntasks.test {{\n    useJUnitPlatform()\n}}\n"
            ),
        );
    } else {
        f(
            "pom.xml",
            format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<project xmlns="http://maven.apache.org/POM/4.0.0"
         xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
         xsi:schemaLocation="http://maven.apache.org/POM/4.0.0 https://maven.apache.org/xsd/maven-4.0.0.xsd">
  <modelVersion>4.0.0</modelVersion>
  <groupId>{pkg}</groupId>
  <artifactId>{name}</artifactId>
  <version>0.1.0</version>
  <packaging>jar</packaging>

  <properties>
    <maven.compiler.release>{jdk}</maven.compiler.release>
    <project.build.sourceEncoding>UTF-8</project.build.sourceEncoding>
    <exec.mainClass>{pkg}.App</exec.mainClass>
  </properties>

  <dependencies>
    <dependency>
      <groupId>org.junit.jupiter</groupId>
      <artifactId>junit-jupiter</artifactId>
      <version>5.11.3</version>
      <scope>test</scope>
    </dependency>
  </dependencies>

  <build>
    <plugins>
      <plugin>
        <groupId>org.apache.maven.plugins</groupId>
        <artifactId>maven-surefire-plugin</artifactId>
        <version>3.5.2</version>
      </plugin>
      <plugin>
        <groupId>org.codehaus.mojo</groupId>
        <artifactId>exec-maven-plugin</artifactId>
        <version>3.5.0</version>
      </plugin>
    </plugins>
  </build>
</project>
"#
            ),
        );
    }
    f(
        &format!("src/main/java/{dir}/App.java"),
        format!(
            "package {pkg};\n\npublic final class App {{\n    static String greeting(String name) {{\n        return \"Hello, \" + name + \"!\";\n    }}\n\n    public static void main(String[] args) {{\n        System.out.println(greeting(\"{name}\"));\n    }}\n}}\n"
        ),
    );
    if spec.sample_tests {
        f(
            &format!("src/test/java/{dir}/AppTest.java"),
            format!(
                "package {pkg};\n\nimport static org.junit.jupiter.api.Assertions.assertEquals;\n\nimport org.junit.jupiter.api.Test;\n\nclass AppTest {{\n    @Test\n    void greetsByName() {{\n        assertEquals(\"Hello, Ada!\", App.greeting(\"Ada\"));\n    }}\n}}\n"
            ),
        );
    }
}

/// Write the project and initialise Git, calling `progress` before each
/// step with its description. Returns the created directory.
pub fn create(spec: &ProjectSpec, mut progress: impl FnMut(&str)) -> Result<PathBuf, String> {
    spec.validate().map_err(|(_, e)| e)?;
    let dir = spec.location.clone();
    progress(&format!("Created {}", crate::project::tilde(&dir)));
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
    let files = generate(spec);
    for (rel, text) in &files {
        progress(&format!("Wrote {}", rel.display()));
        let path = dir.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
        }
        std::fs::write(&path, text).map_err(|e| format!("Cannot write {}: {e}", path.display()))?;
    }
    if spec.git_init {
        progress("Initialised Git repository");
        crate::vcs::init(&dir).map_err(|e| format!("git init failed: {e}"))?;
    }
    Ok(dir)
}

/// Number of [`create`] progress steps for `spec`.
pub fn step_count(spec: &ProjectSpec) -> usize {
    1 + generate(spec).len() + usize::from(spec.git_init)
}

// ---- IntelliJ-style sidebar, preview and remembered choices ----------------

impl Template {
    /// The template the sidebar's "New Project" entry uses for `language`:
    /// the first of that language.
    pub fn primary_for(language: &str) -> Option<Self> {
        if language.is_empty() {
            return None;
        }
        Self::all().into_iter().find(|t| t.language() == language)
    }
}

/// Languages of the "New Project" entry's Language buttons: this edition's
/// languages with a template, in the edition's own order.
pub fn new_project_languages() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = Vec::new();
    for t in Template::all() {
        let l = t.language();
        if !l.is_empty() && !v.contains(&l) && crate::edition::offers_language(l) {
            v.push(l);
        }
    }
    if let Some(e) = crate::edition::current() {
        v.sort_by_key(|l| {
            e.languages
                .iter()
                .position(|x| x == l)
                .unwrap_or(usize::MAX)
        });
    }
    v
}

/// Generators grouped by language, in display order (the sidebar list).
pub fn generator_groups(w: &WizardState) -> Vec<(&'static str, Vec<Template>)> {
    let order = new_project_languages();
    let mut groups: Vec<(&'static str, Vec<Template>)> = Vec::new();
    for t in w.visible_templates() {
        if t == Template::Empty {
            continue;
        }
        match groups.iter_mut().find(|(l, _)| *l == t.language()) {
            Some((_, v)) => v.push(t),
            None => groups.push((t.language(), vec![t])),
        }
    }
    groups.sort_by_key(|(l, _)| order.iter().position(|x| x == l).unwrap_or(usize::MAX));
    groups
}

/// One row of the file tree preview.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeRow {
    pub depth: usize,
    pub name: String,
    pub dir: bool,
}

/// The files `spec` writes as a tree: the project folder, then folders
/// before files at each level, like the Project tool window.
pub fn preview_tree(spec: &ProjectSpec) -> Vec<TreeRow> {
    let mut paths: Vec<Vec<String>> = generate(spec)
        .into_iter()
        .map(|(p, _)| {
            p.components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect()
        })
        .collect();
    paths.sort_by(|a, b| {
        let i = a.iter().zip(b).take_while(|(x, y)| x == y).count();
        let a_dir = i + 1 < a.len();
        let b_dir = i + 1 < b.len();
        b_dir.cmp(&a_dir).then_with(|| {
            a.get(i)
                .map(|s| s.to_lowercase())
                .cmp(&b.get(i).map(|s| s.to_lowercase()))
        })
    });
    let mut rows = vec![TreeRow {
        depth: 0,
        name: spec.name.trim().to_owned(),
        dir: true,
    }];
    let mut prev: &[String] = &[];
    for p in &paths {
        let common = p.iter().zip(prev).take_while(|(x, y)| x == y).count();
        for (d, part) in p.iter().enumerate().skip(common) {
            rows.push(TreeRow {
                depth: d + 1,
                name: part.clone(),
                dir: d + 1 < p.len(),
            });
        }
        prev = p;
    }
    rows
}

const MAX_RECENT_PARENTS: usize = 8;

/// Store the wizard's choices for next time (after a project was created).
pub fn remember(cfg: &mut crate::config::NewProjectConfig, w: &WizardState) {
    if let Some(p) = w.spec.location.parent() {
        cfg.recent_parents.retain(|d| d != p);
        cfg.recent_parents.insert(0, p.to_path_buf());
        cfg.recent_parents.truncate(MAX_RECENT_PARENTS);
    }
    if w.generic {
        cfg.language = w.spec.template.language().to_owned();
    }
    cfg.build = w.spec.build_label().to_owned();
    if w.spec.template.is_jvm() {
        cfg.jdk = w.spec.jdk.clone();
    }
    cfg.open_in_new_window = w.new_window;
}

#[cfg(test)]
mod idea_tests {
    use super::*;

    #[test]
    fn new_project_entry_uses_each_languages_main_template() {
        assert_eq!(
            Template::primary_for("Kotlin"),
            Some(Template::KotlinConsole)
        );
        assert_eq!(
            Template::primary_for("Java"),
            Some(Template::JavaApplication)
        );
        assert_eq!(Template::primary_for(""), None);
        let mut w = WizardState::new(std::env::temp_dir());
        assert!(w.generic);
        w.pick_language("Java");
        w.spec.build = 1; // Gradle (Kotlin DSL)
        w.pick_language("Kotlin");
        assert_eq!(w.spec.template, Template::KotlinConsole);
        assert_eq!(w.spec.build_label(), "Gradle (Kotlin DSL)", "build kept");
        w.select_template(Template::Empty);
        assert!(!w.generic);
        w.select_new_project();
        assert!(w.generic && w.spec.template != Template::Empty);
    }

    #[test]
    fn preview_lists_folders_first_under_the_project() {
        let spec = ProjectSpec::new(Template::RustCli, &std::env::temp_dir().join("np-prev"));
        let rows = preview_tree(&spec);
        assert_eq!(rows[0].depth, 0);
        assert!(rows[0].dir);
        let names: Vec<(usize, &str, bool)> = rows
            .iter()
            .map(|r| (r.depth, r.name.as_str(), r.dir))
            .collect();
        assert!(names.contains(&(1, "src", true)));
        assert!(names.contains(&(2, "main.rs", false)));
        let src = names.iter().position(|r| r.1 == "src").unwrap();
        let cargo = names.iter().position(|r| r.1 == "Cargo.toml").unwrap();
        assert!(src < cargo, "folders before files: {names:?}");
        // Each folder once.
        assert_eq!(names.iter().filter(|r| r.1 == "src").count(), 1);
    }

    #[test]
    fn choices_are_remembered() {
        // Shared code, exercised with every language.
        let _langs = crate::edition::all_languages();
        let root = std::env::temp_dir().join(format!("np-prefs-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let mut w = WizardState::new(root.clone());
        w.pick_language("Java");
        w.spec.build = 1;
        w.spec.jdk = "17".into();
        w.new_window = true;
        let mut cfg = crate::config::NewProjectConfig::default();
        remember(&mut cfg, &w);
        remember(&mut cfg, &w);
        assert_eq!(cfg.recent_parents, vec![root.clone()], "no duplicates");
        let again = WizardState::with_prefs(std::env::temp_dir(), &cfg);
        assert_eq!(again.parent, root);
        assert_eq!(again.spec.template, Template::JavaApplication);
        assert_eq!(again.spec.build_label(), "Gradle (Kotlin DSL)");
        assert_eq!(again.spec.jdk, "17");
        assert!(again.new_window);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn starters_never_write_a_file_twice() {
        for t in Template::all() {
            let mut spec = ProjectSpec::new(t, &std::env::temp_dir().join("np-dup"));
            spec.sample_tests = true;
            let mut paths: Vec<PathBuf> = generate(&spec).into_iter().map(|(p, _)| p).collect();
            let n = paths.len();
            paths.sort();
            paths.dedup();
            assert_eq!(paths.len(), n, "{}", t.title());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("daedalus-np-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn paths(spec: &ProjectSpec) -> Vec<String> {
        generate(spec)
            .into_iter()
            .map(|(p, _)| p.display().to_string())
            .collect()
    }

    #[test]
    fn kotlin_template_files() {
        let parent = tmp("kotlin");
        let mut s = ProjectSpec::new(Template::KotlinConsole, &parent);
        assert_eq!(s.name, "untitled");
        assert_eq!(s.group, "dev.daedalus.untitled");
        s.set_name("thread-core".into());
        assert_eq!(
            s.location,
            parent.join("thread-core"),
            "location follows the name"
        );
        assert_eq!(
            s.group, "dev.daedalus.threadcore",
            "untouched group follows"
        );
        s.group = "dev.daedalus.thread".into();
        s.sample_tests = true;
        assert_eq!(
            paths(&s),
            [
                "gradle/libs.versions.toml",
                "settings.gradle.kts",
                "build.gradle.kts",
                "src/main/kotlin/dev/daedalus/thread/Main.kt",
                "src/test/kotlin/dev/daedalus/thread/MainTest.kt",
                "README.md",
                ".gitignore",
                ".editorconfig",
                "docs/README.md",
            ]
        );
        let files = generate(&s);
        assert!(
            files[2]
                .1
                .contains("mainClass.set(\"dev.daedalus.thread.MainKt\")")
        );
        assert!(files[0].1.contains("jdk = \"21\""));
        assert!(files[3].1.starts_with("package dev.daedalus.thread\n"));
        assert_eq!(
            s.main_file(),
            Some(PathBuf::from("src/main/kotlin/dev/daedalus/thread/Main.kt"))
        );
        s.build = 1;
        assert!(paths(&s).contains(&"settings.gradle".to_string()));
        let _ = std::fs::remove_dir_all(parent);
    }

    #[test]
    fn every_template_generates_detectable_projects() {
        // Shared code, exercised with every language.
        let _langs = crate::edition::all_languages();
        let parent = tmp("all");
        for t in Template::all() {
            let mut s = ProjectSpec::new(t, &parent);
            s.sample_tests = true;
            s.git_init = false;
            let dir = create(&s, |_| {}).unwrap();
            assert!(dir.join("README.md").is_file(), "{t:?}");
            let build = crate::structure::BuildSystem::detect(&dir);
            let model = crate::structure::inspect(&dir);
            if let Some(st) = t.starter() {
                let main = s.main_file().unwrap();
                assert!(dir.join(&main).is_file(), "{t:?}: {}", main.display());
                let configs = match crate::run::load(&dir).unwrap() {
                    Some(f) => f.configs,
                    None => crate::run::detect(&dir),
                };
                assert!(!configs.is_empty(), "{} has a run configuration", st.title);
                let again = ProjectSpec::new(t, &parent);
                assert_ne!(again.name, s.name, "unique names");
                continue;
            }
            match t {
                Template::Empty => assert_eq!(build, crate::structure::BuildSystem::None),
                Template::CppCmake => assert_eq!(model.name, s.name),
                _ => {
                    assert_ne!(build, crate::structure::BuildSystem::None, "{t:?}");
                    assert!(
                        !crate::run::detect(&dir).is_empty(),
                        "{t:?} has a run configuration"
                    );
                }
            }
            if t == Template::JavaApplication {
                assert_eq!(model.language_level, "21");
            }
            let again = ProjectSpec::new(t, &parent);
            assert_ne!(again.name, s.name, "unique names");
        }
        let _ = std::fs::remove_dir_all(parent);
    }

    /// Creates every starter and runs its run and test configurations
    /// where the toolchain is installed (npm ones: install and build).
    /// `cargo test -p daedalus-core -- --ignored starters_run --nocapture`
    #[test]
    #[ignore]
    fn starters_run_for_real() {
        use std::process::Stdio;
        let parent = tmp("run");
        let run = |dir: &Path, line: &str| -> Result<String, String> {
            let words = crate::run::split_args(line)?;
            let Some(prog) = crate::lsp::locate_exe(&words[0]) else {
                return Err(format!("skip: no {}", words[0]));
            };
            let out = crate::lsp::tool_command(prog)
                .args(&words[1..])
                .current_dir(dir)
                .stdin(Stdio::null())
                .output()
                .map_err(|e| e.to_string())?;
            let text = String::from_utf8_lossy(&out.stdout).into_owned()
                + &String::from_utf8_lossy(&out.stderr);
            if out.status.code() == Some(127) {
                Err(format!("skip: {}", text.trim()))
            } else if out.status.success() {
                Ok(text)
            } else {
                Err(format!(
                    "{line} failed: {}",
                    text.lines().rev().take(6).collect::<Vec<_>>().join(" | ")
                ))
            }
        };
        let (mut ok, mut skipped, mut failed) = (Vec::new(), Vec::new(), Vec::new());
        for t in Template::all()
            .into_iter()
            .filter(|t| t.starter().is_some())
        {
            let st = t.starter().unwrap();
            let mut spec = ProjectSpec::new(t, &parent);
            spec.sample_tests = true;
            spec.git_init = false;
            let dir = create(&spec, |_| {}).unwrap();
            let mut lines: Vec<(String, bool)> = match crate::run::load(&dir).unwrap() {
                Some(f) => f
                    .configs
                    .iter()
                    .enumerate()
                    .map(|(i, c)| (c.command.clone(), i == 0))
                    .collect(),
                None => {
                    let pkg = std::fs::read_to_string(dir.join("package.json")).unwrap();
                    let mut v = vec![(
                        "npm install --no-fund --no-audit --loglevel=error".to_owned(),
                        false,
                    )];
                    if pkg.contains("\"build\"") {
                        v.push(("npm run build".to_owned(), false));
                    } else {
                        v.push(("npm start".to_owned(), true));
                    }
                    if pkg.contains("\"test\"") {
                        v.push(("npm test".to_owned(), false));
                    }
                    v
                }
            };
            // A web server runs until stopped; check its files instead.
            lines.retain(|(l, _)| !l.contains("http.server"));
            let mut result = Ok(());
            for (line, is_run) in &lines {
                match run(&dir, line) {
                    Ok(out) => {
                        if *is_run && st.language != "LaTeX" && !out.contains("Hello, ") {
                            result = Err(format!("{line}: no greeting in {out:?}"));
                            break;
                        }
                    }
                    Err(e) if e.starts_with("skip") => {
                        result = Err(e);
                        break;
                    }
                    Err(e) => {
                        result = Err(e);
                        break;
                    }
                }
            }
            match result {
                Ok(()) if lines.is_empty() => skipped.push(format!("{}: nothing to run", st.title)),
                Ok(()) => ok.push(format!(
                    "{} ({})",
                    st.title,
                    lines
                        .iter()
                        .map(|l| l.0.as_str())
                        .collect::<Vec<_>>()
                        .join("; ")
                )),
                Err(e) if e.starts_with("skip") => skipped.push(format!("{}: {e}", st.title)),
                Err(e) => failed.push(format!("{}: {e}", st.title)),
            }
        }
        eprintln!("ran:\n  {}", ok.join("\n  "));
        eprintln!("skipped:\n  {}", skipped.join("\n  "));
        eprintln!("failed:\n  {}", failed.join("\n  "));
        let _ = std::fs::remove_dir_all(parent);
        assert!(failed.is_empty(), "{failed:#?}");
    }

    #[test]
    fn validation() {
        // Shared code, exercised with every language.
        let _langs = crate::edition::all_languages();
        let parent = tmp("valid");
        let mut s = ProjectSpec::new(Template::JavaApplication, &parent);
        assert_eq!(s.validate(), Ok(()));
        s.name = " ".into();
        assert_eq!(s.validate().unwrap_err().0, Field::Name);
        s.name = "-x".into();
        assert_eq!(s.validate().unwrap_err().0, Field::Name);
        s.name = "ok".into();
        s.group = "dev..x".into();
        assert_eq!(s.validate().unwrap_err().0, Field::Group);
        s.group = "dev.x1".into();
        s.location = "relative/ok".into();
        assert_eq!(s.validate().unwrap_err().0, Field::Location);
        std::fs::create_dir_all(parent.join("full")).unwrap();
        std::fs::write(parent.join("full/a"), "").unwrap();
        s.location = parent.join("full");
        assert_eq!(s.validate().unwrap_err().0, Field::Location);
        std::fs::create_dir_all(parent.join("empty")).unwrap();
        s.location = parent.join("empty");
        assert_eq!(s.validate(), Ok(()), "an empty folder is fine");
        let _ = std::fs::remove_dir_all(parent);
    }

    #[test]
    #[cfg_attr(edition_build, ignore = "tests the all-languages build")]
    fn wizard_filters_and_keeps_typed_name() {
        let parent = tmp("wiz");
        let mut w = WizardState::new(parent.clone());
        assert_eq!(w.visible_templates().len(), Template::all().len());
        assert!(Template::all().len() > 35);
        w.language = Some("Zig");
        assert_eq!(w.visible_templates().len(), 2, "Zig Program and Empty");
        assert_eq!(w.visible_templates()[0].title(), "Zig Program");
        w.language = Some("Kotlin");
        let starter = |title: &str| {
            Template::Starter(
                crate::starters::STARTERS
                    .iter()
                    .position(|st| st.title == title)
                    .unwrap() as u8,
            )
        };
        assert_eq!(
            w.visible_templates(),
            [
                Template::KotlinConsole,
                starter("Ktor Server"),
                starter("Kotlin Spring Boot"),
                starter("Kotlin Library"),
                Template::Empty
            ]
        );
        w.language = None;
        w.filter = "rust cli".into();
        assert_eq!(w.visible_templates(), [Template::RustCli]);
        w.select_template(Template::RustCli);
        assert_eq!(w.spec.name, "untitled", "default name follows the template");
        w.spec.set_name("thread".into());
        w.select_template(Template::GoService);
        assert_eq!(w.spec.name, "thread", "typed name kept");
        assert_eq!(w.spec.group, "example.com/thread");
        assert_eq!(w.spec.location, parent.join("thread"));
        assert!(
            review_rows(&w.spec)
                .iter()
                .any(|(k, v)| *k == "Module path" && v == "example.com/thread")
        );
        let _ = std::fs::remove_dir_all(parent);
    }

    #[test]
    fn create_reports_steps_and_inits_git() {
        // Shared code, exercised with every language.
        let _langs = crate::edition::all_languages();
        let parent = tmp("git");
        let s = ProjectSpec::new(Template::RustCli, &parent);
        let mut steps = Vec::new();
        let dir = create(&s, |t| steps.push(t.to_owned())).unwrap();
        assert_eq!(steps.len(), step_count(&s));
        assert!(steps[1].starts_with("Wrote Cargo.toml"));
        if crate::lsp::which("git").is_some() {
            assert!(dir.join(".git").is_dir());
        }
        assert!(create(&s, |_| {}).is_err(), "refuses a non-empty folder");
        let _ = std::fs::remove_dir_all(parent);
    }

    #[test]
    #[cfg_attr(edition_build, ignore = "tests the all-languages build")]
    fn any_language_and_base_files() {
        let parent = tmp("anylang");
        let mut w = WizardState::new(parent.clone());
        w.select_template(Template::Empty);
        // Every known language gets a project: src/main.<ext>, tests/, docs/.
        for l in crate::language::Language::every() {
            if l == crate::language::Language::PlainText {
                continue;
            }
            w.set_language(Some(l.display_name()));
            assert_eq!(w.spec.language, Some(l), "{}", l.display_name());
            let paths: Vec<String> = generate(&w.spec)
                .into_iter()
                .map(|(p, _)| p.display().to_string())
                .collect();
            let main = format!("src/main.{}", l.primary_extension());
            for want in [
                main.as_str(),
                "tests/.gitkeep",
                "scripts/.gitkeep",
                "assets/.gitkeep",
                "docs/README.md",
                ".editorconfig",
                "README.md",
            ] {
                assert!(
                    paths.iter().any(|p| p == want),
                    "{}: {want}",
                    l.display_name()
                );
            }
        }
        w.set_language(Some("Python"));
        let dir = create(&w.spec, |_| {}).unwrap();
        assert!(
            std::fs::read_to_string(dir.join("src/main.py"))
                .unwrap()
                .contains("print(")
        );
        let run = crate::run::load(&dir).unwrap().expect("run.toml");
        assert_eq!(run.configs[0].command, "python3 src/main.py");
        // Commands with && must go through a shell: run configs are split
        // into words and started directly.
        for lang in ["Rust", "C", "C++"] {
            w.set_language(Some(lang));
            let file = generate(&w.spec)
                .into_iter()
                .find(|(p, _)| p == Path::new(".daedalus/run.toml"))
                .unwrap_or_else(|| panic!("{lang}: run.toml"));
            let f: crate::run::RunFile = toml::from_str(&file.1).unwrap();
            let cmd = &f.configs[0].command;
            assert!(cmd.starts_with("sh -c \""), "{lang}: {cmd}");
        }
        // Templates keep their own files and also get the base files, once.
        for t in Template::all() {
            let spec = ProjectSpec::new(t, &parent);
            let paths: Vec<PathBuf> = generate(&spec).into_iter().map(|(p, _)| p).collect();
            for want in [".editorconfig", "docs/README.md"] {
                let n = paths.iter().filter(|p| *p == Path::new(want)).count();
                assert_eq!(n, 1, "{t:?}: {want}");
            }
        }
        // The search box finds templates by language name.
        w.set_language(None);
        w.filter = "zig".into();
        assert!(
            w.visible_templates()
                .iter()
                .any(|t| t.title() == "Zig Program")
        );
        let _ = std::fs::remove_dir_all(parent);
    }
}
