//! egui views for Daedalus. Every window is a stateless function over
//! [`AppState`] that pushes [`daedalus_core::Command`]s onto the bus.

pub mod actions;
pub mod editor_view;
pub mod icons;
mod icons_pack;
mod plugin_glyphs;
pub mod theme;
pub mod widgets;
pub mod windows;

use daedalus_core::{AppState, CommandBus, WindowId};

/// Draw the whole UI for one frame.
pub fn show(ui: &mut egui::Ui, state: &AppState, bus: &mut CommandBus) {
    if state.welcome {
        windows::welcome::show(ui, state, bus);
    } else {
        windows::main_window::show(ui, state, bus);
    }
    let ctx = ui.ctx().clone();
    match state.dialog {
        Some(WindowId::Settings) => windows::settings::show(&ctx, state, bus),
        Some(WindowId::NewProject) => windows::new_project::show(&ctx, state, bus),
        Some(WindowId::RunConfigurations) => windows::run_configurations::show(&ctx, state, bus),
        Some(WindowId::ProjectStructure) => windows::project_structure::show(&ctx, state, bus),
        Some(WindowId::Diff) => windows::diff::show(&ctx, state, bus),
        Some(WindowId::Plugins) => windows::plugins::show(&ctx, state, bus),
        // Every other window is docked or a screen, never a dialog.
        Some(_) => {}
        None => {}
    }
    if state.search_open {
        windows::search_everywhere::show(&ctx, state, bus);
    }
    if let Some(purpose) = state.open_dialog {
        windows::open_project::show(&ctx, state, purpose, bus);
    }
    windows::clone::show(&ctx, state, bus);
    windows::file_prompt::show(&ctx, state, bus);
    windows::usages::rename_dialog(&ctx, state, bus);
    windows::confirm::show(&ctx, state, bus);
    windows::update::show(&ctx, state, bus);
}
