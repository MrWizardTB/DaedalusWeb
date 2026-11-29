# Architecture

Three crates, one direction of dependency. See [[Dependencies]] for external crates and [[UI structure]] for the window layout. Change history: [[WORK_LOG]]; short index: [[INDEX]].

```
daedalus-app ──► daedalus-ui ──► daedalus-core
 runs things      draws things     decides things
```

| Crate | Owns | Never does |
|---|---|---|
| **core** | `AppState`, `Command`, text buffers, languages, templates, git, LSP/DAP message logic | draw UI, start processes |
| **ui** | egui windows, editor view, widgets, theme, icons | change state directly |
| **app** | eframe window, child processes (run, terminal), LSP/DAP connections, effects | hold UI logic |

## Data flow (one loop per frame)

```
input ─► ui reads &AppState ─► pushes Command ─► CommandBus
                                                    │
        app runs effect ◄── Effect ◄── AppState::apply(Command)
              │
              └─► result Command (process output, LSP reply) ─► CommandBus
```

- **Single source of truth:** only `AppState::apply` changes state.
- **Effects:** anything with I/O (spawn, network, LSP) is returned from `apply` as an effect and run by `app.rs::effect()`. An effect with no handler reports "Internal error: nothing handles …".
- **Background work** (process output, servers) runs on threads that send results back over channels; the app polls them each frame and asks for a repaint only when something arrived.

## Hub types (changes ripple everywhere)
`Command`, `AppState`, `CommandBus`, `WindowId` (core) · `Language` (core) · `TextBuffer` (core) · `theme`, `widgets`, `Icon` (ui).
