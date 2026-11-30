//! Welcome screen: start actions on the left, searchable recent projects on
//! the right, tip cards at the bottom (Welcome artboard).

use daedalus_core::config::unix_now;
use daedalus_core::settings::SettingsPage;
use daedalus_core::welcome::{self, RecentEntry};
use daedalus_core::{AppState, BrowsePurpose, Command, CommandBus, WindowId};
use egui::{Align, Align2, Color32, Layout, Rect, ScrollArea, Sense, Stroke, Ui, pos2, vec2};

use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, ButtonKind};

const LEFT_W: f32 = 340.0;
const ROW_H: f32 = 64.0;

/// Avatar fills from the artboard (blue, green, brown) plus two more.
const AVATARS: [Color32; 5] = [
    Color32::from_rgb(0x2E, 0x43, 0x6E),
    Color32::from_rgb(0x3A, 0x4D, 0x3F),
    Color32::from_rgb(0x4A, 0x3B, 0x2E),
    Color32::from_rgb(0x4A, 0x2E, 0x44),
    Color32::from_rgb(0x2E, 0x4A, 0x4A),
];

pub fn show(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    egui::CentralPanel::no_frame().show(ui, |ui| {
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, theme::bg_editor());
        let left = Rect::from_min_size(
            full.min,
            vec2(LEFT_W.min(full.width() * 0.4), full.height()),
        );
        let right = Rect::from_min_max(pos2(left.right() + 1.0, full.top()), full.max);
        paint_hero(ui, right);
        ui.painter().rect_filled(left, 0.0, theme::bg_bar());
        ui.painter().vline(
            left.right() + 0.5,
            left.y_range(),
            Stroke::new(1.0, theme::border()),
        );
        let mut lui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(left.shrink2(vec2(36.0, 56.0)))
                .layout(Layout::top_down(Align::Min)),
        );
        left_column(&mut lui, state, bus);
        let pad = if right.width() > 700.0 { 56.0 } else { 32.0 };
        let mut rui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(right.shrink2(vec2(pad, 56.0)))
                .layout(Layout::top_down(Align::Min)),
        );
        right_column(&mut rui, state, bus);
    });
}

/// The edition's brand image (brand/hero.png, a 16-colour duotone), drawn
/// dimmed behind the recent projects so it reads as texture, not content.
fn paint_hero(ui: &Ui, rect: Rect) {
    const HERO: &[u8] = include_bytes!("../../../assets/brand/hero.png");
    let id = egui::Id::unique("daedalus_welcome_hero");
    // Decoded once; `None` is cached too, so a bad image costs one try.
    let cached = ui
        .ctx()
        .data(|d| d.get_temp::<Option<egui::TextureHandle>>(id));
    let tex = cached.unwrap_or_else(|| {
        let tex = resvg::tiny_skia::Pixmap::decode_png(HERO).ok().map(|px| {
            let img = egui::ColorImage::from_rgba_premultiplied(
                [px.width() as usize, px.height() as usize],
                px.data(),
            );
            ui.ctx()
                .load_texture("welcome-hero", img, Default::default())
        });
        ui.ctx().data_mut(|d| d.insert_temp(id, tex.clone()));
        tex
    });
    let Some(tex) = tex else { return };
    // Cover: fill the rect, cropping the image's overflow evenly.
    let [w, h] = tex.size().map(|v| v as f32);
    let (rw, rh) = (rect.width() / w, rect.height() / h);
    let uv = if rw > rh {
        let v = rh / rw;
        Rect::from_min_max(pos2(0.0, (1.0 - v) / 2.0), pos2(1.0, (1.0 + v) / 2.0))
    } else {
        let u = rw / rh;
        Rect::from_min_max(pos2((1.0 - u) / 2.0, 0.0), pos2((1.0 + u) / 2.0, 1.0))
    };
    ui.painter()
        .image(tex.id(), rect, uv, Color32::from_gray(HERO_DIM));
    // Light themes: a pale wash over the dark duotone, so dark headings and
    // the white cards on top stay readable.
    if !theme::current().dark {
        let bg = theme::bg_editor();
        ui.painter().rect_filled(
            rect,
            0.0,
            Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), 214),
        );
    }
}

/// Brightness the hero image is drawn at (0–255).
const HERO_DIM: u8 = 72;

