# Daedalus Web

![Daedalus Web](brand/banner.png)

> Standalone Daedalus Web repo (edition `web`).
> `cargo build` builds this edition by default; edition-specific code lives here.

![Daedalus Web](docs/images/card.png)

A free, native IDE written in Rust, inspired by IntelliJ IDEA. Packages for
Linux, macOS and Windows: see [docs/Packaging.md](docs/Packaging.md).

A desktop IDE in Rust (eframe/egui), designed to match the *daedalusIDEA*
canvas artboards.

## Download

No need to build from source: get an installer from
[Releases](https://github.com/MrWizardTB/DaedalusWeb/releases/latest).

| System | File |
|---|---|
| Windows 10/11 | `daedalus-web-<version>-windows-x64-setup.exe` (installer) or `-windows-x64.zip` (portable) |
| macOS (Intel + Apple silicon) | `daedalus-web-<version>-macos-universal.dmg` |
| Debian / Ubuntu | `daedalus-web_<version>_amd64.deb`, then `sudo apt install ./daedalus-web_*.deb` |
| Other Linux | `daedalus-web-<version>-linux-x86_64.tar.gz`, unpack and run `./install.sh` |

- **v2** (2.0.0, new brand): [latest release](https://github.com/MrWizardTB/DaedalusWeb/releases/latest), branch `v2`.
- **v1** (0.1.0, the original look): [release v0.1.0](https://github.com/MrWizardTB/DaedalusWeb/releases/tag/v0.1.0), branch `v1`.

Builds are unsigned: on Windows choose *More info › Run anyway*; on macOS
right-click the app › *Open* the first time. `SHA256SUMS.txt` lists the checksums.

## Editions

The same workspace also builds 15 single-language IDEs (Web, Java, C#, C,
C++, Assembly, Rust, Python, Ruby, Lua, Go, Systems & Embedded, Functional,
Mobile & Apple, DevOps & Data). Each has its own name, accent colour, icon
and data folders, so they install side by side:

![The 15 editions](docs/images/editions.png)

```sh
cargo run -p daedalus-app --no-default-features --features edition-rust
scripts/build-editions rust go     # dist builds -> target/dist/daedalus-<slug>
```

Details: [docs/Editions.md](docs/Editions.md).

## Layout

| Crate | Purpose |
|---|---|
| `crates/daedalus-core` | Project model, rope-backed editor buffer, command bus, `AppState` reducer (later: LSP, VCS, debug, build) |
| `crates/daedalus-ui` | egui views — one file per window under `src/windows/`, theme, icons, action table |
| `crates/daedalus-app` | `daedalus` binary: eframe wiring, keymap dispatch, effects, settings |

Every window is a stateless function over `AppState`; every action (menu,
toolbar, shortcut, Search Everywhere) is a `Command` pushed on the
`CommandBus` and applied once per frame by `AppState::apply` or the app's
effect handler.

## Build & run

```sh
cargo run -p daedalus-app            # debug, starts on the Welcome screen
cargo run -p daedalus-app -- <dir>   # open a project (a file opens its project root + the file)
cargo build --release                # ./target/release/daedalus
cargo clippy --all-targets -- -D warnings
cargo test
```

On a machine with little RAM, build through `scripts/cargo-safe` (same
arguments as `cargo`). It runs cargo in a memory-capped systemd scope, so a
heavy link fails on its own instead of the desktop session being killed.
`.cargo/config.toml` limits builds to 2 jobs, and debug builds keep only line
tables.

End-to-end LSP check against a real rust-analyzer (slow, so ignored by default):

```sh
cargo test -p daedalus-app -- --ignored
```

Frame-time check (10,000-line file, must stay under 16 ms per frame):

```sh
cargo test --release -p daedalus-ui --test editor_perf -- --nocapture
```

Dev switches (for layout checks):

* `DAEDALUS_WINDOW_SIZE=1440x900` — force the window size after start-up
  (useful when the window manager auto-maximises).
* `DAEDALUS_PPP=1` — pin pixels-per-point, so 1 point = 1 pixel on scaled displays.
* `DAEDALUS_SHOW="Search Everywhere"` — open a window (by title) at start-up.
* `DAEDALUS_CONFIG_DIR=/some/dir` — use another settings directory.
* `DAEDALUS_RUN=1` — start the project's run configuration after opening it.

## Settings

Saved as TOML in `$XDG_CONFIG_HOME/daedalus-<edition>/config.toml` (Linux,
default `~/.config`), `~/Library/Application Support/daedalus-<edition>` (macOS) or
`%APPDATA%\daedalus-<edition>` (Windows); an old `daedalusIDEA-<edition>` folder is moved there on first start. An unreadable file is moved to
`config.toml.bak` and defaults are used.

## Templates

**File › New Project** offers about 40 templates. The language filter and the
search box narrow the list, which scrolls.
- **Built in:** Kotlin, Java, Python, TypeScript, Go, Rust and C++, plus framework generators (Spring Boot, Ktor, FastAPI, Axum, Gin, Flutter…) shown only in their edition.
- **Web:** Static Website, Node.js App, React, Vue and Svelte (Vite).
- **C and Shell:** C Make and Shell Script.
- **Other languages:** C#, F#, Ruby, PHP, Zig, Haskell (Cabal), Elixir (Mix),
  Dart, Scala (scala-cli), Lua, Perl, Julia, R, OCaml (dune), Clojure, Swift,
  Nim, Crystal, D (dub), Gleam, Odin, V, Fortran and LaTeX.

Each new template writes a working Hello program, plus a sample test when
"Sample tests" is on. It also writes its run (and test) configuration to
`.daedalus/run.toml`. npm projects are detected from `package.json`
instead. The templates are data, in `crates/daedalus-core/src/starters.rs`.

**New File:** the project tree's **New** menu lists the project's languages
first, and every other language the IDE knows under **More Languages**.
Each file starts with that language's usual opening: an HTML skeleton,
`<?php`, `defmodule`, `module … where`, `(ns …)` and so on.

Created and run for real on a test machine:
- **Ran and checked the greeting:** Node, C Make, Shell, Ruby, PHP and Perl.
- **Installed and built:** React, Vue and Svelte.

The others need their toolchain to be installed, and have not been run.

## Run configurations

Stored per project in `<project>/.daedalus/run.toml` and edited in
Run → Edit Configurations…. Projects without the file get configurations
detected from Cargo, Gradle, Maven, npm, Go or uv.

## Languages

Highlighting (tree-sitter) for Rust, Kotlin, Java, Python, TypeScript,
JavaScript (JSX/TSX), Go, C, C++, Shell, JSON, TOML, Markdown, HTML,
CSS, SCSS, Less, Vue and Svelte. In HTML, Vue and Svelte files the
`<script>` and `<style>` blocks are highlighted with their own grammar
(`lang="ts"` → TypeScript, `lang="scss"` → SCSS). SCSS and Less use the
CSS grammar, so their own syntax (`$vars`, mixins) is not coloured.

Each language starts its language server when the project or an opened
file needs it:

| Language | Server |
|---|---|
| Rust | rust-analyzer |
| Kotlin / Java | kotlin-language-server or kotlin-lsp / jdtls |
| Python | basedpyright, pyright, pylsp or ruff |
| TypeScript, JavaScript | TypeScript 7's own server (`tsc --lsp`), else typescript-language-server for TypeScript 6 and older |
| HTML (with its CSS and JS) | vscode-html-language-server |
| CSS, SCSS, Less | vscode-css-language-server |
| Vue | @vue/language-server 2 (Volar) |
| Svelte | svelte-language-server |
| Go / C, C++ / Shell / JSON / TOML / Markdown | gopls / clangd / bash-language-server / vscode-json-language-server / taplo / marksman |

**Server-only languages (from [langserver.org](https://langserver.org/)).**
About 60 more languages are known through their language server alone:
Ada, Ballerina, BibTeX, C#, Clojure, CWL, Coq, Cucumber, D, Dart,
Dockerfile, DreamMaker, Elixir, Elm, Erg, Erlang, F#, Fennel, Flux,
Fortran, Gauge, Gleam, GLSL, Grain, GraphQL, Groovy, Hack, Haskell, Haxe,
Jsonnet, Julia, LaTeX, Lua, Luau, Nim, OCaml, Odin, Perl, PHP, PlantUML,
Puppet, PureScript, R, Racket, reStructuredText, Rego, Robot Framework,
Ruby, Scala, SPARQL, Standard ML, Swift, SystemTap, SystemVerilog,
Terraform, TTCN-3, Turtle, V, Vala, Veryl, Vim script, XML, YAML, YANG,
Crystal and Zig. Their files get completion, hover, go to definition,
diagnostics and Ctrl+/ comments from the server, but **no syntax
colouring**: no tree-sitter grammar is bundled for them yet (each would be
a new crate). The table is `crates/daedalus-core/src/more_languages.rs`.
The IDE never installs or downloads these servers; Plugins shows the
command to install one yourself.
Extra servers for built-in languages: ccls (C/C++) and
jedi-language-server (Python) are used when the first choice is missing.
`.v` opens as V (not Coq or Verilog), since a file has one server.
langserver.org entries left out, and why, are listed in
`more_languages::NOT_INCLUDED` (editor-extension-only servers,
frameworks, archived projects, servers that add to another language's
files).

**Daedalus Basic, built in.** Every language of the edition is served by
the bundled `daedalus-ls` (next to the IDE as `daedalus-<edition>-ls`):
outline, folding, completion, go to definition, hover, find references,
rename across the project, syntax errors from the tree-sitter parser and
TODO/FIXME hints. It needs nothing installed and downloads nothing.

**Your own servers.** A server you installed yourself (rust-analyzer,
jdtls, basedpyright, gopls…) is found on PATH or in the usual toolchain
folders (`~/.cargo/bin`, `~/go/bin`, nvm, n, bun) and used when you pick it
in Settings › Language Servers. Servers inside the project
(`node_modules/.bin`) are never started.

The IDE does not read your shell's `.bashrc`: started from a desktop
launcher it sees only the desktop session's `PATH`, which is why it also
looks in the toolchain folders.

Real-server checks (servers on PATH, slow, so ignored by default):

```sh
cargo test -p daedalus-app -- --ignored path_servers
cargo test -p daedalus-app -- --ignored extra_languages_complete
```

## Quality gates

`scripts/check` runs every gate, one build at a time: `cargo fmt --check`,
clippy with warnings as errors, all tests, `cargo deny check` (licences,
bans, sources, advisories; policy in `deny.toml`) and `cargo audit`.
`scripts/check --quick` skips the tests. Advisory exceptions are listed,
with reasons, in both `deny.toml` and `.cargo/audit.toml`.

## Code insight

* Completion pops up while typing (Settings › Editor › Code Completion)
  and on Ctrl+Space; ↑/↓ choose, Enter/Tab insert, Esc closes.
* With a running server, every suggestion comes from it. There is no
  built-in keyword list, so you get what the language really offers at
  that spot (tags after `<`, values after `color:`, string methods after
  `name.`). The server's own trigger characters open the popup.
  Snippets are expanded: the caret lands on the first placeholder, with
  it selected.
* Ctrl+P parameter info, mouse hover for documentation, Ctrl+B or
  Ctrl+click to go to the declaration.
* Without a server: keywords, the project's symbol index and words in
  the file.
* Ctrl+/ comments the selected lines with the language's line comment
  (`//`, `#`, or `<!-- … -->` / `/* … */` per line in HTML and CSS);
  Ctrl+Shift+/ wraps the selection in a block comment.

## Version control

The Git tool window (Alt+9, Ctrl+K) sits in the left sidebar (the
branch icon under the Project icon), in place of the Project tree. Its
tabs: **Changes** (the changed files and the commit form: Amend, Sign
off, pre-commit checks), **Log** (all branches), **Stash** and
**Remotes**.
Status, log and commit use libgit2; Pull, Push, Fetch and Clone run the
`git` command so your credential helper and SSH agent are used (it never
prompts for a password). Ctrl+D compares the current file with HEAD.
The **Stash** tab stashes local changes (optionally untracked files) and
applies, pops or drops stashes; the **Remotes** tab adds remotes, changes
their URLs, fetches and removes them.

## Re-run on save

Settings › Build, Execution, Deployment › Compiler › *Re-run the last run
configuration on save* runs the last configuration again after a save,
once something has been run in the session.

## Bookmarks

F11 toggles a bookmark, Ctrl+Shift+0-9 sets a numbered one and Ctrl+0-9
jumps to it. Saved in `<project>/.daedalus/bookmarks.toml`.

## Tool windows

| Window | Opens with | What it does |
|---|---|---|
| Structure | Alt+7 | Outline of the current file (tree-sitter); click to jump |
| Database | Ctrl+Alt+D | SQLite files in the project: tables, columns, run SQL (bundled rusqlite) |
| Gradle | Ctrl+Alt+G | `gradle tasks` of the project, dependencies and plugins; double-click runs a task |
| Maven | Ctrl+Alt+M | What `pom.xml` declares (coordinates, Java release, dependencies, plugins, modules) and the lifecycle phases; double-click runs one with `./mvnw` or `mvn` |
| Profiler | Alt+8, Run › Profile | Samples the running program from `/proc` (CPU, memory, threads); JVM programs also get `jcmd` thread dumps and heap usage |
| Debugger | Alt+5, Shift+F9 | Debug Adapter Protocol: `gdb -i=dap` (gdb 14+) or `lldb-dap` for Rust/C/C++/Go, `debugpy` for Python. F9 resume, F8/F7/Shift+F8 step, Ctrl+F8 or a gutter click toggles a breakpoint |
| Plugins | Ctrl+Alt+Shift+P, Tools › Plugins… | Every integration above with what was found on this machine (path and version). Missing language servers: **Install** sets them up in the background (see Languages). Other missing tools show their install command: **Install** types it into a new Terminal tab (press Enter to run it), **Copy** copies it. Language servers and debug adapters can be disabled; the choice is saved in `config.toml` (`[plugins] disabled = [...]`). |

## Icons

`crates/daedalus-ui/assets/icons` holds the daedalusIDEA icon pack: `ui/`
stroke icons (rasterized with resvg and tinted to the theme) and
`languages/` file-type badges used in the project tree, editor tabs and the
Plugins window.

## Placeholders

Fake data is marked in code with `// placeholder: wired in milestone N`.
`grep -rn "placeholder:" crates` lists what is still stubbed.

## Fonts

Inter and JetBrains Mono are bundled under `crates/daedalus-ui/assets/fonts`
(SIL Open Font License 1.1; licence files alongside).

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at
your option. Bundled fonts keep their own SIL Open Font License.

## Brand (v2)

Version 2 has its own identity: the labyrinth-D mark, the edition's
two-tone image and palette. Icons, logos, the banner and the guidelines are
in [brand/](brand/README.md).
