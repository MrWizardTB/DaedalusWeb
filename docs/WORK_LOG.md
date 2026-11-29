# daedalusIDEA — Work Log

Everything built so far: what each milestone added, how it was checked,
the problems found along the way, and what is still left to do.

- **Project:** a desktop IDE in Rust (eframe/egui 0.37), styled after the dark *daedalusIDEA* design artboards.
- **State:** all 8 milestones are done, and every stub except Java/Node debugging is finished.
- **Checks:** the release build has no warnings, `cargo clippy --all-targets -- -D warnings` is clean and every test passes.

---

## 1. How the code is organised

| Crate | Role |
|---|---|
| `crates/daedalus-core` | No UI code. Holds the project model, the editor text buffer, the command bus and `AppState`, plus the code for LSP, git, the debugger, the profiler, the database and Gradle. |
| `crates/daedalus-ui` | The egui windows (one file per window in `src/windows/`), the theme, the icons and the menu/shortcut table. |
| `crates/daedalus-app` | The `daedalus` program itself. It connects everything to eframe, handles shortcuts and runs the slow work: processes, terminals, language servers, git jobs, the debugger and the profiler sampler. |

**How a frame works:**
- Windows only draw. They never change `AppState` directly.
- Every user action (a menu item, a shortcut, a button, Search Everywhere) becomes a `Command` on the `CommandBus`.
- `AppState::apply(cmd)` updates the state. It returns the slow jobs ("effects") for the app to run.
- The app runs those jobs on background threads. Their results come back as more `Command`s.

---

## 2. Milestones

### Milestone 1: skeleton, theme, main window (`67daab0`)
- The three-crate workspace, the dark theme (colours and fonts taken from the artboards) and the bundled Inter and JetBrains Mono fonts.
- The main window: menu bar, toolbar, left/bottom/right tool-window strips, editor area and status bar.

### Milestone 2: files, editing, highlighting (`2e9f596`)
- A real project tree read from disk. Files open, edit and save.
- The text buffer uses `ropey`, with undo and redo.
- Syntax highlighting with tree-sitter.

### Milestone 3: Search Everywhere and Settings (`5c8db27`)
- Search Everywhere (Ctrl+Shift+A) finds files, symbols and actions.
- The Settings dialog. Settings are saved in `config.toml` in the user's config folder.

### Milestone 4: Terminal and Run (`633eb1b`)
- A real terminal running in a PTY (`portable-pty`), with several tabs and colour support.
- The Run panel shows program output as it arrives, plus the exit code and run time. Stop and Rerun work.

### Milestone 5: Problems and language servers (`0175855`)
- An LSP client (`lsp-types` + `serde_json`). The first server was rust-analyzer.
- The Problems window lists errors and warnings for the current file or the whole project.

### Milestone 6: Welcome, New Project, Run Configurations, Project Structure (`bad4b58`)
- The Welcome screen with recent projects.
- The New Project wizard creates real Cargo, Gradle, Maven, Go, npm, uv and plain projects.
- The Run/Debug Configurations dialog.
- The Project Structure dialog: modules, libraries and the SDKs found on PATH.

### More languages (`8aab777`)
- Highlighting for 13 languages: Rust, Kotlin, Java, Python, TypeScript, JavaScript, Go, C, C++, Shell, JSON, TOML and Markdown.
- One language server per language. The IDE looks for it on PATH and in toolchain folders, and shows an install hint if it is missing.
- File outlines for Java, JavaScript, Go, C and C++.

### Project tree actions (`0ea1232`, `5a2d551`)
- New File / New Directory (and typed entries such as a Kotlin class), Rename, Delete, Cut / Copy / Paste, Copy Path and Open In.
- The tree reloads by itself when files change on disk.

