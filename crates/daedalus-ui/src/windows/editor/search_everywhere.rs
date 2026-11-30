//! Search Everywhere (Shift Shift): fuzzy search across classes, symbols,
//! files, actions and settings, with category chips and keyboard navigation.
//!
//! The query, category, selection and result cache are transient widget
//! state kept in egui memory; activating a result pushes its command.

use std::sync::Arc;

use daedalus_core::search::{self, Candidate, Category, Ranked, Target};
use daedalus_core::{AppState, Command, CommandBus, WindowId};
use egui::text::LayoutJob;
use egui::{
    Align, Align2, Color32, Frame, Id, Key, Layout, Modifiers, ScrollArea, Sense, Stroke,
    TextFormat, Ui, pos2, vec2,
};

use crate::actions;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets;

const WIDTH: f32 = 720.0;
const ROW_H: f32 = 32.0;
const VISIBLE_ROWS: f32 = 9.5;
const LIMIT: usize = 200;

#[derive(Clone, Default)]
struct SearchState {
    query: String,
    category_index: usize,
    selected: usize,
    /// (query, category index, index generation) the cached results belong to.
    cache_key: Option<(String, usize, usize)>,
    results: Arc<Vec<Ranked>>,
    /// Results changed: scroll the list back to the top.
    scroll_top: bool,
}

fn category(st: &SearchState) -> Category {
    Category::ALL[st.category_index % Category::ALL.len()]
}

/// A cheap fingerprint of the searchable data.
fn generation(state: &AppState) -> usize {
    state.index.files.len() * 31 + state.index.symbols.len() * 7 + state.editors.len()
}

fn action_candidates() -> Vec<Candidate> {
    actions::all_actions()
        .into_iter()
        .map(|a| {
            let keys = a
                .shortcut
                .map(|s| s.format(&egui::ModifierNames::NAMES, false))
                .or(a.shortcut_hint.map(str::to_owned));
            Candidate {
                category: Category::Actions,
                badge: 'A',
                label: a.label.trim_end_matches('…').to_owned(),
                detail: match keys {
                    Some(k) => format!("Action · {k}"),
                    None => "Action".into(),
                },
                target: Target::Command(a.command),
            }
        })
        .collect()
}

/// Shown before anything is typed: open files, then actions.
fn empty_query_candidates(state: &AppState) -> Vec<Candidate> {
    let mut out: Vec<Candidate> = state
        .editors
        .iter()
        .filter_map(|t| {
            let path = t.path.clone()?;
            Some(Candidate {
                category: Category::Files,
                badge: 'F',
                label: t.title.clone(),
                detail: "File · open in editor".into(),
                target: Target::File(path),
            })
        })
        .collect();
    out.extend(action_candidates());
    out
}

fn refresh(st: &mut SearchState, state: &AppState) {
    let key = (st.query.clone(), st.category_index, generation(state));
    if st.cache_key.as_ref() == Some(&key) {
        return;
    }
    let candidates = if st.query.trim().is_empty() {
        empty_query_candidates(state)
    } else {
        let mut c = state.search_candidates();
        c.extend(action_candidates());
        c
    };
    st.results = Arc::new(search::rank(&st.query, &candidates, category(st), LIMIT));
    st.selected = 0;
    st.scroll_top = true;
    st.cache_key = Some(key);
}

fn badge_color(badge: char) -> Color32 {
    match badge {
        'C' => theme::syntax::keyword(),
        'f' => theme::syntax::function(),
        'F' => theme::success(),
        'A' => theme::accent(),
        _ => theme::text_secondary(),
    }
}

