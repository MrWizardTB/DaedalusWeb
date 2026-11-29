# daedalusIDEA — Project Index

Read this first. It is the short map; open source files only for the task at hand.
Refresh: `scripts/refresh-index` (rebuilds the code graph, no LLM). Obsidian vault: `docs/` ([[Architecture]], [[Dependencies]], [[UI structure]]).
Deeper lookups: `graphify query "<question>"`, `graphify explain "<Symbol>"`,
`graphify path "<A>" "<B>"`. Full graph: `graphify-out/GRAPH_REPORT.md`.

## Crates (dependency direction)

```
daedalus-app  ──►  daedalus-ui  ──►  daedalus-core
   (eframe shell,      (egui windows,      (state, commands, buffer,
    LSP/DAP/process     editor view,        languages, servers, vcs,
    I/O, effects)       widgets, icons)     templates — no UI)
```
- core has no egui dependency; ui renders `AppState` and pushes `Command`s; app executes effects.

## Hub types (most connected — changes here ripple everywhere)
| Symbol | Where | Role |
|---|---|---|
| (uncommitted) | Editions phase 2: per-edition accent icons with badges (`make-icons.py --editions`), `EDITION=` in all packaging scripts (desktop/plist templates, Inno AppId per edition), `scripts/build-editions`, 16×3 CI matrix; old env-var `scripts/editions` removed. See [[Editions]] | scripts, packaging, .github, ui assets |
| fe20b7a | Editions phase 1: `packaging/editions.tsv` + core `build.rs` → `daedalus_core::edition`; `edition-<slug>` features (≤1, none = all-languages build); per-edition dirs, child env (`lsp::tool_command`/`tool_env`), `.daedalus/<slug>/` project files, language/tool-window filters; `tests/edition_isolation.rs` | core (new module, config, servers, lsp, run, bookmarks, debug, profiler), ui, app |
| (uncommitted) | Run Current File: assembly (`.s` via cc, `.asm` via nasm) and C# (`dotnet run`); `cpp` edition is now C-family (C, C++, C#, assembly; one run config each); LICENSE-MIT/APACHE added | run.rs, scripts/editions, repo root |
| `Command` | core/command.rs | every user action; UI → bus → `AppState::apply` |
| `AppState` | core/state.rs | single source of truth; `apply` returns effects for app |
| `CommandBus` | core/command.rs | queue between UI and state |
| `Language` | core/language.rs | built-ins + `Extra(u8)` → `more_languages::EXTRA` |
| `TextBuffer` | core/buffer.rs | ropey-backed text, edits, undo |
| `WindowId` | core/command.rs | every tool window; must be in menu + have shortcut |
| `Icon`, `ui_font()`, `text()` | ui/icons.rs, ui/theme.rs | shared rendering |

## Heaviest cross-crate links
- ui/main_window, actions, editor_view, debugger, settings → core::command / core::state
- ui/version_control → core::vcs (git2) · ui/search_everywhere → core::search
- ui/plugins → core::plugins · ui/new_project → core::new_project (+ starters)
- app/debug_adapter → core::dap · app/language_server → core::lsp + core::servers

## External dependencies (approved list — ask before adding any other)
eframe, egui, ropey, tree-sitter (+ grammars: bash c cpp css go html java javascript json
kotlin-ng md python rust toml-ng typescript), lsp-types, git2, portable-pty, rusqlite,
serde, serde_json, toml, resvg (*approval still pending*).

## Invariants / gotchas
- Security: never execute or load code from the opened project without an explicit user action (Run, Debug, terminal). Servers start on file open, so they must come from PATH, toolchains or the IDE folder only (test `never_runs_servers_from_the_project`).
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