### Milestone 7: version control (`81706f9`, `9c41b0d`, `c5f59b6`)
- The Git tool window (Alt+9): the log of all branches, changed files and a commit form (Amend, Sign off, pre-commit hook).
- The Diff window (Ctrl+D) compares the current file with HEAD.
- Status, log and commit use libgit2. Pull, Push, Fetch and Clone use the `git` command, so your own credentials and SSH keys are used.
- Clone from VCS, and `git init`.
- Bookmarks: F11 toggles one, Ctrl+Shift+0-9 sets a numbered one and Ctrl+0-9 jumps to it. They are saved in `.daedalus/bookmarks.toml`.

### IntelliSense (`761f9f8`)
- Completion pops up while you type, or with Ctrl+Space.
- Hover shows documentation. Ctrl+P shows parameter info. Ctrl+B or Ctrl+click goes to the declaration.
- With a language server the answers come from the server. Without one, they come from keywords, the project's symbol index and words in the file.

### Milestone 8: tool windows
| Part | Window | What it does |
|---|---|---|
| 1 (`8ad1f08`) | Structure (Alt+7) | Lists the members of the current file. Click one to jump to it. |
| 2 (`20d84ef`) | Database (Ctrl+Alt+D) | Opens SQLite files: tables, columns, a SQL editor and a result grid. |
| 3 (`d9c97be`) | Gradle (Ctrl+Alt+G) | Shows the project's tasks, dependencies and plugins. Double-click a task to run it. |
| 4 (`bb185ed`) | Profiler (Alt+8) | Samples CPU, memory and threads of the running program from `/proc`. For JVM programs it also takes thread dumps and heap figures with `jcmd`. |
| 5 (`b53aa53`) | Debugger (Alt+5, Shift+F9) | Uses the Debug Adapter Protocol with gdb (`gdb -i=dap`), lldb-dap or debugpy. Supports breakpoints, stepping (F7/F8/Shift+F8), resume (F9), the call stack, variables and watches. |
| 6 (`97eb921`) | Plugins (Ctrl+Alt+Shift+P) | Lists every integration and whether it is installed. Install, Copy and Enable/Disable are described below. |

**Icon pack (`3222d99`):**
- The pack is copied into `crates/daedalus-ui/assets/icons`.
- The `ui/` icons appear in toolbars and tool windows, tinted to match the theme.
- The `languages/` badges appear in the project tree, editor tabs and the Plugins window.

**Plugins window details (`97eb921`):**
- A background scan looks for each tool and shows its path and version.
- **Install** types the install command into a new Terminal tab. It does not press Enter: you check the command and run it yourself.
- **Copy** puts the install command on the clipboard.
- Language servers and debuggers can be switched off. The choice is saved in `config.toml`, a disabled server is never started and debugging won't use a disabled debugger.
- With this window done, every window in the IDE has a real implementation, so the placeholder module was deleted.

### After milestone 8: finishing the stubs (`c221614` and the Maven commit)
- **Git window:** the **Stash** tab (stash with a message and optionally untracked files; Apply / Pop / Drop, and Drop asks first) and the **Remotes** tab (add, change URL, fetch, remove). Both use libgit2.
- **Labyrinth settings:** runs now get `DAEDALUS_*` environment variables (engine, grid size, dead ends, shortest path), and *Re-run on save* works.
- **Memory in the status bar** on macOS (`ps`, `sysctl`) and Windows (`tasklist`, PowerShell). The parsing is tested on Linux. The real platforms are not tested, because only the Linux build target is installed.
- **Maven tool window** (Ctrl+Alt+M): reads `pom.xml` with a small built-in XML reader (no new dependency) and shows coordinates, Java release, dependencies, plugins and modules. The lifecycle phases run through Run with `./mvnw` or `mvn`. It replaces the dimmed "Maven" label.

### Git in the sidebar, web languages, real IntelliSense
- **Git moved to the left sidebar** (`bd152e1`). It opens in place of the Project tree, with the tabs Changes / Log / Stash / Remotes. Forms and rows were reflowed for the narrower width.
- **Web languages:** HTML, CSS, SCSS, Less, Vue and Svelte.
  - Highlighting needs two new grammar crates, tree-sitter-html and tree-sitter-css, which you approved.
  - `<script>`/`<style>` blocks are parsed with their own grammar (`lang="ts"`, `lang="scss"`).
  - Servers: vscode-html/css-language-server, Vue (Volar 2), Svelte.
