//! Profiler tool window (Profiler artboard): recording bar, CPU chart of
//! the last seconds, method (JVM) or thread (native) table with self and
//! total share, a hot-spot card and the heap / memory bar.

use daedalus_core::profiler::{ProfileMode, ProfileState};
use daedalus_core::state::RunStatus;
use daedalus_core::{AppState, Command, CommandBus, ProfilerAction};
use egui::{Align2, Color32, Rect, ScrollArea, Sense, Shape, Stroke, Ui, pos2, vec2};

use crate::theme;
use crate::widgets::{self, ButtonKind};

const BAR_H: f32 = 36.0;
const CHART_H: f32 = 96.0;
const ROW_H: f32 = 24.0;
const SIDE_W: f32 = 300.0;
const WINDOW_S: f32 = 12.0;

fn act(bus: &mut CommandBus, a: ProfilerAction) {
    bus.push(Command::Profiler(a));
}

pub fn body(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    let full = ui.available_rect_before_wrap();
    let p = &state.profile;
    let bar = Rect::from_min_size(full.min, vec2(full.width(), BAR_H));
    toolbar(ui, bar, state, bus);
    let rest = Rect::from_min_max(pos2(full.left(), bar.bottom()), full.max);
    if p.samples.is_empty() && !p.recording {
        let running = state.run.status == RunStatus::Running;
        let msg = match (&p.message, running) {
            (Some(m), _) => format!("{m}. Start again to record a new profile."),
            (None, true) => "Click ● Record to sample the running program.".into(),
            (None, false) => "Run › Profile starts the program with the profiler attached.\nJava/Kotlin programs get method samples (jcmd); others per-thread CPU.".into(),
        };
        ui.painter().text(
            rest.center(),
            Align2::CENTER_CENTER,
            msg,
            theme::ui_font(13.0),
            theme::text_secondary(),
        );
        ui.allocate_rect(full, Sense::hover());
        return;
    }
    let side_w = if rest.width() > 900.0 { SIDE_W } else { 0.0 };
    let main = Rect::from_min_max(rest.min, pos2(rest.right() - side_w, rest.bottom()));
    let chart = Rect::from_min_size(
        main.min + vec2(14.0, 26.0),
        vec2(main.width() - 28.0, CHART_H.min(main.height() * 0.4)),
    );
    ui.painter().text(
        pos2(main.left() + 14.0, main.top() + 13.0),
        Align2::LEFT_CENTER,
        format!("CPU usage · last {WINDOW_S:.0} s"),
        theme::ui_font(12.0),
        theme::text_secondary(),
    );
    cpu_chart(ui, chart, p);
    let table = Rect::from_min_max(pos2(main.left(), chart.bottom() + 12.0), main.max);
    let mut tui = ui.new_child(egui::UiBuilder::new().max_rect(table));
    tui.set_clip_rect(table);
    method_table(&mut tui, p);
    if side_w > 0.0 {
        let side = Rect::from_min_max(pos2(main.right(), rest.top()), rest.max);
        ui.painter().vline(
            side.left() + 0.5,
            side.y_range(),
            Stroke::new(1.0, theme::border()),
        );
        side_panel(ui, side.shrink(14.0), p);
    }
    ui.allocate_rect(full, Sense::hover());
}