pub fn show(ctx: &egui::Context, state: &AppState, bus: &mut CommandBus) {
    let id = Id::unique("search_everywhere");
    let mut st: SearchState = ctx.data(|d| d.get_temp(id)).unwrap_or_default();

    // Keys the text field would otherwise swallow.
    let (up, down, tab, shift_tab, enter) = ctx.input_mut(|i| {
        (
            i.consume_key(Modifiers::NONE, Key::ArrowUp),
            i.consume_key(Modifiers::NONE, Key::ArrowDown),
            i.consume_key(Modifiers::NONE, Key::Tab),
            i.consume_key(Modifiers::SHIFT, Key::Tab),
            i.consume_key(Modifiers::NONE, Key::Enter)
                || i.consume_key(Modifiers::COMMAND, Key::Enter),
        )
    });
    if tab {
        st.category_index = (st.category_index + 1) % Category::ALL.len();
    }
    if shift_tab {
        st.category_index = (st.category_index + Category::ALL.len() - 1) % Category::ALL.len();
    }
    refresh(&mut st, state);
    let n = st.results.len();
    if n > 0 {
        if down {
            st.selected = (st.selected + 1) % n;
        }
        if up {
            st.selected = (st.selected + n - 1) % n;
        }
    }
    let mut activate: Option<usize> = enter.then_some(st.selected).filter(|&i| i < n);

    let area =
        egui::Modal::default_area(id.with("area")).anchor(Align2::CENTER_TOP, vec2(0.0, 80.0));
    let modal = egui::Modal::new(id.with("modal"))
        .area(area)
        .backdrop_color(Color32::from_black_alpha(90))
        .frame(
            Frame::new()
                .fill(theme::bg_bar())
                .stroke(Stroke::new(1.0, theme::border_input()))
                .corner_radius(10)
                .shadow(egui::epaint::Shadow {
                    offset: [0, 24],
                    blur: 70,
                    spread: 0,
                    color: Color32::from_black_alpha(128),
                }),
        )
        .show(ctx, |ui| {
            let width = WIDTH.min(ctx.content_rect().width() - 32.0);
            ui.set_width(width);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            header(ui, &mut st, width);
            chips(ui, &mut st);
            refresh(&mut st, state);
            let scroll_top = std::mem::take(&mut st.scroll_top);
            if let Some(i) = results(ui, &st, width, up || down, scroll_top) {
                activate = Some(i);
            }
            footer(ui, width);
        });

    let mut close = modal.should_close();
    if let Some(i) = activate
        && let Some(r) = st.results.get(i)
    {
        bus.push(r.candidate.target.clone().into_command());
        close = true;
    }
    if close {
        bus.push(Command::CloseWindow(WindowId::SearchEverywhere));
        ctx.data_mut(|d| d.remove::<SearchState>(id));
    } else {
        ctx.data_mut(|d| d.insert_temp(id, st));
    }
}

fn separator(ui: &mut Ui, width: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
    ui.painter()
        .hline(r.x_range(), r.center().y, Stroke::new(1.0, theme::border()));
}

fn header(ui: &mut Ui, st: &mut SearchState, width: f32) {
    ui.allocate_ui_with_layout(
        vec2(width, 48.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_min_size(vec2(width, 48.0));
            ui.add_space(14.0);
            let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
            icons::paint(ui.painter(), r, Icon::Search, theme::text_secondary());
            ui.add_space(10.0);
            let right_w = 190.0;
            let edit = egui::TextEdit::singleline(&mut st.query)
                .font(theme::ui_font(15.0))
                .text_color(theme::text_emphasis())
                .hint_text("Type to search classes, files, symbols, actions, settings")
                .frame(egui::Frame::NONE)
                .desired_width(ui.available_width() - right_w);
            let resp = ui.add(edit);
            resp.request_focus();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(14.0);
                widgets::kbd(ui, "Esc");
                ui.add_space(10.0);
                widgets::text(
                    ui,
                    "Search Everywhere",
                    theme::ui_font(13.0),
                    theme::text_dim(),
                );
                ui.add_space(8.0);
                let (r, _) = ui.allocate_exact_size(vec2(1.0, 18.0), Sense::hover());
                ui.painter().rect_filled(r, 0.0, theme::border_input());
            });
        },
    );
    separator(ui, width);
}

