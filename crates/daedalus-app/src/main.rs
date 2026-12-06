//! Daedalus desktop binary.

// Release builds on Windows: no console window behind the IDE.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod debug_adapter;
mod file_edits;
mod git_jobs;
mod language_server;
mod live_edit_sync;
mod processes;
mod profiler;
mod shift_shift;
mod sysinfo;

fn main() -> eframe::Result {
    // Each edition's settings, servers, toolchains and caches are private to the user.
    if let Err(e) = daedalus_core::edition::Dirs::make_current_private() {
        eprintln!("daedalus: could not create private folders: {e}");
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(daedalus_core::edition::PRODUCT_NAME)
            .with_app_id(daedalus_core::edition::APP_ID)
            // The edition's v2 brand icon (brand/, copied to packaging/icons).
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!(
                    "../../../packaging/icons/daedalus-256.png"
                ))
                .unwrap_or_default(),
            )
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([800.0, 500.0])
            // 1440x900 is larger than a 1080p screen at 150% scale, so start
            // maximized (like IntelliJ) instead of letting the window manager
            // clamp it. Note: `xwd` captures show docks such as Plank as a black
            // strip over the window; that is the screenshot, not the app.
            .with_maximized(true),
        ..Default::default()
    };
    eframe::run_native(
        daedalus_core::edition::PRODUCT_NAME,
        options,
        Box::new(|cc| Ok(Box::new(app::DaedalusApp::new(cc)))),
    )
}
