# UI structure

How `crates/daedalus-ui` is laid out. Rules of the data flow: [[Architecture]].

```
daedalus-ui/src/
  lib.rs           show(): draws the whole frame from &AppState
  theme.rs         colours, fonts, sizes (one place for the look)
  widgets.rs       shared controls: text input, dropdown, buttons, nav items
  icons.rs         SVG icons (assets/icons)
  editor_view.rs   the code editor
  actions.rs       menu and shortcut actions
  windows/
    shell/     main_window, welcome, modal, confirm, file_prompt
    editor/    search_everywhere, structure, bookmarks, problems, diff
    project/   new_project, open_project, project_structure, run_configurations, clone
    tools/     terminal, debugger, profiler, database, plugins, settings
    build/     gradle, maven
    vcs/       version_control
```

## Rules for a window
- One file per window, in the folder for its area. `windows/mod.rs` re-exports it, so the path stays `windows::<name>`.
- Signature: `show(ui | ctx, &AppState, &mut CommandBus)`. Dialogs take the `egui::Context`, panels a `Ui`; tool windows split into `header` and `body`. A window reads state and pushes commands; it never mutates state.
- Dialogs build on `windows::modal`; colours and fonts come from `theme`, controls from `widgets`.
- New window: add a `WindowId` in core, put it in the menu with a shortcut (test `every_window_is_in_the_menu`).
