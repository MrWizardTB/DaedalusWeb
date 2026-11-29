# Dependencies

High-level only: what each external crate is for and which crate uses it. Adding one needs approval (see [[INDEX]]). Architecture: [[Architecture]].

| Crate | Used by | Purpose |
|---|---|---|
| eframe / egui | app, ui | Window, rendering, widgets |
| ropey | core, ui | Text buffer (rope) for fast edits on large files |
| tree-sitter + grammars | core | Syntax highlighting and outline (bash, c, cpp, css, go, html, java, javascript, json, kotlin, markdown, python, rust, toml, typescript) |
| lsp-types | core | Language Server Protocol messages (IntelliSense, diagnostics) |
| git2 | core | Git status, diff, commit, clone, init |
| portable-pty | app | Real terminal sessions |
| rusqlite | core | Database tool window |
| serde, serde_json, toml | core, app | Settings, run configurations, LSP/DAP JSON |
| resvg | ui | Renders the SVG icons (in use, though INDEX still lists its approval as pending) |

## External programs (found at runtime, not linked)
- Language servers (rust-analyzer, pyright, gopls, …): one per language, installed from the Plugins window.
- `gdb -i=dap` for debugging C/C++/Rust. Java/Kotlin/Node adapters are still placeholders.
- Toolchains (cargo, go, node, …) are looked up on PATH plus the usual toolchain folders.