fn toolbar(ui: &mut Ui, bar: Rect, state: &AppState, bus: &mut CommandBus) {
    let p = &state.profile;
    ui.painter().hline(
        bar.x_range(),
        bar.bottom() - 0.5,
        Stroke::new(1.0, theme::border()),
    );
    let mut t = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(bar.shrink2(vec2(14.0, 0.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    t.spacing_mut().item_spacing.x = 14.0;
    widgets::text(&mut t, "Profiler", theme::semibold(13.0), theme::accent());
    if !p.target.is_empty() {
        let mode = match p.mode {
            ProfileMode::Jvm => "CPU · methods",
            ProfileMode::Threads => "CPU · threads",
            ProfileMode::Unknown => "CPU",
        };
        widgets::text(
            &mut t,
            format!("{} · {mode}", p.target),
            theme::ui_font(12.0),
            theme::text_secondary(),
        );
    }
    if p.recording {
        let blink = t.input(|i| (i.time * 1.5).fract() < 0.6);
        let color = if blink {
            theme::error()
        } else {
            theme::error().gamma_multiply(0.4)
        };
        widgets::text(
            &mut t,
            format!("● Recording {:.1} s", p.elapsed()),
            theme::ui_font(12.0),
            color,
        );
        t.ctx()
            .request_repaint_after(std::time::Duration::from_millis(200));
        if widgets::button(&mut t, ButtonKind::Secondary, "■ Stop").clicked() {
            act(bus, ProfilerAction::Stop);
        }
    } else {
        let running = state.run.status == RunStatus::Running;
        if running {
            if widgets::button(&mut t, ButtonKind::Secondary, "● Record")
                .on_hover_text("Attach to the running program")
                .clicked()
            {
                act(bus, ProfilerAction::Start);
            }
        } else if widgets::button(&mut t, ButtonKind::Secondary, "▶ Profile")
            .on_hover_text("Run the selected configuration with the profiler")
            .clicked()
        {
            act(bus, ProfilerAction::RunAndProfile);
        }
        if let Some(m) = &p.message {
            widgets::text(&mut t, m, theme::ui_font(12.0), theme::text_dim());
        }
    }
    t.add_enabled_ui(!p.samples.is_empty(), |ui| {
        if widgets::button(ui, ButtonKind::Secondary, "Snapshot")
            .on_hover_text("Save a text report to .daedalus/profiles and open it")
            .clicked()
        {
            act(bus, ProfilerAction::Snapshot);
        }
    });
}

fn cpu_chart(ui: &Ui, r: Rect, p: &ProfileState) {
    let painter = ui.painter();
    painter.rect_filled(r, 4.0, theme::bg_card());
    let now = p.elapsed();
    let from = now - WINDOW_S;
    let pts: Vec<_> = p.samples.iter().filter(|s| s.t >= from).collect();
    let max = pts.iter().map(|s| s.cpu).fold(100.0f32, f32::max);
    for frac in [0.5, 1.0] {
        let y = r.bottom() - r.height() * frac;
        painter.hline(r.x_range(), y, Stroke::new(1.0, theme::border()));
        painter.text(
            pos2(r.left() + 6.0, y + 2.0),
            Align2::LEFT_TOP,
            format!("{:.0}%", max * frac),
            theme::ui_font(10.0),
            theme::text_dim(),
        );
    }
    if pts.len() < 2 {
        return;
    }
    let to_pos = |t: f32, v: f32| {
        pos2(
            r.left() + (t - from) / WINDOW_S * r.width(),
            r.bottom() - (v / max).min(1.0) * (r.height() - 4.0),
        )
    };
    let line: Vec<_> = pts.iter().map(|s| to_pos(s.t, s.cpu)).collect();
    // Filled area under the line, as vertical strips (convex pieces).
    for w in line.windows(2) {
        let quad = vec![
            w[0],
            w[1],
            pos2(w[1].x, r.bottom()),
            pos2(w[0].x, r.bottom()),
        ];
        painter.add(Shape::convex_polygon(
            quad,
            Color32::from_rgba_unmultiplied(0xE0, 0xA4, 0x58, 40),
            Stroke::NONE,
        ));
    }
    painter.add(Shape::line(line, Stroke::new(1.5, theme::accent())));
    if let Some(last) = pts.last() {
        painter.text(
            pos2(r.right() - 6.0, r.top() + 4.0),
            Align2::RIGHT_TOP,
            format!("{:.0}%", last.cpu),
            theme::semibold(12.0),
            theme::text_emphasis(),
        );
    }
}

fn method_table(ui: &mut Ui, p: &ProfileState) {
    let r = ui.max_rect();
    let (head, _) = ui.allocate_exact_size(vec2(r.width(), 26.0), Sense::hover());
    let painter = ui.painter();
    painter.hline(
        head.x_range(),
        head.bottom() - 0.5,
        Stroke::new(1.0, theme::border()),
    );
    let cols = [
        head.right() - 250.0,
        head.right() - 170.0,
        head.right() - 90.0,
    ];
    let first = if p.mode == ProfileMode::Jvm {
        "Method"
    } else {
        "Thread"
    };
    painter.text(
        pos2(head.left() + 14.0, head.center().y),
        Align2::LEFT_CENTER,
        first,
        theme::semibold(12.0),
        theme::text_secondary(),
    );
    for (x, label) in cols.iter().zip(["Self", "Total", "Samples"]) {
        painter.text(
            pos2(x + 70.0, head.center().y),
            Align2::RIGHT_CENTER,
            label,
            theme::semibold(12.0),
            theme::text_secondary(),
        );
    }
    let rows = p.rows();
    let total = p.total() as f32;
    if rows.is_empty() {
        let msg = if p.mode == ProfileMode::Jvm {
            "Waiting for the first stack sample…"
        } else {
            "Waiting for CPU samples…"
        };
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            widgets::text(ui, msg, theme::ui_font(12.0), theme::text_dim());
        });
        return;
    }
    ScrollArea::vertical()
        .id_salt("profiler_rows")
        .auto_shrink(false)
        .show_rows(ui, ROW_H, rows.len().min(500), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for row in &rows[range] {
                let (rr, resp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
                let painter = ui.painter();
                if resp.hovered() {
                    painter.rect_filled(rr, 0.0, theme::hover());
                }
                let self_pct = row.self_samples as f32 * 100.0 / total;
                let total_pct = row.total_samples as f32 * 100.0 / total;
                // Bar behind the name shows the total share.
                let bar_w = (cols[0] - rr.left() - 30.0).max(0.0) * (total_pct / 100.0).min(1.0);
                painter.rect_filled(
                    Rect::from_min_size(
                        pos2(rr.left() + 8.0, rr.top() + 4.0),
                        vec2(bar_w, ROW_H - 8.0),
                    ),
                    3.0,
                    theme::accent().gamma_multiply(0.14),
                );
                painter.text(
                    pos2(rr.left() + 14.0, rr.center().y),
                    Align2::LEFT_CENTER,
                    &row.name,
                    theme::mono(12.5),
                    theme::text_emphasis(),
                );
                let cells = [
                    format!("{self_pct:.0}%"),
                    format!("{total_pct:.0}%"),
                    row.total_samples.to_string(),
                ];
                for (x, v) in cols.iter().zip(cells) {
                    painter.text(
                        pos2(x + 70.0, rr.center().y),
                        Align2::RIGHT_CENTER,
                        v,
                        theme::mono(12.5),
                        theme::text(),
                    );
                }
            }
        });
}

fn side_panel(ui: &mut Ui, r: Rect, p: &ProfileState) {
    let mut s = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(r)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    s.set_clip_rect(r);
    s.spacing_mut().item_spacing.y = 6.0;
    // Memory first: it is one line and must stay visible in a short panel.
    let (label, used, cap) = match p.heap {
        Some((u, c)) => ("Heap", u, c.max(u)),
        None => {
            let rss = p.samples.last().map_or(0.0, |x| x.rss_mb);
            let peak = p.samples.iter().map(|x| x.rss_mb).fold(rss, f32::max);
            ("Memory (resident)", rss, peak.max(1.0))
        }
    };
    let of = if p.heap.is_some() {
        format!("{used:.0} MB of {cap:.0} MB")
    } else {
        format!("{used:.0} MB (peak {cap:.0} MB)")
    };
    s.horizontal(|ui| {
        widgets::text(ui, label, theme::ui_font(12.0), theme::text_secondary());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            widgets::text(ui, of, theme::ui_font(12.0), theme::text());
        });
    });
    let (bar, _) = s.allocate_exact_size(vec2(r.width(), 8.0), Sense::hover());
    s.painter().rect_filled(bar, 4.0, theme::bg_button());
    let filled = Rect::from_min_size(
        bar.min,
        vec2(bar.width() * (used / cap).clamp(0.0, 1.0), bar.height()),
    );
    s.painter().rect_filled(filled, 4.0, theme::success());
    s.add_space(8.0);
    widgets::text(
        &mut s,
        "Hot spot",
        theme::ui_font(12.0),
        theme::text_secondary(),
    );
    let text = p
        .hot_spot()
        .unwrap_or_else(|| "Not enough samples yet.".into());
    ScrollArea::vertical()
        .id_salt("profiler_hot")
        .show(&mut s, |ui| {
            widgets::card(ui, egui::Margin::symmetric(10, 8), |ui| {
                ui.set_width(r.width() - 20.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(text)
                            .font(theme::ui_font(12.5))
                            .color(theme::text()),
                    )
                    .wrap(),
                );
            });
        });
}