fn left_column(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    let area = ui.max_rect();
    // Logo, then the product name and summary at the column's full width,
    // so long names ("Daedalus C/C++ & Assembly") wrap instead of running
    // into the projects panel.
    ui.set_max_width(area.width());
    let (r, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
    ui.painter()
        .rect_filled(r.shrink(3.7), 7.0, theme::bg_editor());
    icons::paint(ui.painter(), r, Icon::Logo, theme::accent());
    ui.add_space(12.0);
    ui.spacing_mut().item_spacing.y = 4.0;
    ui.add(
        egui::Label::new(
            egui::RichText::new(daedalus_core::edition::PRODUCT_NAME)
                .font(theme::semibold(20.0))
                .color(theme::text_emphasis()),
        )
        .selectable(false)
        .wrap_mode(egui::TextWrapMode::Wrap),
    );
    let summary = daedalus_core::edition::current()
        .map_or("An IDE for every language, with nothing to download", |e| {
            e.summary
        });
    ui.add(
        egui::Label::new(
            egui::RichText::new(summary)
                .font(theme::ui_font(12.0))
                .color(theme::text_secondary()),
        )
        .selectable(false)
        .wrap_mode(egui::TextWrapMode::Wrap),
    );
    ui.add_space(32.0);
    let w = area.width();
    ui.spacing_mut().item_spacing.y = 10.0;
    let open_key = egui::KeyboardShortcut::new(egui::Modifiers::CTRL, egui::Key::O);
    let buttons: [(
        &str,
        ButtonKind,
        Option<Command>,
        Option<egui::KeyboardShortcut>,
    ); 4] = [
        (
            "New Project",
            ButtonKind::Accent,
            Some(Command::NewProject),
            crate::actions::window_shortcut(WindowId::NewProject),
        ),
        (
            "Open",
            ButtonKind::Secondary,
            Some(Command::OpenProjectDialog),
            Some(open_key),
        ),
        (
            "Clone from VCS",
            ButtonKind::Secondary,
            Some(Command::Vcs(daedalus_core::VcsAction::CloneOpen)),
            None,
        ),
        (
            "Import Gradle project",
            ButtonKind::Secondary,
            Some(Command::BrowseFolder(BrowsePurpose::OpenProject)),
            None,
        ),
    ];
    // Gradle import only where the Gradle tool window exists (Java, all-languages).
    let gradle = WindowId::Gradle.in_edition();
    for (label, kind, cmd, key) in buttons {
        if label == "Import Gradle project" && !gradle {
            continue;
        }
        let enabled = cmd.is_some();
        let resp = ui
            .add_enabled_ui(enabled, |ui| {
                widgets::button_sized(ui, kind, label, Some(w), 36.0)
            })
            .inner;
        // Shortcut hint, right-aligned inside the button.
        if let Some(key) = key {
            let hint = ui.ctx().format_shortcut(&key);
            let color = match kind {
                ButtonKind::Accent => theme::on_accent().gamma_multiply(0.7),
                _ => theme::text_secondary(),
            };
            ui.painter().text(
                pos2(resp.rect.right() - 14.0, resp.rect.center().y),
                Align2::RIGHT_CENTER,
                hint,
                theme::ui_font(12.0),
                color,
            );
        }
        if resp.clicked()
            && let Some(cmd) = cmd
        {
            bus.push(cmd);
        }
    }

    // Bottom: links, a way back to the open project, and the last error.
    let mut bottom = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(area)
            .layout(Layout::bottom_up(Align::Min)),
    );
    bottom.spacing_mut().item_spacing.y = 8.0;
    if widgets::link(&mut bottom, "Plugin marketplace").clicked() {
        bus.push(Command::ShowWindow(WindowId::Plugins));
    }
    if widgets::link(&mut bottom, "Keymap cheat sheet").clicked() {
        bus.push(Command::ShowSettingsPage(SettingsPage::Keymap));
    }
    if widgets::link(&mut bottom, "Learn the workspace").clicked() {
        bus.push(Command::ShowWindow(WindowId::SearchEverywhere));
    }
    if !state.project.name.is_empty() {
        bottom.add_space(12.0);
        let label = format!("← Back to {}", state.project.name);
        if widgets::button_sized(&mut bottom, ButtonKind::Secondary, &label, Some(w), 32.0)
            .clicked()
        {
            bus.push(Command::CloseWindow(WindowId::Welcome));
        }
    }
    if state.status.error && !state.status.activity.is_empty() {
        bottom.add_space(12.0);
        bottom.add(
            egui::Label::new(
                egui::RichText::new(&state.status.activity)
                    .font(theme::ui_font(12.0))
                    .color(theme::error()),
            )
            .wrap(),
        );
    }
}

