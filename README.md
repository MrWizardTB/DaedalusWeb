<p align="center"><img src="brand/banner.svg" alt="Daedalus Web" width="100%"></p>

<p align="center">
  <img src="brand/icon-64.png" alt="" width="40" align="middle">&nbsp;
  <b>Daedalus Web</b>: a free, native IDE for HTML, CSS/SCSS/Less, JS/TS, React, Vue, Svelte.
</p>

Daedalus Web is an IntelliJ-style desktop IDE written in Rust (egui). It has no JVM and no Electron, so
it starts fast and stays light. Its language server and tree-sitter grammars are built in, so outline,
completion, navigation and diagnostics work from the first launch, offline, with nothing to download.

## Download

No need to build from source: get an installer from
[Releases](https://github.com/MrWizardTB/DaedalusWeb/releases/latest).

| System | File |
|---|---|
| Windows 10/11 | `daedalus-web-<version>-windows-x64-setup.exe` (installer) or `-windows-x64.zip` (portable) |
| macOS (Intel + Apple silicon) | `daedalus-web-<version>-macos-universal.dmg` |
| Debian / Ubuntu | `daedalus-web_<version>_amd64.deb`, then `sudo apt install ./daedalus-web_*.deb` |
| Other Linux | `daedalus-web-<version>-linux-x86_64.tar.gz`, unpack and run `./install.sh` |

- **v4** (4.0.0: shared plugins for Docker, Kubernetes, Spring Boot, Flutter, PostgreSQL, React and 270 more, with a This project tab and a Run menu; scratch files; open file:line from the command line): [latest release](https://github.com/MrWizardTB/DaedalusWeb/releases/latest), branch `v2`.
- **v3** (3.1.0: Find Usages, Rename Symbol, highlights of every use and parameter info from the language server; 3.0: themes, fonts, keymap, dev tools): [release v3.1.0](https://github.com/MrWizardTB/DaedalusWeb/releases/tag/v3.1.0).
- **v1** (0.1.0, the original look): [release v0.1.0](https://github.com/MrWizardTB/DaedalusWeb/releases/tag/v0.1.0), branch `v1`.

Builds are unsigned: on Windows choose *More info › Run anyway*; on macOS
right-click the app › *Open* the first time. `SHA256SUMS.txt` lists the checksums.

## Highlights

- **Built-in language server.** `daedalus-ls` ships next to the IDE and serves every language of this edition
  (HTML, CSS, SCSS, Less, JavaScript, TypeScript, Vue, Svelte, JSON, Markdown). It provides outline, folding, completion, go to definition, hover, find
  references, rename of parameters and local variables (project-wide rename needs a language server), parameter info, highlights of every use of a name, Go to Symbol, completion of the project's functions with signatures, doc comments on hover, syntax errors and TODO/FIXME hints. If you installed your own server, it
  is found on PATH and can be picked in *Settings › Language Servers*.
- **Edition only.** Only this edition's languages and grammars are compiled in.
- **Run anything.** `Shift+F10` runs the project's configuration, detected from its build files and
  saved in `.daedalus/run.toml`. *Run Current File* runs a single file on its own.
- **Git built in.** Changes, Log, Stash and Remotes. Pull, Push and Fetch use your own `git` and credentials.
- **Tool windows.** Project (`Alt+1`), Run (`Alt+4`), Problems (`Alt+6`), Structure (`Alt+7`), Profiler (`Alt+8`), Git (`Alt+9`), Terminal (`Alt+F12`).

### Run the current file

| File | Runs with |
|---|---|
| `.js / .mjs` | node, falling back to bun or deno |

Toolchains are the ones already on your machine. The IDE never downloads them.

### Shortcuts

| Action | Keys |
|---|---|
| Search Everywhere / Find Action | `Shift Shift` / `Ctrl+Shift+A` |
| Run / Stop | `Shift+F10` / `Ctrl+F2` |
| Completion / Parameter info | `Ctrl+Space` / `Ctrl+P` |
| Go to declaration | `Ctrl+B` or `Ctrl+click` |
| Line / block comment | `Ctrl+/` / `Ctrl+Shift+/` |
| Compare with HEAD | `Ctrl+D` |
| Bookmark / numbered set / jump | `F11` / `Ctrl+Shift+0-9` / `Ctrl+0-9` |
| Settings | `Ctrl+Alt+S` |

## Build from source

```sh
cargo build --release      # edition `web` by default -> ./target/release/daedalus
cargo run -p daedalus-app -- <dir>   # open a project
scripts/check              # fmt, clippy, tests, cargo deny, cargo audit
```

## Documentation

The full guide is in [docs/REFERENCE.md](docs/REFERENCE.md):

- [Layout](docs/REFERENCE.md#layout)
- [Build & run](docs/REFERENCE.md#build--run)
- [Settings](docs/REFERENCE.md#settings)
- [Templates](docs/REFERENCE.md#templates)
- [Run configurations](docs/REFERENCE.md#run-configurations)
- [Languages](docs/REFERENCE.md#languages)
- [Quality gates](docs/REFERENCE.md#quality-gates)
- [Code insight](docs/REFERENCE.md#code-insight)
- [Version control](docs/REFERENCE.md#version-control)
- [Re-run on save](docs/REFERENCE.md#re-run-on-save)
- [Bookmarks](docs/REFERENCE.md#bookmarks)
- [Tool windows](docs/REFERENCE.md#tool-windows)
- [Icons](docs/REFERENCE.md#icons)
- [Placeholders](docs/REFERENCE.md#placeholders)
- [Fonts](docs/REFERENCE.md#fonts)

Also see [Packaging](docs/Packaging.md) and the [brand guidelines](brand/README.md).

## The Daedalus family

**Web** · [Java](https://github.com/MrWizardTB/DaedalusJava) · [C#](https://github.com/MrWizardTB/DaedalusCSharp) · [C/C++ & Assembly](https://github.com/MrWizardTB/DaedalusCpp) · [Rust](https://github.com/MrWizardTB/DaedalusRust) · [Python](https://github.com/MrWizardTB/DaedalusPython) · [Scripting](https://github.com/MrWizardTB/DaedalusScripting) · [Go](https://github.com/MrWizardTB/DaedalusGo) · [Mobile & Apple](https://github.com/MrWizardTB/DaedalusMobile) · [DevOps & Data](https://github.com/MrWizardTB/DaedalusDevOps) · [PHP](https://github.com/MrWizardTB/DaedalusPHP)

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. Bundled fonts keep
their own SIL Open Font License. Brand assets and guidelines are in [brand/](brand/README.md).

## Source

Daedalus Web is built from the shared Daedalus platform,
[DaedalusIDEA](https://github.com/MrWizardTB/DaedalusIDEA), together with the
other Daedalus IDEs. This repository holds its releases, brand and README;
the code up to 4.3.1 is in this repository's history (tag `v4.3.1`).

Build it from a DaedalusIDEA checkout:

    cargo run --release -p daedalus-app --no-default-features --features edition-web