fn chips(ui: &mut Ui, st: &mut SearchState) {
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (i, c) in Category::ALL.iter().enumerate() {
                    if widgets::filter_chip(ui, c.title(), i == st.category_index)
                        .on_hover_text("Tab / Shift+Tab switches category")
                        .clicked()
                    {
                        st.category_index = i;
                    }
                }
            });
        });
    separator(ui, ui.min_rect().width());
}

/// Draws the result list; returns a clicked row.
fn results(
    ui: &mut Ui,
    st: &SearchState,
    width: f32,
    keyboard_moved: bool,
    scroll_top: bool,
) -> Option<usize> {
    let mut clicked = None;
    let list_h = ROW_H * VISIBLE_ROWS;
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(0, 6))
        .show(ui, |ui| {
            ui.set_min_size(vec2(width, list_h));
            if st.results.is_empty() {
                let (r, _) = ui.allocate_exact_size(vec2(width, list_h), Sense::hover());
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    if st.query.trim().is_empty() {
                        "Nothing to show yet"
                    } else {
                        "Nothing found"
                    },
                    theme::ui_font(13.0),
                    theme::text_dim(),
                );
                return;
            }
            let mut area = ScrollArea::vertical();
            if scroll_top {
                area = area.vertical_scroll_offset(0.0);
            }
            area.max_height(list_h)
                .auto_shrink([false, false])
                .show_rows(ui, ROW_H, st.results.len(), |ui, range| {
                    for i in range {
                        let r = &st.results[i];
                        let (rect, resp) =
                            ui.allocate_exact_size(vec2(width, ROW_H), Sense::click());
                        let selected = i == st.selected;
                        if selected {
                            ui.painter().rect_filled(rect, 0.0, theme::selection());
                            if keyboard_moved {
                                ui.scroll_to_rect(rect, None);
                            }
                        } else if resp.hovered() {
                            ui.painter().rect_filled(rect, 0.0, theme::hover());
                        }
                        row(ui, rect, r, selected);
                        if resp.clicked() {
                            clicked = Some(i);
                        }
                    }
                });
        });
    separator(ui, width);
    clicked
}

fn row(ui: &Ui, rect: egui::Rect, r: &Ranked, selected: bool) {
    let p = ui.painter();
    let c = &r.candidate;
    let cy = rect.center().y;
    p.text(
        pos2(rect.left() + 16.0, cy),
        Align2::CENTER_CENTER,
        c.badge.to_string(),
        theme::semibold(13.0),
        badge_color(c.badge),
    );
    // Detail first, so the label can be clipped before it.
    let detail = p.text(
        pos2(rect.right() - 12.0, cy),
        Align2::RIGHT_CENTER,
        &c.detail,
        theme::ui_font(12.0),
        theme::text_dim(),
    );
    let base = if selected {
        theme::text_emphasis()
    } else {
        theme::text()
    };
    let mut job = LayoutJob::default();
    for (i, ch) in c.label.chars().enumerate() {
        let hit = r.matched.positions.contains(&i);
        let fmt = if hit {
            TextFormat::simple(theme::semibold(13.0), theme::text_emphasis())
        } else {
            TextFormat::simple(theme::ui_font(13.0), base)
        };
        job.append(&ch.to_string(), 0.0, fmt);
    }
    let galley = p.layout_job(job);
    let label_left = rect.left() + 32.0;
    let clip = egui::Rect::from_min_max(
        pos2(label_left, rect.top()),
        pos2(detail.left() - 12.0, rect.bottom()),
    );
    p.with_clip_rect(clip.intersect(p.clip_rect())).galley(
        pos2(label_left, cy - galley.size().y / 2.0),
        galley,
        base,
    );
}

fn footer(ui: &mut Ui, width: f32) {
    ui.allocate_ui_with_layout(
        vec2(width, 34.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_min_size(vec2(width, 34.0));
            ui.add_space(14.0);
            let small = theme::ui_font(12.0);
            widgets::text(
                ui,
                "↑↓ to navigate · Enter to open",
                small.clone(),
                theme::text_dim(),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(14.0);
                widgets::text(ui, "Tab switches category", small, theme::text_dim());
            });
        },
    );
}
