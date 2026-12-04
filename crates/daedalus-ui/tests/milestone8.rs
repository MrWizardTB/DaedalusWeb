//! Headless checks for milestone 8 windows: Structure, Database, Gradle,
//! Profiler, Debugger and Plugins.

#![allow(dead_code)]

use std::path::PathBuf;

use daedalus_core::{AppState, Command, CommandBus, WindowId};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, pos2, vec2};

struct Harness {
    ctx: egui::Context,
    state: AppState,
    texts: Vec<(Rect, String)>,
}

impl Harness {
    fn new(state: AppState) -> Self {
        let ctx = egui::Context::default();
        daedalus_ui::theme::install(&ctx);
        let mut h = Self {
            ctx,
            state,
            texts: Vec::new(),
        };
        h.settle();
        h
    }

    fn frame(&mut self, events: Vec<Event>) {
        let mut bus = CommandBus::new();
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1440.0, 900.0))),
            events,
            ..Default::default()
        };
        let mut out = self
            .ctx
            .run_ui(input, |ui| daedalus_ui::show(ui, &self.state, &mut bus));
        out.textures_delta.clear();
        self.texts = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.rect.translate(t.pos.to_vec2()),
                    t.galley.text().to_owned(),
                )),
                _ => None,
            })
            .collect();
        let cmds: Vec<Command> = bus.drain().collect();
        for c in cmds {
            // Run the repository read inline; other effects are not needed.
            for fx in self.state.apply(c) {
                run_effect(&mut self.state, fx);
            }
        }
    }

    fn settle(&mut self) {
        for _ in 0..4 {
            self.frame(vec![]);
        }
    }

    fn exact(&self, s: &str) -> bool {
        self.texts.iter().any(|(_, t)| t == s)
    }

    fn has(&self, s: &str) -> bool {
        self.texts.iter().any(|(_, t)| t.contains(s))
    }

    /// Last match: menus and modals paint above the panels.
    fn find(&self, s: &str) -> Pos2 {
        self.texts
            .iter()
            .rev()
            .find(|(_, t)| t == s)
            .unwrap_or_else(|| {
                panic!(
                    "no text {s:?} on screen: {:?}",
                    self.texts.iter().map(|t| &t.1).collect::<Vec<_>>()
                )
            })
            .0
            .center()
    }

    fn click_with(&mut self, label: &str, button: PointerButton) {
        let p = self.find(label);
        self.frame(vec![Event::PointerMoved(p)]);
        let ev = |pressed| Event::PointerButton {
            pos: p,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![ev(true)]);
        self.frame(vec![ev(false)]);
        self.settle();
    }

    fn click(&mut self, label: &str) {
        self.click_with(label, PointerButton::Primary);
    }

    fn key(&mut self, key: Key) {
        let ev = |pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![ev(true), ev(false)]);
        self.settle();
    }
}