fn right_column(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    let area = ui.max_rect();
    let mut open_first = false;
    ui.horizontal(|ui| {
        widgets::text(
            ui,
            "Recent projects",
            theme::semibold(18.0),
            theme::text_emphasis(),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (changed, resp) = widgets::text_input_sized(
                ui,
                "welcome_search",
                &state.welcome_ui.filter,
                vec2(240.0f32.min(ui.available_width()), 30.0),
                "Search projects",
                false,
                false,
            );
            if let Some(f) = changed {
                bus.push(Command::SetWelcomeFilter(f));
            }
            open_first = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        });
    });
    ui.add_space(24.0);

    let cards_h = 116.0;
    let entries: Vec<&RecentEntry> = state.welcome_ui.visible().collect();
    if open_first && let Some(e) = entries.first() {
        bus.push(Command::OpenProject(e.path.clone()));
    }
    let list_max = (area.bottom() - ui.cursor().top() - cards_h - 24.0).max(ROW_H);
    if entries.is_empty() {
        let msg = if state.welcome_ui.entries.is_empty() {
            "No recent projects yet. Create a new project or open a folder."
        } else {
            "No recent projects match the search."
        };
        widgets::text(ui, msg, theme::ui_font(13.0), theme::text_secondary());
    } else {
        let list_h = (entries.len() as f32 * ROW_H + 2.0).min(list_max);
        let (outer, _) = ui.allocate_exact_size(vec2(ui.available_width(), list_h), Sense::hover());
        // Solid card under the rows: the hero image must not show through.
        ui.painter().rect_filled(outer, 8.0, theme::bg_card());
        let mut list = ui.new_child(egui::UiBuilder::new().max_rect(outer.shrink(1.0)));
        list.set_clip_rect(outer.shrink(1.0));
        list.spacing_mut().item_spacing.y = 0.0;
        let now = unix_now();
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        let marks = welcome::distinct_initials(&names);
        ScrollArea::vertical().auto_shrink(false).show_rows(
            &mut list,
            ROW_H,
            entries.len(),
            |ui, range| {
                for i in range {
                    let last = i + 1 == entries.len();
                    project_row(ui, entries[i], &marks[i], last, now, bus);
                }
            },
        );
        ui.painter().rect_stroke(
            outer,
            8.0,
            Stroke::new(1.0, theme::border()),
            egui::StrokeKind::Inside,
        );
    }

    // Tip cards pinned to the bottom.
    let cards = Rect::from_min_max(pos2(area.left(), area.bottom() - cards_h), area.max);
    let two = cards.width() >= 2.0 * 260.0 + 16.0;
    let card_w = if two {
        (cards.width() - 16.0) / 2.0
    } else {
        cards.width()
    };
    let first = Rect::from_min_size(cards.min, vec2(card_w, cards_h));
    tip_card(ui, first, "Tip: Search Everywhere", |ui| {
        tip_text(
            ui,
            &[
                ("Press ", false),
                ("Shift Shift", true),
                (" to find any file, class, action or setting.", false),
            ],
        );
    });
    if two {
        let second = Rect::from_min_size(
            pos2(first.right() + 16.0, cards.top()),
            vec2(card_w, cards_h),
        );
        tip_card(ui, second, "Language Servers", |ui| {
            tip_text(
                ui,
                &[
                    (
                        "Daedalus Basic serves every language. Servers you installed that only read your files are used automatically. Press ",
                        false,
                    ),
                    (find_usages_key(), true),
                    (" on a name to see its usages.", false),
                ],
            );
            if widgets::link(ui, "Configure language servers").clicked() {
                bus.push(Command::ShowSettingsPage(SettingsPage::LanguageServers));
            }
        });
    }
}

/// One wrapped paragraph; `true` parts are drawn as keys.
/// The Find Usages shortcut as the menus show it.
fn find_usages_key() -> &'static str {
    if cfg!(target_os = "linux") {
        "Alt+Shift+7"
    } else {
        "Alt+F7"
    }
}

