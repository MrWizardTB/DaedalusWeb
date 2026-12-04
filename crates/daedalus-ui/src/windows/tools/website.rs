//! Website tool window (Daedalus Lite): the release being written for a
//! Daedalus site project (title, summary, tagged notes), Release to make it
//! the version the IDEs' update check offers, and the site's commands
//! (install, preview, build, publish) run in a Terminal tab.

use daedalus_core::website::{KINDS, Note, SiteTask};
use daedalus_core::website_state::WebsiteAction;
use daedalus_core::{AppState, Command, CommandBus, WindowId};
use egui::{Align2, Id, Rect, RichText, ScrollArea, Sense, Stroke, Ui, pos2, vec2};

use crate::theme;
use crate::widgets::{self, ButtonKind};

const BAR_H: f32 = 34.0;

fn act(bus: &mut CommandBus, a: WebsiteAction) {
    bus.push(Command::Website(a));
}

/// Text being typed in the window (kept until committed).
#[derive(Clone, Default)]
struct Drafts {
    title: Option<String>,
    summary: Option<String>,
    note: String,
    kind: usize,
    place: String,
    version: String,
}

fn kind_color(kind: &str) -> egui::Color32 {
    match kind {
        "new" => theme::accent(),
        "fixed" => theme::success(),
        "security" => theme::error(),
        _ => theme::info(),
    }
}

