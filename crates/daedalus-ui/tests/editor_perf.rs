//! Frame-time check: scrolling a 10,000-line Rust file must stay under 16 ms
//! per frame (UI build + layout + tessellation, i.e. everything but the GPU).
//!
//! The budget is only asserted in optimised builds:
//! `cargo test --release -p daedalus-ui --test editor_perf -- --nocapture`

use std::time::{Duration, Instant};

use daedalus_core::state::EditorTab;
use daedalus_core::{AppState, CommandBus, TextBuffer};
use egui::{Event, MouseWheelSource, MouseWheelUnit, RawInput, Rect, TouchPhase, pos2, vec2};

fn big_rust_file(lines: usize) -> String {
    let mut s = String::with_capacity(lines * 48);
    let mut i = 0;
    while s.lines().count() < lines {
        s.push_str(&format!(
            "/// Doc comment for item {i}.\n#[inline]\npub fn item_{i}(x: u64) -> u64 {{\n    let s = \"str {i}\";\n    x.wrapping_mul({i}) + s.len() as u64 // tail\n}}\n\n"
        ));
        i += 1;
    }
    s
}

#[test]
fn scrolling_ten_thousand_lines_stays_under_16ms() {
    let text = big_rust_file(10_000);
    let mut state = AppState::default();
    state.open_tab(EditorTab::new(
        "big.rs",
        Some("big.rs".into()),
        TextBuffer::from_text(&text),
    ));
    assert!(state.active_tab().unwrap().buffer.len_lines() >= 10_000);

    let ctx = egui::Context::default();
    daedalus_ui::theme::install(&ctx);
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1440.0, 900.0));
    let mut bus = CommandBus::new();
    // Returns the frame time and the largest number painted (gutter line numbers).
    let mut frame = |events: Vec<Event>| -> (Duration, usize) {
        let input = RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        let start = Instant::now();
        let mut out = ctx.run_ui(input, |ui| daedalus_ui::show(ui, &state, &mut bus));
        out.textures_delta.clear();
        let shapes = out.shapes.clone();
        let _prims = ctx.tessellate(out.shapes, out.pixels_per_point);
        let elapsed = start.elapsed();
        let max_line = shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => t.galley.text().trim().parse::<usize>().ok(),
                _ => None,
            })
            .max()
            .unwrap_or(0);
        (elapsed, max_line)
    };

    // Warm-up: font atlas, galley caches.
    for _ in 0..5 {
        frame(vec![Event::PointerMoved(pos2(700.0, 400.0))]);
    }
    let mut times = Vec::new();
    let mut deepest = 0;
    for i in 0..300 {
        // Scroll down for 200 frames, then back up quickly.
        let dy = if i < 200 { -120.0 } else { 400.0 };
        let (t, line) = frame(vec![
            Event::PointerMoved(pos2(700.0, 400.0)),
            Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: vec2(0.0, dy),
                phase: TouchPhase::Move,
                source: MouseWheelSource::Wheel,
                modifiers: Default::default(),
            },
        ]);
        times.push(t);
        deepest = deepest.max(line);
    }
    // 200 × 120 pt of wheel at 20 pt per line is ~1,200 lines of travel.
    assert!(
        deepest > 1_000,
        "editor did not scroll (deepest line {deepest})"
    );
    times.sort();
    let p50 = times[times.len() / 2];
    let p95 = times[times.len() * 95 / 100];
    let max = *times.last().unwrap();
    println!("10k-line scroll to line {deepest}: p50 {p50:?}  p95 {p95:?}  max {max:?}");
    if !cfg!(debug_assertions) {
        assert!(p95 < Duration::from_millis(16), "p95 frame time {p95:?}");
        assert!(max < Duration::from_millis(16), "max frame time {max:?}");
    }
}
