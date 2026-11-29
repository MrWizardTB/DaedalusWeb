# Editions

daedalusIDEA compiles into 15 separate IDEs from one workspace. Each has its own binary, name, app ID, accent colour and icon, and keeps its data apart, so all of them can be installed and run side by side. Architecture: [[Architecture]] · packaging: [[Packaging]].

| Slug | Product | Languages offered | Extra tool windows |
|---|---|---|---|
| web | Daedalus Web | HTML, CSS, SCSS, Less, JS, TS, Vue, Svelte, JSON | — |
| java | Daedalus Java | Java, Kotlin, Groovy, XML | Gradle, Maven |
| cs | Daedalus C# | C#, F#, XML, JSON | — |
| c | Daedalus C | C, Shell | — |
| cpp | Daedalus C++ | C++, C, Shell | — |
| asm | Daedalus Assembly | C, Shell (asm runs via Run Current File) | — |
| rust | Daedalus Rust | Rust, TOML | — |
| python | Daedalus Python | Python, TOML | — |
| ruby | Daedalus Ruby | Ruby, YAML | — |
| lua | Daedalus Lua | Lua, Luau, Fennel | — |
| go | Daedalus Go | Go | — |
| embedded | Daedalus Systems & Embedded | Zig, Odin, Nim, V, C | — |
| functional | Daedalus Functional | Haskell, OCaml, Elixir, Clojure, Erlang, Gleam | — |
| mobile | Daedalus Mobile & Apple | Swift, Dart | — |
| devops | Daedalus DevOps & Data | Shell, Dockerfile, YAML, Terraform, JSON, TOML | Database |

Markdown is in every edition. **Settings › Editor › Show all languages** lifts the language filter.

## Source of truth
`packaging/editions.tsv`: one row per edition (id, slug, product, app ID, accent, languages, tool windows, summary).
- `crates/daedalus-core/build.rs` turns it into constants in `daedalus_core::edition` (`EDITION_ID`, `EDITION_SLUG`, `PRODUCT_NAME`, `APP_ID`, `ACCENT_HEX`, `ACCENT_RGB`, `DEFAULT_CONFIG_DIR`/`_DATA_DIR`/`_CACHE_DIR`, `LANGUAGES`, `TOOL_WINDOWS`, `EDITIONS`).
- The packaging scripts read the same file.
- Adding an edition: add a row, an `edition-<slug>` feature in `daedalus-core` and `daedalus-app`, and a badge in `scripts/make-icons.py`.

## Building
```
cargo build -p daedalus-app --no-default-features --features edition-rust   # one edition (dev)
scripts/build-editions rust go                           # dist builds -> target/dist/daedalus-<slug>
scripts/build-editions --package                         # all 15, packaged for Linux
EDITION=rust scripts/package-linux                       # one package (macOS / Windows: same EDITION / -Edition)
```
No feature = the all-languages **daedalusIDEA** build (folders unchanged from before editions). Two features = `compile_error!`.
`--no-default-features` drops daedalus-app's default `database` feature, so SQLite (the Database window) is only compiled into DevOps and the all-languages build; forgetting it still builds, with a cargo warning.
Builds run one after another; only the three daedalus crates recompile between editions.

## Isolation (5 layers)
| Layer | Where | Override |
|---|---|---|
| Config, recent projects, layout | `~/.config/daedalusIDEA-<slug>/` · `~/Library/Application Support/daedalusIDEA-<slug>/` · `%APPDATA%\daedalusIDEA-<slug>\` | `DAEDALUS_CONFIG_DIR` |
| Servers + toolchains | `~/.local/share/daedalusIDEA-<slug>/{servers,toolchains}/` (macOS: Application Support; Windows: `%LOCALAPPDATA%`) | `DAEDALUS_SERVERS_DIR`, `DAEDALUS_TOOLCHAINS_DIR`, `DAEDALUS_DATA_DIR` |
| Child processes (Run, Terminal, LSP, debugger, profiler) | vault `bin` folders first on `PATH`; `CARGO_HOME`, `RUSTUP_HOME`, `JAVA_HOME`, `VIRTUAL_ENV`, `GOPATH`, `GEM_HOME`, `DOTNET_ROOT`, `LUAROCKS_TREE`, `OPAMROOT`, `npm_config_prefix` point into `toolchains/<name>` **when that folder exists**; npm/pip/uv/Go caches and `XDG_CACHE_HOME` (TypeScript typings, clangd, …) always per edition; `DAEDALUS_EDITION=<slug>` | `DAEDALUS_CACHE_DIR` |
| Project files | `.daedalus/<slug>/run.toml`, `bookmarks.toml`, `breakpoints.toml`, `profiles/`, `debug/`; reads the shared `.daedalus/…` until the edition first saves | — |
| IPC | none needed: there is no single-instance lock or socket; every launch is its own process | — |

The config, data and cache folders are created at start-up as private to the user (`0700` on Linux/macOS); folders moved with a `DAEDALUS_*_DIR` variable keep their own mode.

Tool homes are only moved when the edition has its own copy, so a system-wide JDK or rustup keeps working. Gradle, Maven and Cargo homes are not redirected by default because they also hold the user's credentials.

Installers: Linux packages `daedalusidea-<slug>` with command `daedalus-<slug>` and desktop ID `dev.daedalus.IDEA.<Name>`; macOS `<Product>.app` with its own bundle ID; Windows its own Inno Setup AppId, install folder and AppUserModelID on its shortcuts.

## Tests
- `cargo test --test edition_isolation` (8 tests): folders of all 15 editions and the default build never overlap; child environments stay inside their own vault and share no value; tool homes move only when vaulted; three editions saving into one monorepo at once never overwrite each other; two editions saving settings at once stay apart; two editions' real child processes see only their own vault.
- `cargo test -p daedalus-core --features edition-<slug>` runs the core suite inside an edition (tests of all-languages behaviour are skipped there).

## Not done yet (Phase 3)
- No new tree-sitter grammars: languages without one keep keyword highlighting.
- Gradle/Maven windows are hidden at run time, not compiled out: their code is shared with Run, Project Structure and New Project. The Database window (SQLite) is compiled out.
- No new edition tool windows yet (REPL, serial monitor, CPU registers/hex memory, container runner, device launcher) and no jcmd/pprof profiler hooks.
- Windows installer is Inno Setup `.exe`, not `.msi`.