- **TypeScript 7:** npm's current TypeScript is version 7, the native compiler, which has its own language server (`tsc --lsp --stdio`). The IDE uses it for JS/TS. A TypeScript 7 was already on this machine at `/usr/local/bin/tsc`, so JS/TS support works without installing anything. typescript-language-server stays as the fallback for TypeScript 6 and older.
- **One-click server install:** a bar above the editor (and Plugins › Install) installs a missing server in the background with npm/bun, pip (private venv), rustup, go or cargo, then starts it. Each language gets its own npm folder under the IDE's data folder, so nothing is installed globally.
- **IntelliSense comes from the language:**
  - With a running server, suggestions come only from it, not from a built-in keyword list.
  - The server's own trigger characters open completion, and the request tells the server which character it was.
  - Snippet support is on: the caret lands on the first placeholder.
  - Settings requests (`workspace/configuration`) are answered by exact path. Vue crashed when `html.customData` got the wrong type.
  - A server that refuses `initialize` is shown as stopped, with its reason, instead of "starting" forever.
- **Comment with Line / Block Comment** (Ctrl+/, Ctrl+Shift+/), each one undo step.
- **Checked against real servers** (an ignored test, run by hand):
  - HTML tags (116), and the tag list after typing `<`.
  - CSS properties (888), and values after `display:`.
  - JavaScript string methods from TypeScript 7.
  - HTML tags inside a Vue template.
  - Svelte.
  - rust-analyzer still passes with snippets on.
  - The install path itself was run for real (npm into a scratch folder).

### Why languages did not start, and the fix
- **What was wrong.** Started from the file manager, the IDE sees only the desktop's `PATH` (not `.bashrc`). Apart from rust-analyzer and TypeScript 7, no language server was on this machine. Java, Kotlin, C/C++ and Markdown had no Install button, only "Copy steps". C/C++'s Install typed `sudo apt install clangd` into a terminal. Go offered Install even though Go itself is not installed, so it could only fail.
- **One-click install for Java, Kotlin, C/C++ and Markdown:**
  - A new "download" recipe fetches a release with curl (or wget) and unpacks it with tar or unzip into the IDE's server folder. Each folder is emptied first, so an update never mixes versions.
  - **Java:** current jdtls (snapshot and milestone 1.63) needs Java 25, and this machine has Java 21, so jdtls stopped at once ("osgi.ee JavaSE 25"). Install also downloads an Eclipse Temurin 25 JRE, and jdtls is started with `--java-executable` pointing at it.
  - **Kotlin:** kotlin-language-server (runs on the system Java).
  - **Markdown:** marksman.
  - **C/C++:** clangd from LLVM's PyPI builds, in the IDE's private venv, so no sudo.
- **No dead Install buttons:** when the toolchain an install needs is missing, the bar and the Plugins window say what is missing ("Installing needs Go, which was not found").
- **Checked for real**, on the desktop `PATH`:
  - All four were installed into a scratch folder.
  - Each answered completion: Java `wall.` gave 61 String methods, Kotlin `length`, clangd `printf`, marksman the heading `Doors`.
  - The bars and the Plugins window were checked in the release build.

### Run said "Cannot start cargo"
- **Cause:** same as above. The desktop PATH has no `cargo`; it lives in `~/.rustup/toolchains/<toolchain>/bin`.
- **Fix:** every program the IDE starts gets the IDE's PATH plus the toolchain folders that exist:
  - `~/.cargo/bin` and the rustup toolchains (stable first).
  - `~/go/bin`.
  - n, nvm and bun.
  - This covers Run, Debug, the Terminal, language servers, git hooks, installers and the SDK list.
  - A toolchain `cargo` then also finds `rustc`.