/// Run the background jobs these windows start, inline.
fn run_effect(state: &mut AppState, fx: Command) {
    let next = match fx {
        Command::VcsRefresh(root) => {
            let snap = daedalus_core::vcs::snapshot(&root, 100);
            state.apply(Command::VcsLoaded(Box::new(snap)))
        }
        Command::DbLoad(target) => {
            let schema = Box::new(daedalus_core::database::schema(&target));
            state.apply(Command::DbLoaded { target, schema })
        }
        Command::DbRun { target, sql } => {
            let result = Box::new(daedalus_core::database::run(&target, &sql));
            state.apply(Command::DbRan { target, result })
        }
        // A fixed machine: gdb installed, everything else missing.
        Command::ScanPlugins => {
            use daedalus_core::plugins::{Detected, Probe, catalog};
            let found = catalog()
                .iter()
                .map(|p| {
                    let d = match (p.id, p.probe) {
                        (_, Probe::Bundled) => Detected::Bundled,
                        ("dap-gdb", _) => Detected::Found {
                            path: "/usr/bin/gdb".into(),
                            version: "GNU gdb (Ubuntu 15.1) 15.1".into(),
                        },
                        _ => Detected::Missing,
                    };
                    (p.id.to_owned(), d)
                })
                .collect();
            state.apply(Command::PluginsScanned(found))
        }
        _ => Vec::new(),
    };
    for c in next {
        run_effect(state, c);
    }
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("daedalus-ui-m8-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

const SOLVER: &str = "class ThreadSolver(val width: Int, val height: Int) {\n    private val cells: Array<BooleanArray> = arrayOf()\n    fun carve(seed: Long): Maze {\n        return Maze()\n    }\n    fun solve(from: Cell, to: Cell): List<Cell> = emptyList()\n}\ndata class Cell(val x: Int, val y: Int)\n";

#[test]
fn structure_lists_members_and_jumps() {
    let dir = tmp("structure");
    std::fs::write(dir.join("settings.gradle.kts"), "").unwrap();
    std::fs::write(dir.join("ThreadSolver.kt"), SOLVER).unwrap();
    let mut state = AppState::default();
    state.apply(Command::OpenProject(dir.clone()));
    let root = state.project.root.clone().unwrap();
    state.apply(Command::OpenFile(root.join("ThreadSolver.kt")));
    state.apply(Command::ShowWindow(WindowId::Structure));
    let mut h = Harness::new(state);
    if !daedalus_core::edition::allows(daedalus_core::Language::Kotlin) {
        assert!(!h.has("7 members · 2 classes"), "no Kotlin outline here");
        return;
    }
    for s in [
        "Structure",
        "ThreadSolver.kt",
        "Filter members",
        "ThreadSolver",
        "width: Int",
        "cells: Array<BooleanArray>",
        "carve(seed: Long): Maze",
        "solve(from: Cell, to: Cell): List<Cell>",
        "data class",
        "7 members · 2 classes",
    ] {
        assert!(h.has(s), "{s:?} missing: {:?}", h.texts);
    }
    h.click("carve(seed: Long): Maze");
    assert_eq!(
        h.state.active_tab().unwrap().buffer.cursor_line_col().line,
        2
    );
    h.state.apply(Command::StructureView(
        daedalus_core::StructureViewAction::SetFilter("ce".into()),
    ));
    h.settle();
    assert!(h.exact("cells: Array<BooleanArray>") && !h.exact("carve(seed: Long): Maze"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn database_shows_tables_and_runs_sql() {
    // Not mounted in every edition.
    if !WindowId::Database.in_edition() {
        return;
    }
    let dir = tmp("db");
    std::fs::create_dir_all(dir.join("data")).unwrap();
    let db = dir.join("data/maze.sqlite");
    std::fs::write(&db, "").unwrap();
    daedalus_core::database::sqlite_run(
        &db,
        "create table mazes (id integer primary key, width int, height int, seed int);
         create table runs (id integer primary key, seed int, steps int, duration text);
         insert into runs (seed, steps, duration) values (42, 187, '1.4 s'), (7, 164, '1.1 s'), (3, 99, '0.5 s');",
    )
    .unwrap();
    let mut state = AppState::default();
    state.apply(Command::OpenProject(dir.clone()));
    let mut h = Harness::new(state);
    for fx in h.state.apply(Command::ShowWindow(WindowId::Database)) {
        run_effect(&mut h.state, fx);
    }
    h.settle();
    for s in [
        "Database",
        "maze.sqlite ▾",
        "● Connected",
        "▶ Run",
        "↻ Refresh",
        "Tables",
        "mazes",
        "runs",
        "3 rows",
    ] {
        assert!(h.has(s), "{s:?} missing: {:?}", h.texts);
    }
    h.click("mazes");
    assert!(h.has("width") && h.has("seed"), "columns of mazes");
    h.state.apply(Command::Db(daedalus_core::DbAction::SetSql(
        "SELECT id, seed, steps, duration FROM runs WHERE steps > 100 ORDER BY steps DESC;".into(),
    )));
    h.click("▶ Run");
    for s in [
        "id", "seed", "steps", "duration", "187", "164", "1.4 s", "2 rows",
    ] {
        assert!(h.has(s), "{s:?} missing in results: {:?}", h.texts);
    }
    assert!(!h.exact("99"));
    let _ = std::fs::remove_dir_all(dir);
}

#[cfg(unix)]
#[test]
fn gradle_lists_tasks_and_runs_one() {
    // Not mounted in every edition.
    if !WindowId::Gradle.in_edition() {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let dir = tmp("gradle");
    std::fs::create_dir_all(dir.join("gradle/wrapper")).unwrap();
    std::fs::write(
        dir.join("settings.gradle.kts"),
        "rootProject.name = \"labyrinth-core\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("build.gradle.kts"),
        "plugins {\n    kotlin(\"jvm\") version \"2.0.21\"\n    application\n}\nkotlin { jvmToolchain(21) }\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("gradle/wrapper/gradle-wrapper.properties"),
        "distributionUrl=https\\://services.gradle.org/distributions/gradle-8.10-bin.zip\n",
    )
    .unwrap();
    // A stand-in wrapper: prints a task list for `tasks`.
    let gradlew = dir.join("gradlew");
    std::fs::write(
        &gradlew,
        "#!/bin/sh\nif [ \"$1\" = tasks ]; then printf 'Build tasks\\n-----------\\nbuild - Assembles and tests this project.\\nclean - Deletes the build directory.\\n\\nVerification tasks\\n------------------\\ntest - Runs the test suite.\\n'; fi\n",
    )
    .unwrap();
    std::fs::set_permissions(&gradlew, std::fs::Permissions::from_mode(0o755)).unwrap();

    let mut state = AppState::default();
    state.apply(Command::OpenProject(dir.clone()));
    let mut h = Harness::new(state);
    for fx in h.state.apply(Command::ShowWindow(WindowId::Gradle)) {
        if let Command::GradleLoadTasks(l) = fx {
            let out = std::process::Command::new(&l.program)
                .args(&l.args)
                .current_dir(&l.cwd)
                .output()
                .unwrap();
            h.state
                .apply(Command::GradleTasksLoaded(Ok(String::from_utf8_lossy(
                    &out.stdout,
                )
                .into_owned())));
        }
    }
    h.settle();
    for s in [
        "Gradle",
        "labyrinth-core",
        "Build",
        "Verification",
        "Dependencies",
        "Plugins",
        "Not run yet",
        "Gradle 8.10 · JDK 21",
    ] {
        assert!(h.has(s), "{s:?} missing: {:?}", h.texts);
    }
    h.click("Build");
    assert!(h.has("build") && h.has("Assembles and tests this project."));

    // Run `build`: it goes through the Run pipeline with the wrapper.
    let fx = h
        .state
        .apply(Command::Gradle(daedalus_core::GradleAction::Run(
            "build".into(),
        )));
    let Some(Command::StartRun(l)) = fx.iter().find(|c| matches!(c, Command::StartRun(_))) else {
        panic!("{fx:?}");
    };
    assert!(l.program.ends_with("gradlew"), "{}", l.program);
    assert!(l.args.iter().any(|a| a == "build"));
    h.state.apply(Command::RunOutput(vec![(
        daedalus_core::run::OutputStream::Stdout,
        "BUILD SUCCESSFUL in 1s".into(),
    )]));
    h.settle();
    assert!(
        h.has("BUILD SUCCESSFUL in 1s") && h.has("Daemon: busy"),
        "{:?}",
        h.texts
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn profiler_shows_cpu_methods_hot_spot_and_heap() {
    use daedalus_core::profiler::{ProfileMode, ProfileState, Sample, Tick};
    let mut state = AppState::default();
    // Not running: Record is refused with a hint.
    state.apply(Command::Profiler(daedalus_core::ProfilerAction::Start));
    assert!(state.status.error && state.status.activity.contains("Start the program first"));
    state.profile = ProfileState {
        recording: true,
        target: "MazeApp".into(),
        ..Default::default()
    };
    let solve = |top: &str| {
        vec![
            top.to_owned(),
            "ThreadSolver.solve".into(),
            "MainKt.main".into(),
        ]
    };
    for i in 0..20 {
        state.apply(Command::ProfilerTick(Box::new(Tick {
            mode: Some(ProfileMode::Jvm),
            sample: Some(Sample {
                t: i as f32 * 0.6,
                cpu: 60.0 + i as f32,
                rss_mb: 180.0,
            }),
            stacks: vec![solve(if i % 2 == 0 {
                "ArrayDeque.removeFirst"
            } else {
                "ThreadSolver.neighbours"
            })],
            heap: Some((142.0, 420.0)),
            ..Default::default()
        })));
    }
    state.apply(Command::ShowWindow(WindowId::Profiler));
    let h = Harness::new(state);
    for s in [
        "Profiler",
        "MazeApp · CPU · methods",
        "● Recording 11.4 s",
        "■ Stop",
        "Snapshot",
        "CPU usage · last 12 s",
        "Method",
        "Self",
        "Total",
        "ArrayDeque.removeFirst",
        "ThreadSolver.solve",
        "50%",
        "100%",
        "Hot spot",
        "142 MB of 420 MB",
    ] {
        assert!(h.has(s), "{s:?} missing: {:?}", h.texts);
    }
    assert!(h.has("spends most time in"));
}

#[test]
fn plugins_lists_detects_installs_and_disables() {
    let mut state = AppState::default();
    state.welcome = false;
    let total = daedalus_core::plugins::catalog().len();
    let mut h = Harness::new(state);
    // Tools › Plugins… is bound to Ctrl+Alt+Shift+P (dispatched by the app).
    let cmd = daedalus_ui::actions::keymap()
        .into_iter()
        .find(|(k, _)| {
            k.logical_key == Key::P && k.modifiers.alt && k.modifiers.shift && k.modifiers.command
        })
        .map(|(_, c)| c)
        .expect("Plugins shortcut");
    for fx in h.state.apply(cmd) {
        run_effect(&mut h.state, fx);
    }
    h.settle();
    assert_eq!(h.state.dialog, Some(WindowId::Plugins));
    for s in [
        "Plugins",
        &format!("All ({total})"),
        "Missing (",
        "Languages",
        "Built in",
    ] {
        assert!(h.has(s), "{s:?} missing: {:?}", h.texts);
    }
    // Empty categories are hidden: Debugging shows only where a debugger fits.
    let debuggers = daedalus_core::plugins::catalog()
        .iter()
        .any(|p| p.category == daedalus_core::plugins::PluginCategory::Debugging);
    assert_eq!(h.has("Debugging"), debuggers);
    // Only this edition's servers and debuggers are listed.
    for (row, lang) in [
        ("Rust (rust-analyzer)", daedalus_core::Language::Rust),
        ("HTML Language Server", daedalus_core::Language::Html),
        ("C & C++ (clangd)", daedalus_core::Language::Cpp),
    ] {
        assert_eq!(h.has(row), daedalus_core::edition::allows(lang), "{row}");
    }
    // The IDE never installs servers itself: a missing one shows the
    // command for the user to run.
    assert!(!h.has("Install sets it up") && !h.has("Installing"));
    assert!(h.has("Daedalus never downloads language servers"));

    if debuggers {
        h.click("Debugging");
        assert!(!h.has("Rust (rust-analyzer)"));
    }
    use daedalus_core::Language::{C, Cpp, Go, Rust};
    if !daedalus_core::edition::allows_any(&[C, Cpp, Go, Rust]) {
        // gdb and lldb debug native code only; editions without it lack them.
        assert!(!h.exact("GDB Debugger") && !h.exact("LLDB Debugger"));
        return;
    }
    assert!(h.exact("GDB Debugger"));
    assert!(h.has("GNU gdb (Ubuntu 15.1) 15.1 · /usr/bin/gdb"));
    assert!(h.exact("Installed"));

    // Disable gdb: persisted, and Debug refuses to use it.
    h.click("Disable");
    assert!(!h.state.config.plugins.is_enabled("dap-gdb"));
    assert!(h.exact("Enable") && h.exact("Disabled"));
    h.click("Enable");
    assert!(h.state.config.plugins.is_enabled("dap-gdb"));

    // Missing tab + search.
    h.click(&format!(
        "Missing ({})",
        h.state
            .plugins
            .count(daedalus_core::plugins::PluginTab::Missing)
    ));
    assert!(!h.exact("GDB Debugger"));
    assert!(h.exact("LLDB Debugger"));

    // Install types the command into a new Terminal tab and closes the dialog.
    let before = h.state.terminals.sessions.len();
    let p = h.find("LLDB Debugger");
    let install = h
        .texts
        .iter()
        .filter(|(r, t)| t == "Install" && (r.center().y - p.y).abs() < 40.0)
        .map(|(r, _)| r.center())
        .next()
        .expect("Install button on the LLDB row");
    h.frame(vec![Event::PointerMoved(install)]);
    let click = |pressed| Event::PointerButton {
        pos: install,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    h.frame(vec![click(true)]);
    h.frame(vec![click(false)]);
    h.settle();
    assert_eq!(h.state.dialog, None);
    assert_eq!(h.state.terminals.sessions.len(), before + 1);
    assert_eq!(h.state.layout.bottom, Some(WindowId::Terminal));
    assert!(h.state.status.activity.contains("sudo apt install lldb"));
}

#[test]
fn plugin_install_is_typed_for_the_user_and_disabled_server_is_skipped() {
    use daedalus_core::PluginAction;
    let mut state = AppState::default();
    state.welcome = false;
    if !daedalus_core::edition::allows(daedalus_core::Language::Go) {
        // Another edition's server is never installed.
        let fx = state.apply(Command::Plugin(PluginAction::Install("lsp-go".into())));
        assert!(fx.is_empty() && !state.servers.contains_key(&daedalus_core::Language::Go));
        return;
    }
    // The IDE downloads nothing: Install types the command into a new
    // Terminal tab for the user to run, and starts no install of its own.
    let before = state.terminals.sessions.len();
    let fx = state.apply(Command::Plugin(PluginAction::Install("lsp-go".into())));
    assert_eq!(state.terminals.sessions.len(), before + 1);
    assert!(
        fx.iter().any(|c| matches!(
            c,
            Command::TerminalInput { bytes, .. }
                if bytes.starts_with(b"go install golang.org/x/tools/gopls")
        )),
        "{fx:?}"
    );
    assert!(!state.servers.contains_key(&daedalus_core::Language::Go));

    // Copy steps for a plugin without a one-line installer (Java's only).
    state.apply(Command::Plugin(PluginAction::CopyInstall(
        "lsp-java".into(),
    )));
    assert_eq!(
        state
            .clipboard_out
            .as_deref()
            .unwrap_or("")
            .contains("JDT LS"),
        daedalus_core::edition::allows(daedalus_core::Language::Java)
    );

    // A disabled language server is not started when a project opens.
    let root = tmp("plugins-proj");
    std::fs::write(root.join("main.go"), "package main\nfunc main() {}\n").unwrap();
    std::fs::write(root.join("go.mod"), "module x\n").unwrap();
    state.apply(Command::Plugin(PluginAction::Toggle("lsp-go".into())));
    assert!(!state.config.plugins.is_enabled("lsp-go"));
    let fx = state.apply(Command::OpenProject(root.clone()));
    assert!(
        !fx.iter().any(|c| matches!(
            c,
            Command::StartLanguageServer {
                language: daedalus_core::Language::Go,
                ..
            }
        )),
        "{fx:?}"
    );
    let fx = state.apply(Command::Plugin(PluginAction::Toggle("lsp-go".into())));
    assert!(
        fx.iter().any(|c| matches!(
            c,
            Command::StartLanguageServer {
                language: daedalus_core::Language::Go,
                ..
            }
        )),
        "re-enabling starts it: {fx:?}"
    );
}

#[test]
fn maven_window_shows_pom_and_runs_a_phase() {
    // Not mounted in every edition.
    if !WindowId::Maven.in_edition() {
        return;
    }
    let dir = tmp("maven");
    std::fs::write(
        dir.join("pom.xml"),
        "<project><groupId>dev.daedalus</groupId><artifactId>labyrinth</artifactId>\
         <version>0.3.0</version><properties><maven.compiler.release>21</maven.compiler.release>\
         </properties><dependencies><dependency><groupId>org.junit.jupiter</groupId>\
         <artifactId>junit-jupiter</artifactId><version>5.10.2</version><scope>test</scope>\
         </dependency></dependencies></project>",
    )
    .unwrap();
    let mut state = AppState::default();
    state.apply(Command::OpenProject(dir.clone()));
    // Reachable from View › Tool Windows with Ctrl+Alt+M.
    let (_, cmd) = daedalus_ui::actions::keymap()
        .into_iter()
        .find(|(k, _)| k.logical_key == Key::M && k.modifiers.alt && k.modifiers.command)
        .expect("Maven shortcut");
    assert_eq!(cmd, Command::ShowWindow(WindowId::Maven));
    state.apply(cmd);
    let mut h = Harness::new(state);
    for s in [
        "Maven",
        "labyrinth",
        "dev.daedalus:labyrinth:0.3.0",
        "Lifecycle",
        "clean",
        "package",
        "install",
        "Dependencies",
        "Plugins",
        "mvn · Java 21",
        "Not run yet",
    ] {
        assert!(h.has(s), "{s:?} missing: {:?}", h.texts);
    }
    h.click("Dependencies");
    assert!(h.has("org.junit.jupiter:junit-jupiter:5.10.2 (test)"));
    // Double-click a phase: it runs through the Run pipeline.
    let p = h.find("package");
    // egui counts double-clicks globally: let the click on Dependencies
    // age past the double-click delay first.
    for _ in 0..30 {
        h.frame(vec![]);
    }
    h.frame(vec![Event::PointerMoved(p)]);
    for pressed in [true, false, true, false] {
        h.frame(vec![Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }]);
    }
    h.settle();
    assert_eq!(h.state.run.config_name, "mvn package");
    assert_eq!(h.state.maven.selected.as_deref(), Some("package"));
    assert!(h.has("$ mvn -B package"), "{:?}", h.texts);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn web_file_has_no_install_bar_and_comments() {
    use daedalus_core::Language;
    use daedalus_core::state::ServerPhase;
    let root = tmp("web");
    std::fs::write(root.join("index.html"), "<body>\n  <p>maze</p>\n</body>\n").unwrap();
    let mut state = AppState::default();
    state.welcome = false;
    state.apply(Command::OpenProject(root.clone()));
    let fx = state.apply(Command::OpenFile(root.join("index.html")));
    if !daedalus_core::edition::allows(daedalus_core::Language::Html) {
        assert!(
            !fx.iter()
                .any(|c| matches!(c, Command::StartLanguageServer { .. }))
        );
        let _ = std::fs::remove_dir_all(root);
        return;
    }
    assert!(
        fx.iter().any(|c| matches!(
            c,
            Command::StartLanguageServer {
                language: Language::Html,
                ..
            }
        )),
        "{fx:?}"
    );
    // The app found no server.
    state.apply(Command::ServerState {
        language: Language::Html,
        name: String::new(),
        phase: ServerPhase::Missing(daedalus_core::lsp::install_hint(Language::Html)),
    });
    // No install bar: Daedalus Basic covers the language, and the IDE
    // never offers to download a server.
    let mut h = Harness::new(state);
    h.settle();
    assert!(!h.has("no language server") && !h.has("Installing"));

    // Ctrl+/ comments the caret's line the HTML way.
    let line_comment = daedalus_ui::actions::keymap()
        .into_iter()
        .find(|(k, _)| k.logical_key == Key::Slash && !k.modifiers.shift)
        .map(|(_, c)| c)
        .expect("Ctrl+/");
    h.state
        .apply(Command::Edit(daedalus_core::EditorAction::Down {
            extend: false,
        }));
    h.state.apply(line_comment.clone());
    let text = |h: &Harness| h.state.active_tab().unwrap().buffer.rope().to_string();
    assert_eq!(text(&h), "<body>\n  <!-- <p>maze</p> -->\n</body>\n");
    h.state.apply(line_comment);
    assert_eq!(text(&h), "<body>\n  <p>maze</p>\n</body>\n");
    let _ = std::fs::remove_dir_all(root);
}