pub fn show(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    let full = ui.available_rect_before_wrap();
    let p = ui.painter().clone();
    let bar = Rect::from_min_size(full.min, vec2(full.width(), BAR_H));
    p.rect_filled(bar, 0.0, theme::bg_bar());
    p.hline(
        bar.x_range(),
        bar.bottom() - 0.5,
        Stroke::new(1.0, theme::border()),
    );
    p.text(
        pos2(bar.left() + 12.0, bar.center().y),
        Align2::LEFT_CENTER,
        "Website",
        theme::semibold(13.0),
        theme::accent(),
    );
    let button = |ui: &mut Ui, x: f32, glyph: &str, tip: &str| {
        let r = Rect::from_center_size(pos2(x, bar.center().y), vec2(22.0, 22.0));
        let resp = ui
            .interact(
                r,
                ui.scope_id().with(("website_bar", glyph)),
                Sense::click(),
            )
            .on_hover_text(tip);
        if resp.hovered() {
            ui.painter().rect_filled(r, 3.0, theme::hover());
        }
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            glyph,
            theme::ui_font(13.0),
            theme::text_secondary(),
        );
        resp.clicked()
    };
    if button(ui, bar.right() - 16.0, "–", "Hide") {
        bus.push(Command::CloseWindow(WindowId::Website));
    }
    if button(ui, bar.right() - 42.0, "↻", "Reload from disk") {
        act(bus, WebsiteAction::Reload);
    }

    let body = Rect::from_min_max(pos2(full.left(), bar.bottom()), full.max);
    let mut ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(body.shrink2(vec2(14.0, 10.0)))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    let ui = &mut ui;
    let Some(site) = &state.website.site else {
        let msg = state
            .website
            .problem
            .as_deref()
            .unwrap_or("Open a website project to edit its release notes.");
        ui.add_space(12.0);
        ui.add(
            egui::Label::new(
                RichText::new(msg)
                    .font(theme::ui_font(13.0))
                    .color(theme::text_secondary()),
            )
            .wrap(),
        );
        ui.add_space(8.0);
        widgets::text(
            ui,
            "Start one with File › New Project › Daedalus website, or copy website-next.",
            theme::ui_font(12.0),
            theme::text_dim(),
        );
        return;
    };

    let id = Id::unique("website_drafts").with(&site.dir);
    let mut d: Drafts = ui.data(|m| m.get_temp(id)).unwrap_or_default();
    let width = ui.available_width();

    ScrollArea::vertical()
        .id_salt("website_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            widgets::text(
                ui,
                format!(
                    "Released: {}   ·   {}",
                    site.version(),
                    crate::widgets::elide(
                        ui,
                        &site.dir.display().to_string(),
                        theme::ui_font(12.0),
                        width - 140.0
                    )
                ),
                theme::ui_font(12.0),
                theme::text_dim(),
            );
            ui.add_space(6.0);
            widgets::text(
                ui,
                "Next release",
                theme::semibold(14.0),
                theme::text_emphasis(),
            );

            // Title and summary: saved when the field loses focus.
            for (label, saved, draft, hint) in [
                (
                    "Title",
                    site.title(),
                    &mut d.title,
                    "Input in the Run console",
                ),
                (
                    "Summary",
                    site.summary(),
                    &mut d.summary,
                    "One sentence for the Updates page",
                ),
            ] {
                widgets::field_label(ui, label);
                let current = draft.clone().unwrap_or_else(|| saved.to_string());
                let (changed, resp) = widgets::text_input_sized(
                    ui,
                    ("website", label),
                    &current,
                    vec2(width - 4.0, 30.0),
                    hint,
                    false,
                    false,
                );
                if let Some(s) = changed {
                    *draft = Some(s);
                }
                if resp.lost_focus()
                    && let Some(text) = draft.take()
                    && text.trim() != saved
                {
                    act(
                        bus,
                        if label == "Title" {
                            WebsiteAction::SetTitle(text)
                        } else {
                            WebsiteAction::SetSummary(text)
                        },
                    );
                }
            }

            ui.add_space(6.0);
            let notes = site.notes();
            widgets::field_label(ui, &format!("Notes · {}", notes.len()));
            for (i, n) in notes.iter().enumerate() {
                // Header line: kind (and product), then move / remove.
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let tag = if n.place == "all" {
                        n.kind.clone()
                    } else {
                        format!("{} · {}", n.kind, n.place)
                    };
                    widgets::text(ui, tag, theme::semibold(11.5), kind_color(&n.kind));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        for (glyph, tip, a) in [
                            ("✕", "Remove", WebsiteAction::RemoveNote(i)),
                            (
                                "↓",
                                "Move down",
                                WebsiteAction::MoveNote {
                                    index: i,
                                    up: false,
                                },
                            ),
                            (
                                "↑",
                                "Move up",
                                WebsiteAction::MoveNote { index: i, up: true },
                            ),
                        ] {
                            if ui.small_button(glyph).on_hover_text(tip).clicked() {
                                act(bus, a);
                            }
                        }
                    });
                });
                ui.add(
                    egui::Label::new(
                        RichText::new(&n.text)
                            .font(theme::ui_font(12.5))
                            .color(theme::text()),
                    )
                    .wrap(),
                );
                ui.add_space(4.0);
            }

            // New note.
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let kinds: Vec<(&str, bool)> = KINDS
                    .iter()
                    .enumerate()
                    .map(|(i, k)| (*k, i == d.kind))
                    .collect();
                if let Some(i) =
                    widgets::dropdown(ui, "website_kind", KINDS[d.kind.min(3)], 90.0, &kinds)
                {
                    d.kind = i;
                }
                let places = site.places();
                let place = if d.place.is_empty() {
                    "all"
                } else {
                    d.place.as_str()
                };
                let opts: Vec<(&str, bool)> =
                    places.iter().map(|p| (p.as_str(), p == place)).collect();
                if let Some(i) = widgets::dropdown(ui, "website_place", place, 90.0, &opts) {
                    d.place = places[i].clone();
                }
            });
            let (changed, resp) = widgets::text_input_sized(
                ui,
                "website_note",
                &d.note,
                vec2(width - 4.0, 30.0),
                "What changed, in one line (Enter adds it)",
                false,
                false,
            );
            if let Some(s) = changed {
                d.note = s;
            }
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (widgets::button(ui, ButtonKind::Secondary, "Add note").clicked() || enter)
                && !d.note.trim().is_empty()
            {
                act(
                    bus,
                    WebsiteAction::AddNote(Note {
                        kind: KINDS[d.kind.min(3)].to_string(),
                        place: d.place.clone(),
                        text: std::mem::take(&mut d.note),
                    }),
                );
            }

            ui.add_space(10.0);
            widgets::hairline(ui);
            ui.add_space(6.0);
            widgets::text(ui, "Release", theme::semibold(14.0), theme::text_emphasis());
            ui.horizontal(|ui| {
                if let Some(s) =
                    widgets::text_input(ui, "website_version", &d.version, 110.0, "4.2.0", true)
                {
                    d.version = s;
                }
                let ready = !d.version.trim().is_empty();
                if ui
                    .add_enabled_ui(ready, |ui| {
                        widgets::button(ui, ButtonKind::Accent, "Release")
                    })
                    .inner
                    .on_hover_text(
                        "Date it today and make it the version the IDEs and HUB are offered",
                    )
                    .clicked()
                {
                    act(bus, WebsiteAction::Release(std::mem::take(&mut d.version)));
                }
            });
            widgets::text(
                ui,
                "Upload the release files first: the update check downloads them.",
                theme::ui_font(11.5),
                theme::text_dim(),
            );

            ui.add_space(10.0);
            widgets::hairline(ui);
            ui.add_space(6.0);
            widgets::text(ui, "Site", theme::semibold(14.0), theme::text_emphasis());
            for task in SiteTask::ALL {
                ui.horizontal(|ui| {
                    let kind = if task == SiteTask::Publish {
                        ButtonKind::Accent
                    } else {
                        ButtonKind::Secondary
                    };
                    if widgets::button_sized(ui, kind, task.label(), Some(140.0), 28.0)
                        .on_hover_text(task.command())
                        .clicked()
                    {
                        act(bus, WebsiteAction::Run(task));
                    }
                    widgets::text(ui, task.hint(), theme::ui_font(11.5), theme::text_dim());
                });
            }
            if !site.released().is_empty() {
                ui.add_space(10.0);
                widgets::field_label(ui, "Released");
                for (v, t) in site.released().iter().take(6) {
                    widgets::text(
                        ui,
                        format!("{v}  ·  {t}"),
                        theme::ui_font(12.0),
                        theme::text_secondary(),
                    );
                }
            }
        });
    ui.data_mut(|m| m.insert_temp(id, d));
}
