# Daedalus — Project Index

Read this first. It is the short map; open source files only for the task at hand.
Refresh: `scripts/refresh-index` (rebuilds the code graph, no LLM). Obsidian vault: `docs/` ([[Architecture]], [[Dependencies]], [[UI structure]]).
Deeper lookups: `graphify query "<question>"`, `graphify explain "<Symbol>"`,
`graphify path "<A>" "<B>"`. Full graph: `graphify-out/GRAPH_REPORT.md`.

## Crates (dependency direction)

```
daedalus-app ──► daedalus-ui ──► daedalus-core ──► daedalus-services ──► daedalus-lang
 (eframe shell,   (egui windows,   (AppState,         (LSP client +        (edition, Language,
  runs effects:    widgets, icons;  Command, all       daedalus-ls, DAP,    TextBuffer, syntax,
  processes, LSP,  renders state,   reducers; the      git, run, terminal,  outline, index,
  DAP, files)      pushes commands) UI's only API)     database, config,    file/project
                                                       new project)         templates)
```
- Lower crates never depend on higher ones (Cargo enforces it); `daedalus-core`
  re-exports every lang/services module under its old path (`daedalus_core::lsp`).
- `daedalus-ui` depends on `daedalus-core` only and never touches files, processes
  or the network; no egui below the UI. Checked by `daedalus-core/tests/architecture.rs`.
- Unit tests in services/core that need every language call
  `crate::edition::all_languages()` (a guard); lang's own tests start that way.

## Hub types (most connected — changes here ripple everywhere)
| Symbol | Where | Role |
|---|---|---|
| (uncommitted) | Editions phase 2: per-edition accent icons with badges (`make-icons.py --editions`), `EDITION=` in all packaging scripts (desktop/plist templates, Inno AppId per edition), `scripts/build-editions`, 16×3 CI matrix; old env-var `scripts/editions` removed. See [[Editions]] | scripts, packaging, .github, ui assets |
| fe20b7a | Editions phase 1: `packaging/editions.tsv` + core `build.rs` → `daedalus_core::edition`; `edition-<slug>` features (≤1, none = all-languages build); per-edition dirs, child env (`lsp::tool_command`/`tool_env`), `.daedalus/<slug>/` project files, language/tool-window filters; `tests/edition_isolation.rs` | core (new module, config, servers, lsp, run, bookmarks, debug, profiler), ui, app |
| (uncommitted) | Run Current File: assembly (`.s` via cc, `.asm` via nasm) and C# (`dotnet run`); `cpp` edition is now C-family (C, C++, C#, assembly; one run config each); LICENSE-MIT/APACHE added | run.rs, scripts/editions, repo root |
| `Command` | core/command.rs | every user action; UI → bus → `AppState::apply` |
| `AppState` | core/state.rs | single source of truth; `apply` returns effects for app |
| `CommandBus` | core/command.rs | queue between UI and state |
| `Language` | lang/language.rs | built-ins + `Extra(u8)` → `more_languages::EXTRA` |
| `TextBuffer` | lang/buffer.rs | ropey-backed text, edits, undo |
| `WindowId` | core/command.rs | every tool window; must be in menu + have shortcut |
| `Icon`, `ui_font()`, `text()` | ui/icons.rs, ui/theme.rs | shared rendering |

## Heaviest cross-crate links
- ui/main_window, actions, editor_view, debugger, settings → core::command / core::state
- ui/version_control → core (vcs from services, git2) · ui/search_everywhere → core::search
- ui/plugins → core::plugins · ui/new_project → core::new_project (+ starters)
- app/debug_adapter → services::dap · app/language_server → services::lsp (both via core re-exports)

## External dependencies (approved list — ask before adding any other)
eframe, egui, ropey, tree-sitter (+ grammars: bash c cpp css go html java javascript json
kotlin-ng md python rust toml-ng typescript), lsp-types, git2, portable-pty, rusqlite,
serde, serde_json, toml, resvg (*approval still pending*).

## Invariants / gotchas
- Security: never execute or load code from the opened project without an explicit user action (Run, Debug, terminal). Servers start on file open, so they must be the bundled `daedalus-ls` or come from PATH/toolchains only; the IDE never downloads servers (test `never_runs_servers_from_the_project`).
- Run configs are split into words, not run by a shell: use `sh -c "…"` for `&&`/pipes.
- Editions: user folders come from `edition::Dirs`, child processes from `lsp::tool_command` (never `Command::new` directly), project files from `edition::project_file` — or isolation breaks (test `edition_isolation`). At most one `edition-*` feature; `--all-features` does not build.
- An effect returned from `AppState::apply` must have a handler in `app.rs::effect()`;
  unhandled ones now report "Internal error: nothing handles …" (bug fixed in 6f0a8bf).