fn tip_text(ui: &mut Ui, parts: &[(&str, bool)]) {
    let mut job = egui::text::LayoutJob::default();
    for (text, key) in parts {
        let format = if *key {
            egui::TextFormat {
                font_id: theme::mono(12.0),
                color: theme::text_emphasis(),
                background: theme::bg_button(),
                ..Default::default()
            }
        } else {
            egui::TextFormat {
                font_id: theme::ui_font(13.0),
                color: theme::text_secondary(),
                ..Default::default()
            }
        };
        let text = if *key {
            format!("\u{2009}{text}\u{2009}")
        } else {
            (*text).to_owned()
        };
        job.append(&text, 0.0, format);
    }
    job.wrap.max_width = ui.available_width();
    ui.add(egui::Label::new(job).selectable(false));
}

fn tip_card(ui: &mut Ui, rect: Rect, title: &str, body: impl FnOnce(&mut Ui)) {
    ui.painter().rect(
        rect,
        8.0,
        theme::bg_card(),
        Stroke::new(1.0, theme::border()),
        egui::StrokeKind::Inside,
    );
    let mut c = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink(16.0))
            .layout(Layout::top_down(Align::Min)),
    );
    c.spacing_mut().item_spacing.y = 6.0;
    widgets::text(&mut c, title, theme::semibold(13.0), theme::text_emphasis());
    body(&mut c);
}

fn project_row(
    ui: &mut Ui,
    e: &RecentEntry,
    mark: &str,
    last: bool,
    now: u64,
    bus: &mut CommandBus,
) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, 0.0, theme::hover());
    }
    if !last {
        p.hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            Stroke::new(1.0, theme::border()),
        );
    }
    let avatar = Rect::from_min_size(
        pos2(rect.left() + 16.0, rect.center().y - 18.0),
        vec2(36.0, 36.0),
    );
    let fill = AVATARS[welcome::avatar_index(&e.path, AVATARS.len())];
    p.rect_filled(
        avatar,
        7.0,
        if e.missing { theme::bg_button() } else { fill },
    );
    p.text(
        avatar.center(),
        Align2::CENTER_CENTER,
        mark,
        theme::semibold(13.0),
        theme::text_emphasis(),
    );

    // Right side: age, then branch.
    let age = welcome::relative_time(now, e.opened_at);
    let age_rect = p.text(
        pos2(rect.right() - 16.0, rect.center().y),
        Align2::RIGHT_CENTER,
        &age,
        theme::ui_font(12.0),
        theme::text_dim(),
    );
    let mut text_right = rect.right() - 16.0 - 90.0f32.max(age_rect.width()) - 14.0;
    if let Some(b) = &e.branch {
        let r = p.text(
            pos2(text_right, rect.center().y),
            Align2::RIGHT_CENTER,
            b,
            theme::ui_font(12.0),
            theme::success(),
        );
        text_right = r.left() - 14.0;
    }
    let x = avatar.right() + 14.0;
    let clip = Rect::from_min_max(pos2(x, rect.top()), pos2(text_right, rect.bottom()));
    let tp = p.with_clip_rect(clip.intersect(p.clip_rect()));
    tp.text(
        pos2(x, rect.center().y - 9.0),
        Align2::LEFT_CENTER,
        &e.name,
        theme::semibold(13.0),
        if e.missing {
            theme::text_secondary()
        } else {
            theme::text_emphasis()
        },
    );
    let sub = format!("{} · {}", daedalus_core::project::tilde(&e.path), e.detail);
    tp.text(
        pos2(x, rect.center().y + 9.0),
        Align2::LEFT_CENTER,
        sub,
        theme::ui_font(12.0),
        if e.missing {
            theme::error()
        } else {
            theme::text_dim()
        },
    );

    let resp = resp.on_hover_text(e.path.display().to_string());
    resp.context_menu(|ui| {
        if ui.button("Open").clicked() {
            bus.push(Command::OpenProject(e.path.clone()));
            ui.close();
        }
        if ui.button("Remove from Recent Projects").clicked() {
            bus.push(Command::RemoveRecent(e.path.clone()));
            ui.close();
        }
    });
    if resp.clicked() {
        bus.push(Command::OpenProject(e.path.clone()));
    }
}