- **Clearer message:** a program that cannot start now says that it was not found and where the IDE looked, instead of "Process terminated by a signal".

### The langserver.org servers
- **Request:** use the servers listed on langserver.org (159 rows).
- **How:** a new `Language::Extra(n)` points into a data table, `crates/daedalus-core/src/more_languages.rs`.
  - About 60 new languages, each with its file extensions or names, comment style, the servers to look for, and how Install sets one up.
  - They appear in the Plugins window and in the editor's "no language server" bar like the built-in ones.
- **Install kinds added:** `dotnet tool` (C#, F#), `.tar.xz` releases (zls), and single gzip programs (millet, crystalline).
- **Release URLs:** each was checked to exist, and each archive was opened to see where its program sits.
- **pip programs:** checked by installing the packages into a scratch venv.
- **npm programs:** checked against the npm registry.
- **Extra servers for built-in languages:** ccls (C/C++) and jedi-language-server (Python).
- **Checked for real** (desktop PATH, scratch server folder): 27 languages installed with one click, started, and answered `initialize`:
  - BibTeX, Clojure, CWL, Cucumber, Dockerfile, Elm, Erg, Fortran, GraphQL
  - LaTeX, Luau, Odin, Perl, PureScript, reStructuredText, Rego, Robot Framework, SPARQL
  - Standard ML, SystemVerilog, TTCN-3, Turtle, V, Veryl, Vim script, YAML, Zig
- **Completion checked end to end:** Dockerfile gives `RUN`, and LaTeX gives `\section`.
- **Bugs found by that run, and fixed:**
  - Erg and esbonio need a `server` argument.
  - Benten needs `setuptools<81` (it uses `pkg_resources`).
  - The SPARQL/Turtle npm programs have a broken `#!` line, so they now run through `node`.
  - vim-language-server crashed on null `initializationOptions`, so server-only languages now send `{}`.
  - crystalline needs the `crystal` compiler, so Install says so.
- **Not checked here:** C#, F# (no .NET SDK), Jsonnet, PlantUML (no Go), Crystal, and the languages whose servers need their own toolchain.
- **Note:** `cargo install` (SystemVerilog's svls, like taplo before) and `go install` put programs in `~/.cargo/bin` and `~/go/bin`, not in the IDE's folder.
- **Not done:**
  - No syntax colouring for the new languages. Each would need a tree-sitter grammar crate, which needs your approval.
  - langserver.org entries without a stand-alone server are listed in `NOT_INCLUDED` with the reason.
  - Release downloads are wired for Linux x86-64 only. Elsewhere Install shows the note instead.

### Language templates
- **New Project:** 31 new starters, defined as data in `starters.rs`.
  - The templates are listed in the README.
  - Placeholders: `{{name}}`, `{{snake}}`, `{{kebab}}` and `{{Pascal}}`.
  - Run and test configurations go into `.daedalus/run.toml`.
  - The template grid now scrolls.
- **New File:** `NewKind::Other(language)` covers every language the IDE knows.
  - Each language has starter text.
  - A "More Languages" submenu lists them.
- **Checked for real** (`starters_run_for_real`):
  - Node: `npm start` and `npm test`.
  - React, Vue and Svelte: `npm install` and `npm run build`.
  - C Make: `make run` and `make test`.
  - Bash, Ruby (with its Minitest test), PHP and Perl.
- **Bug found and fixed:** a stored `run.toml` that held only a test configuration hid the detected `npm start`.
- **Not checked:** the starters whose toolchain is not installed here (C#, F#, Zig, Haskell, Elixir, Dart, Scala, Lua, Julia, R, OCaml, Clojure, Swift, Nim, Crystal, D, Gleam, Odin, V, Fortran). LaTeX: template compiles with pdflatex (2026-11-28); its run command needs latexmk, which is not installed.
  - Their files follow each tool's documented layout, but they have not been compiled.

### Files did not open from the project tree
- **Cause:** a double-click or Enter on a tree row sent `OpenNode`. That handed `OpenFile` to the app layer, which has no handler for it, so the request was dropped. It had been broken since milestone 2. Tests always sent `OpenFile` directly, so they never noticed.
- **Fix:** `OpenNode` now opens the file in `AppState` itself.
- **Regression test:** `opening_a_tree_node_opens_the_file`.
- **Safety net:** a command that reaches the app with no handler is now shown as an error in the status bar instead of being dropped silently.

---

## 3. How the work was checked

- **Each milestone:** build, run the tests and run `cargo clippy --all-targets -- -D warnings`, then commit.
- **Headless UI tests:** the windows are drawn without a screen at 1440×900. The tests click, type and check the text on screen.
- **Speed:** a test scrolls a 10,000-line file and requires each frame to take under 16 ms.
- **Tested against real tools:**
  - rust-analyzer: completion, hover and go to definition.
  - gdb 15.1: a full debugging session.
  - A real JVM: profiling with `jcmd`.
  - `git clone` of a local repository.
  - Real SQLite files.

---

## 4. Problems found and fixed

- **Your computer logged out during builds.** At first this looked like the machine running out of memory. The real cause was a bug in this system's `kill` command (procps-ng 4.0.4): `kill -TERM -PGID` was treated as "kill everything", which ended the whole session.
  - Fix: always use `kill -s TERM -- -PGID`, with checks around it.
  - Builds now go through `scripts/cargo-safe`, which caps memory at 4.5 GB, and `.cargo/config.toml` limits cargo to 2 parallel jobs.
- **gdb's debug mode** sends its "ready" message straight after the first request. Fix: the IDE sends breakpoints first, then "configuration done", and starts the program last.
- **Layout fixes:** the commit panel was cut off at 900 px height, and the profiler's heap bar was drawn off screen.
- **IntelliSense:** Escape didn't close an empty completion popup. It now does, and a "No suggestions" popup shows when there are none.
- **Smaller fixes:**
  - Renaming a folder collapsed the open folders in the tree.
  - Bookmark labels were wrong outside a declaration.
  - Gradle's `jvmToolchain` setting wasn't read when written on one line.
  - Breakpoints weren't marked as confirmed in gdb.

---

## 5. Building and running

```sh
scripts/cargo-safe build --release        # takes about 4–5 minutes on this machine
target/release/daedalus <project-dir>
scripts/cargo-safe test --workspace
scripts/cargo-safe clippy --all-targets -- -D warnings
```

Always build through `scripts/cargo-safe`, and never run two builds at once.

---

## 6. Dependencies

- **No new crates** for the downloads: they use the system's curl/wget, tar and unzip.
- **Original list:** eframe/egui, ropey, tree-sitter, git2, rusqlite, serde, toml.
- **Approved during the work:**
  - tree-sitter-html and tree-sitter-css, for web highlighting.
  - serde_json and lsp-types, for language servers.
  - portable-pty, for the terminal.
  - 13 tree-sitter grammars: the "Common set" you chose, plus grammars for the languages from the start (Rust, Python, TypeScript, Kotlin).
- **⚠ Needs your decision: `resvg`** was added to draw the SVG icons, and I can't find a record that you approved it. If you don't want it, the icons can be drawn by a small built-in SVG reader instead.

---

## 7. Still stubbed

These are marked `// placeholder:` in the code. `grep -rn "placeholder:" crates` lists them.

- Debugging Java/Kotlin (needs a JDWP debug adapter) and Node (needs js-debug). Neither adapter is installed on this machine. This is the only placeholder left.

## Any Language projects (2026-11-28)
- "Empty Project" is now **Any Language**. The Language filter lists every language the IDE knows; picking one sets the project's language.
- Layout: `src/main.<ext>` (hello world for Rust, Go, Python, JS/TS, Shell, C, C++, Kotlin; a comment line for the rest), `tests/`, `scripts/`, `assets/`, `docs/README.md`, `README.md`, `.editorconfig`, `.gitignore` (ignores `build/`).
- Run configuration written for Python, JavaScript, Shell, Go, Rust, C, C++. Other languages: none (pick a starter for a full build setup).
- Every template now also gets `.editorconfig` and `docs/README.md`.
- The search box also matches language names.

## Review, cleanup, structure (2026-11-28)
- **Bug:** the Run wait thread (`app/processes.rs`) treated a failed `try_wait` or a poisoned lock as "still running" and polled every 40 ms forever; the run never finished in the UI. It now ends the run with no exit code.
- **Checked, no bug:** idle CPU 0% (no repaint loop); other loops all have exits; non-test `expect`s are guarded.
- **UI windows** grouped into `shell/ editor/ project/ tools/ build/ vcs/`; `windows/mod.rs` re-exports every module, so paths did not change. See [[UI structure]].
- **Docs:** the Obsidian vault is `docs/` (linked into `~/Documents/Obsidian Vault/daedalusIDEA`). New notes: [[Architecture]], [[Dependencies]], [[UI structure]]. The 3,049 per-symbol notes are no longer exported (backup in `~/backups/graphify-obsidian-*.tar.gz`); `graphify query` still uses `graph.json`.
- **Disk:** `cargo clean --profile dev` freed 14.9 GB; release build kept.

## UI improvements (2026-11-28)
- **Breadcrumbs** under the editor tabs: project › folders › file › enclosing symbols. Symbols are clickable (jump to their first line); leading folders collapse to "…" when narrow. Uses the Structure window's cached outline; `Member` now has `end_line`, and `outline::enclosing` finds the chain.
- **Indent guides**: faint line per indent step; step size taken from the visible lines (2–8); blank lines use the smaller neighbour indent.
- **Bracket matching**: `TextBuffer::bracket_pair` (caret on or after a bracket, 50k-char scan). Limitation: brackets inside strings/comments are counted.
- **Run console empty state**: "Nothing has run yet" + how to run.
- **Welcome**: project badges unique (`welcome::distinct_initials`: labyrinth LA, lua-app LU); shortcut hints on New Project and Open.
- Checked: 212 tests pass (incl. 10k-line scroll < 16 ms), clippy `-D warnings` clean. Not checked by screenshot: the new editor drawing (window was behind another app).

## Security review and Run Current File (2026-11-28)
- **High (fixed):** language servers were looked up in the project's `node_modules/.bin` before PATH, and start automatically when a file opens. A cloned repo could ship a fake `typescript-language-server` and run code without a click. Same for the project's `node_modules/typescript/lib` (tsdk). Both now come only from PATH, toolchain folders and the IDE's server folder. Test: `never_runs_servers_from_the_project`. Cost: a project's pinned TypeScript version is no longer used.
- **Low (fixed):** server downloads are https-only, redirects included (`curl --proto =https --proto-redir =https`, `wget --https-only`). Still no checksums (URLs point at "latest" releases).
- **Logic (fixed):** Any Language run commands for Rust/C/C++ used `&&` without a shell; now `sh -c "…"`.
- **Checked, safe:** project names (restricted charset), no LSP workspace edits, Gradle/Maven never auto-run, PATH has no project folders, tar/unzip strip `../`.
- **Run Current File** (Run menu, Ctrl+Shift+F10): runs the open file with no project needed. `#!` line first, else extension: ~45 extensions (Python, JS/TS via node/deno/bun/tsx, Ruby, Perl, PHP, Lua, shells, R, Julia, Elixir, Dart, Go, Java, Kotlin script, Groovy, Scala, Clojure, Racket, Scheme, Lisp, Haskell, OCaml, F#, Swift, Nim, Crystal, Zig, V, D, Tcl…). Compiled languages (Rust, C, C++, Fortran, Kotlin, Pascal, Odin) build into the temp folder and run; file paths are passed as `sh` positional arguments, never spliced into the script. Missing tool → the message names it.