- Build only via `scripts/cargo-safe …`; never two builds at once.
- Commit identity `daedalus <daedalus@localhost>`; never the user's email.
- Placeholder data must be clearly marked.
- Acceptance: release build with no warnings, clippy `-D warnings` clean, layout OK at
  1440×900 and 1280 px, every window in menu + shortcut (test `every_window_is_in_the_menu`),
  10k-line scroll < 16 ms (test `editor_perf`, release only).

## Critical changes (newest first)
| Commit | Change | Impact |
|---|---|---|
| v3.1.0 | **v3.1.0** Language server: Find Usages (`InsightAction::FindUsages`, Alt+F7, `WindowId::Usages` bottom window), Rename Symbol (`InsightAction::RenameSymbol`, Shift+F6 in the editor, dialog; open tabs via `TextBuffer::replace_ranges`, other files via the `WriteFileEdits` effect → app `file_edits.rs`), highlights of the name at the caret (`InsightKind::Highlight`, `AppState::highlights`); `lsp.rs` gains `Span`/`Usage`/`FileEdit` and references/documentHighlight/rename requests; `daedalus-ls` adds signatureHelp, documentHighlight and workspace/symbol (`ls_nav::call_at`, `param_ranges`); smart Daedalus Basic: scope-aware usages/rename/highlights (`ls_nav::local_scope`, `code_occurrences` skip strings, comments, `obj.field`), completion from project declarations and members, doc comments on hover; automatic read-only servers (`server_registry::AUTOMATIC`, before the bundled server); Find Usages Alt+Shift+7 on Linux (`actions::find_usages_key`, physical key in the editor); edition count from editions.tsv; `DaedalusIDEs/scripts/make-edition` | services lsp.rs, ls_server.rs; lang ls_nav.rs, buffer.rs; core command.rs, insight_state.rs, state.rs; app app.rs, language_server.rs, file_edits.rs; ui usages.rs, editor_view.rs, actions.rs, main_window.rs |
| v3.0.1 | **v3.0.1** UI polish: `theme::accent()` / `theme::on_accent()` replace the `ACCENT` constant in drawing (light themes darken the edition accent to 3:1, text on accent fills picks ink or white); New Project step 1 is a template card grid with search and Language filter (`WizardAction::SetLanguage`), sidebar removed; Welcome: product name and summary wrap, light-theme wash over the hero, solid recent-projects card, wrapped tip text | ui theme.rs, widgets.rs, new_project.rs, welcome.rs, every window (`theme::ACCENT` → `theme::accent()`); test milestone6 |
| v3.0.0 | **v3.0.0** Themes, fonts, keymap, dev tools: colour tokens are runtime functions (`theme::text()` …, `theme::Palette`, 5 built-ins + user TOML themes in `<config>/themes/` via new `services/themes.rs`; `theme::set_palette`, live preview from the Settings draft); fonts from `<config>/fonts/` or system folders (`themes::read_font`, `theme::install_fonts`); Editor › Line spacing, Show whitespace, Save files automatically (`AutoSave`); editable Keymap (`KeymapConfig.overrides`, `actions::{set_overrides, parse_chord, format_chord, action_id}`, recording guard). New `services/dev_tools.rs` (formatters, linters, test runners per language) → Plugins categories Formatters/Linters/Testing; Code › Reformat File (Ctrl+Alt+L, stdin→stdout, one undo, version-checked), Code › Lint Project, Run › Test Project. New commands: ScanAppearance/AppearanceScanned, SaveThemeFile/ThemeFileSaved, SetKeybinding, ResetKeymap, AutoSave, ReformatFile/RunFormatter/Formatted, LintProject, TestProject. `SettingKind::Picker` | ui theme.rs (+ every window: token rename via `../scripts/v3-theme-tokens.sh`), actions.rs, settings.rs, plugins.rs, editor_view.rs; services themes.rs, dev_tools.rs, config.rs, settings.rs; core command.rs, state.rs, plugins.rs; app.rs |
| (uncommitted) | v2.4.0 Settings + Plugins: Editor › Font size (`EditorConfig.font_size`, runtime `theme::editor_font_size/editor_line_height` replace the editor-view consts), On Save trim trailing whitespace / ensure final newline (`TextBuffer::tidy_for_save`, one undo step, caret line kept, never in Markdown); per-page "Reset page to defaults" + ● modified markers (`Config::is_default`); new Settings › Build › Toolchains page (`SettingsPage::Toolchains`, `StructureAction::EnsureSdks`). Plugins: Missing build tools / rust-analyzer get one-click toolchain Install (`plugins::toolchain_for`), servers whose install needs Go/Node/Python show "Install X first" (`plugins::prerequisite`); plugins rescan after an install; footer shows install progress | lang buffer.rs; services config.rs, settings.rs, toolchains.rs; core plugins.rs, state.rs, command.rs; ui theme.rs, editor_view.rs, settings.rs, plugins.rs, project_structure.rs |
| (uncommitted) | Toolchain installer: Project Structure › SDKs › Install downloads official toolchains (rustup+rust-analyzer, Go, Node LTS, uv+Python, Temurin 25 JDK, Gradle; per edition via `toolchains::for_edition`) into the edition vault `toolchains/` (`bin/`, `sdk/<tool>`, `cargo`/`rustup`, `jdk`), only on an explicit click, via system `curl`/`tar`/`unzip` with SHA-256 checked against the publisher (no new dependency). Linux/macOS only; C#, C/C++, PHP have no recipe yet. New `services/toolchains.rs`; `Command::InstallToolchain{tool,shell_path}` effect + `ToolchainProgress/ToolchainInstalled`; `StructureAction::Install/SetShellPath`; `StructureUi.installing/install_log/install_result/shell_path`. `lsp::tool_path` and `edition::current_child_env` are now refreshable (`lsp::refresh_tool_path`) so installs are found without restart; `edition::VAULT_HOMES` is pub. Opt-in shell PATH writes a marked `# >>> daedalus toolchains (<slug>) >>>` block to ~/.profile (~/.zprofile on macOS) | services toolchains.rs, lsp.rs, lib.rs; lang edition.rs; core command.rs, state.rs, lib.rs; app.rs; ui project_structure.rs |
| (uncommitted) | Lexical highlighting for languages without a grammar in the build (Ruby, Lua, Luau, Fennel, YAML, XML, C#, F#, Swift, Dart, Groovy, SQL, Dockerfile, Terraform; generic fallback for the rest): new `lang::lexical::Lexer`, `EditorTab.lexer` (rescanned from the first edited line in `sync_syntax`), no new dependency. Title bar drops the project/run pills that do not fit; status bar lays out its right side first and cuts left texts with … | lang/lexical, core/state, ui/editor_view, ui/main_window, ui/widgets |
| (uncommitted) | New edition **php** (Daedalus PHP, repo DaedalusPHP): PHP+SQL+web languages, `database` window. New dep `tree-sitter-php` 0.25 (`grammar-php`, only PHP edition + all-grammars); PHP is an `Extra` language with a grammar (`syntax::is_php`, own config slot, HTML injection of `text` nodes; outline kinds). New `SQL` extra language (+ DevOps). New `services/mysql.rs`: MySQL/MariaDB via the `mysql`/`mariadb` CLI (batch stdin, ROW_COUNT markers, MYSQL_PWD env, option-like fields refused), `.env` / `DATABASE_URL` detection. Hub change: `database::DbTarget {Sqlite, MySql}` replaces `PathBuf` in `DbAction::Select`, `Command::DbLoad/DbLoaded/DbRun/DbRan` (`target`), `DatabaseState.targets`; `Schema.version`; `Config.database.mysql` (no passwords). PHP generators (Web App + MySQL, Slim, Library) and PHP/SQL file templates | lang Cargo.toml, syntax.rs, outline.rs, ls_nav.rs, intellisense.rs, more_languages.rs, starters.rs, file_templates.rs, editions.tsv; services mysql.rs, database.rs, config.rs; core command.rs, db_ui.rs, state.rs; app.rs; ui tools/database.rs, milestone8.rs |
| (uncommitted) | **v2.0.0 brand** (branch `v2`): labyrinth-D mark drawn with the VectorCraft CLI (`DaedalusIDEs/scripts/brand/make-brand.py`), kit in `brand/`, edition icons in `packaging/icons/` (+ `EDITION` marker: packaging uses them for the repo's own edition), window icon (`with_icon`), `Icon::Logo` redrawn, welcome screen draws `ui/assets/brand/hero.png` dimmed (decoded by `resvg::tiny_skia`, no new dependency), accents in `editions.tsv` retuned to each edition image. |
| (uncommitted) | Strict language isolation: `edition::allows(Language)` is the one gate (detection → plain text, grammars, LSP candidates/installs, debug adapters, Run Current File, run kinds, New File/Project, Plugins catalog); "Show all languages" removed; tree-sitter grammars optional per edition (`grammar-*` features). Fixes: save flush + symlink, case-only rename overwrite, terminal CSI overflow, LSP length cap, `git clone --`, private per-user run dir, SQL ident quoting, per-tab editor caches, VCS job panic | core/edition.rs, language.rs, plugins.rs, lsp.rs, run.rs, syntax.rs, debug_state.rs, file_ops.rs, new_project.rs, state.rs, terminal.rs, vcs.rs, db_ui.rs, isolation_tests.rs, core+app Cargo.toml, ui editor_view/structure/icons/run_configurations, ui tests |
| (uncommitted) | Crate split: `daedalus-core` → `daedalus-lang` (edition, language, buffer, syntax, outline, index, project, intellisense, servers hints, templates, file_ops, ls_nav; owns build.rs, grammars, `queries/`) + `daedalus-services` (lsp, server_registry, ls_server, dap, vcs, run, terminal, database, structure, new_project, config, settings, welcome) + `daedalus-core` (state, command, reducers; re-exports both). Moves: `ColumnUnit`→buffer, `ServerCandidate`→servers, `which`→lsp, `read_git_branch`→vcs, `ConsoleKind/Line`→run, `PluginsConfig`→config, `edition::has_tool_window`→`WindowId::in_edition`, folder listing → `project::subfolders`. Test override `edition::all_languages()` guard. New `tests/architecture.rs`. |
| (uncommitted) | Native servers, purge, gates: removed every server download/installer (`servers.rs` is install hints only; `InstallServer`/`ServerInstalled`/`InstallLanguageServer`/`DismissInstall`, `ServerPhase::Installing`, install banner gone); `daedalus-ls` is the default server (`server_registry::ordered` puts it first; PATH servers only when picked) and gains definition, hover, references, rename, syntax-error diagnostics via new `ls_nav` (workspace scan: no symlinks, depth/count/size caps). Purged Maze Solver template, Labyrinth settings/config (`LabyrinthConfig`, `MazeEngine`, `SettingsPage::Labyrinth`, `StructurePage::Labyrinth`), `placeholder.rs`/`AppState::placeholder`/`DAEDALUS_SAMPLE`; Re-run on save moved to `config.build.rerun_on_save`. Folders renamed `daedalusIDEA-<slug>` → `daedalus-<slug>` with one-time move (`Dirs::adopt`, `LEGACY_DIR`); packaging names `daedalus-<slug>`. Security: regular files only + bounded read on open, `file_templates::clean_extension`, new-window path check. Deps: rusqlite 0.32 → 0.41 (SQLite CVE); crates `publish = false`. Gates: `scripts/check` (fmt, clippy -D warnings, tests, cargo-deny via `deny.toml`, cargo-audit via `.cargo/audit.toml`); `../scripts/check-all --gates`. |
| (uncommitted) | New Project wizard in IntelliJ IDEA style (3 steps kept): sidebar New Project (Language buttons → `Template::primary_for`) / Empty Project / Generators by language (`new_project::generator_groups`), file tree preview (`preview_tree`), IDEA form (Build system buttons, Advanced Settings, recent locations, Open in this/new window). New `config.new_project` (`NewProjectConfig`, remembered via `new_project::remember`), `WizardAction::{SelectNewProject, PickLanguage, SetEmptyLanguage, ToggleAdvanced, SetNewWindow}`, effect `Command::OpenInNewWindow` (app spawns `current_exe`). 21 generator starters (Spring Boot, JavaFX, Ktor, Groovy, Express, TS lib, ASP.NET, C++ lib, Axum, Rust lib, FastAPI, Flask, Sinatra, LÖVE, Gin, Cobra, Flutter, SwiftUI, Compose stack, Terraform, Ansible), edition-gated by language; a starter's own README.md replaces the default one. |
| (uncommitted) | LSP registry + bundled server + File and Code Templates: `server_registry` (langserver.org names/links, order = edition list → `daedalus-ls`, user choice first via `config.lsp.preferred`); new bin `daedalus-ls` (`daedalus-app/src/bin`, logic in `core::ls_server`: outline symbols, folding, keyword/word completion, TODO hints; edition-gated); `file_templates` (JetBrains-style `${VAR}` + `#if/#else/#end`, built-ins per edition, user copies in `config.file_templates`); new commands `SetPreferredServer`, `SaveFileTemplate`, `RemoveFileTemplate`, `NewFromTemplate`; Settings pages Language Servers and Editor › File and Code Templates; New › From Template. |
| (uncommitted) | Editions cut to 10: C + Assembly merged into `cpp` (Daedalus C/C++ & Assembly), Ruby + Lua into `scripting` (Daedalus Scripting); Embedded and Functional archived. Title bar shows only the logo (edition name on hover); edition-aware UI tests | packaging/editions.tsv, app+core Cargo.toml features, core/edition.rs, core/tests/edition_isolation.rs, ui/main_window.rs, ui/theme.rs, ui tests |
| (uncommitted) | Editions phase 3: `rusqlite` optional behind core feature `database` (daedalus-app default; `edition-devops` enables it). Edition builds use `--no-default-features`, so only DevOps + all-languages link SQLite; build.rs warns otherwise. App starts maximized (fixes black strip at 150% scale) | core/Cargo.toml, core/database.rs, core/edition.rs, core/build.rs, app/Cargo.toml, app/main.rs, scripts, docs/Editions.md |
| (uncommitted) | Packaging: `dist` profile, scripts/package-{linux,macos,windows.ps1}, packaging/ (icons, .desktop, Info.plist, Inno Setup), GitHub Actions release workflow; Windows release builds hide the console. See [[Packaging]] | Cargo.toml, app/main.rs, scripts, packaging, .github |
| (uncommitted) | SECURITY: servers + TypeScript lib never loaded from the project; downloads https-only. New `Command::RunCurrentFile` (Ctrl+Shift+F10, `run::file_launch`, ~45 extensions + #!) | core/lsp, core/servers, core/run, core/command, core/state, ui/actions |
| (uncommitted) | Editor breadcrumbs, indent guides, bracket matching; `Member.end_line` + `outline::enclosing`; `TextBuffer::bracket_pair`; Run console empty state; Welcome distinct initials + shortcut hints | core/outline, core/buffer, core/welcome, ui/editor_view, ui/main_window, ui/welcome |
| (uncommitted) | ui/windows grouped into shell/editor/project/tools/build/vcs (re-exported, paths unchanged); run-wait thread no longer loops forever on wait errors; vault = docs/ | ui/windows, app/processes, scripts/refresh-index |
| (uncommitted) | Any Language template (src/tests/docs/scripts/assets, run.toml for 7 langs); .editorconfig + docs/ for every project; Language filter lists every known language | core/new_project, state, ui/new_project |
| 6f0a8bf | Tree OpenNode opens file directly; unhandled effects reported | core/state, app/app |
| 24260ff | 31 project starters + New File for every language | core/starters, new_project, file_ops |
| 8b3e1c1 | ~66 server-only languages (langserver.org) | core/more_languages, lsp, servers, plugins |
| 7b48483 | Toolchains found outside desktop PATH | app process spawning |
| 1309210, cd9241f | One-click language servers, server-driven IntelliSense | core/servers, intellisense |
| b53aa53 | Debugger over DAP (gdb -i=dap) | core/dap, app/debug_adapter |
| 81706f9, c5f59b6 | Git window/diff, clone, init via git2 | core/vcs |
| 0175855 | LSP diagnostics (rust-analyzer) | app/language_server |
| 2e9f596 | Real file tree, editing, tree-sitter highlighting | core/buffer, syntax |
| 67daab0 | Workspace skeleton | all |

## Open items
- Acceptance re-check done 2026-11-28: editor_perf (10k lines <16 ms) and milestone6 (1440/1280 px layout) pass in release.
- Approval pending: tree-sitter grammars for the server-only languages; `resvg`.
- Placeholder: Java/Kotlin/Node debug adapters.
- 21 starters untested (toolchains missing; Zig download blocked). LaTeX template checked with pdflatex; latexmk missing.
