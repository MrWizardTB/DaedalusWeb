//! Tabbed code editor: tab strip, line-number gutter, virtualised text area
//! and minimap. Reads [`AppState`], emits [`Command`]s.
//!
//! Only the visible lines are laid out each frame, so the cost of a frame does
//! not depend on file length.

use daedalus_core::intellisense::ItemKind;
use daedalus_core::lsp::{self, Diagnostic, Severity};
use daedalus_core::state::EditorTab;
use daedalus_core::syntax::Highlight;
use daedalus_core::{
    AppState, Command, CommandBus, EditorAction, InsightAction, LineCol, TextBuffer,
};
use egui::{
    Align2, Color32, Id, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2,
    text::LayoutJob, vec2,
};
use ropey::RopeSlice;

use crate::icons::{self, Icon};
use crate::theme::{self, EDITOR_FONT_SIZE as FONT_SIZE, EDITOR_LINE_HEIGHT as LH};
use crate::widgets;

const PAD_TOP: f32 = 12.0;
const PAD_LEFT: f32 = 16.0;
const TAB_WIDTH: usize = 4;
const TAB_STRIP_H: f32 = 34.0;
const MINIMAP_W: f32 = 72.0;
const CURRENT_LINE: Color32 = Color32::from_rgb(0x26, 0x28, 0x2E);
/// Background of the line the debugger is paused on.
const CRUMB_H: f32 = 24.0;
const INDENT_GUIDE: Color32 = Color32::from_rgba_premultiplied(18, 18, 20, 18);
const BRACKET_BG: Color32 = Color32::from_rgb(0x2F, 0x3A, 0x45);
const BRACKET_BORDER: Color32 = Color32::from_rgb(0x5A, 0x6E, 0x82);
const PAUSED_LINE: Color32 = Color32::from_rgb(0x2D, 0x43, 0x5E);

pub fn show(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    tab_strip(ui, state, bus);
    let Some(active) = state.active_editor else {
        empty_editor(ui, bus);
        return;
    };
    let tab = &state.editors[active];
    breadcrumbs(ui, state, tab, bus);
    install_banner(ui, state, bus);
    let modal_open = state.dialog.is_some()
        || state.search_open
        || state.open_dialog.is_some()
        || state.pending_close.is_some()
        || state.pending_quit;
    let opts = ViewOptions {
        minimap: state.config.editor.show_minimap,
        current_line: state.config.editor.highlight_current_line,
        take_focus: !modal_open,
    };
    let diags: &[Diagnostic] = tab
        .path
        .as_ref()
        .and_then(|p| state.problems.by_file.get(p))
        .map_or(&[], Vec::as_slice);
    code_area(ui, active, tab, diags, opts, state, bus);
}

/// Path and enclosing symbols of the caret: `crates › core › src › lib.rs › impl A › fn one`.
/// Symbols are clickable and jump to their first line; when the bar is too
/// narrow the leading folders are dropped first.
fn breadcrumbs(ui: &mut Ui, state: &AppState, tab: &EditorTab, bus: &mut CommandBus) {
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), CRUMB_H), Sense::hover());
    let p = ui.painter_at(bar);
    p.rect_filled(bar, 0.0, theme::BG_EDITOR);
    p.hline(
        bar.x_range(),
        bar.bottom() - 0.5,
        Stroke::new(1.0, theme::BORDER),
    );
    // (label, jump line for symbols)
    let mut parts: Vec<(String, Option<usize>)> = Vec::new();
    match &tab.path {
        Some(path) => {
            let root = state.project.root.as_deref();
            let rel = root.and_then(|r| path.strip_prefix(r).ok());
            if let (Some(r), Some(_)) = (root, rel) {
                let name = r.file_name().unwrap_or_default().to_string_lossy();
                parts.push((name.into_owned(), None));
            }
            for c in rel.unwrap_or(path).components() {
                let s = c.as_os_str().to_string_lossy();
                if s != "/" {
                    parts.push((s.into_owned(), None));
                }
            }
        }
        None => parts.push((tab.title.clone(), None)),
    }
    if let Some((_, members)) = crate::windows::structure::members_of(ui, state) {
        let line = tab.buffer.cursor_line_col().line;
        for m in daedalus_core::outline::enclosing(&members, line) {
            parts.push((m.name.clone(), Some(m.line)));
        }
    }
    let font = theme::ui_font(12.0);
    let sep_w = 18.0;
    let widths: Vec<f32> = parts
        .iter()
        .map(|(s, _)| {
            ui.fonts_mut(|f| f.layout_no_wrap(s.clone(), font.clone(), theme::TEXT).size().x)
        })
        .collect();
    let avail = bar.width() - 24.0;
    let mut start = 0;
    let total = |from: usize| widths[from..].iter().sum::<f32>() + sep_w * (widths.len() - from) as f32;
    while start + 1 < parts.len() && total(start) > avail {
        start += 1;
    }
    let mut x = bar.left() + 12.0;
    let cy = bar.center().y;
    if start > 0 {
        let r = p.text(pos2(x, cy), Align2::LEFT_CENTER, "…", font.clone(), theme::TEXT_SECONDARY);
        x = r.right() + 4.0;
    }
    let last = parts.len() - 1;
    for (i, (label, jump)) in parts.iter().enumerate().skip(start) {
        let color = if i == last {
            theme::TEXT_EMPHASIS
        } else if jump.is_some() {
            theme::TEXT
        } else {
            theme::TEXT_SECONDARY
        };
        let r = p.text(pos2(x, cy), Align2::LEFT_CENTER, label, font.clone(), color);
        if let Some(line) = *jump {
            let resp = ui
                .interact(r.expand(2.0), Id::unique(("crumb", i)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.hovered() {
                p.hline(r.x_range(), r.bottom(), Stroke::new(1.0, color));
            }
            if resp.clicked() {
                bus.push(Command::StructureView(
                    daedalus_core::StructureViewAction::Jump(line),
                ));
            }
        }
        x = r.right();
        if i != last {
            p.text(
                pos2(x + sep_w / 2.0, cy),
                Align2::CENTER_CENTER,
                "›",
                font.clone(),
                theme::syntax::COMMENT,
            );
            x += sep_w;
        }
    }
}

/// Bar above the code when the file's language server is missing: one
/// click installs it in the background (as IntelliJ's "plugin supporting
/// this file type" bar does), then IntelliSense starts by itself.
fn install_banner(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    use daedalus_core::state::ServerPhase;
    let Some((lang, phase)) = state.install_banner() else {
        return;
    };
    let recipe = daedalus_core::servers::recipe(lang);
    let (outer, _) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::hover());
    let rect = outer.shrink2(vec2(10.0, 4.0));
    let p = ui.painter_at(outer);
    let edge = match phase {
        ServerPhase::Missing(why) if why.starts_with("install failed") => theme::ERROR,
        _ => theme::ACCENT,
    };
    p.rect(
        rect,
        6.0,
        theme::BG_CARD,
        Stroke::new(1.0, theme::BORDER_INPUT),
        egui::StrokeKind::Inside,
    );
    p.rect_filled(
        Rect::from_min_max(rect.min + vec2(1.0, 6.0), pos2(rect.left() + 4.0, rect.bottom() - 6.0)),
        1.5,
        edge,
    );
    if !matches!(phase, ServerPhase::Installing(_)) {
        icons::paint(
            &p,
            icons::icon_rect(pos2(rect.left() + 20.0, rect.center().y), 15.0),
            Icon::Intellisense,
            edge,
        );
    }
    let mut b = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(vec2(12.0, 0.0)).with_min_x(rect.left() + 34.0))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    b.spacing_mut().item_spacing.x = 10.0;
    let name = lang.display_name();
    match phase {
        ServerPhase::Installing(what) => {
            b.add(egui::Spinner::new().size(13.0).color(theme::ACCENT));
            let text = format!("Installing {name} support ({what})…");
            let w = b.available_width();
            let text = widgets::elide(&b, &text, theme::ui_font(12.5), w);
            widgets::text(&mut b, text, theme::ui_font(12.5), theme::TEXT);
        }
        ServerPhase::Missing(why) => {
            let failed = why.starts_with("install failed");
            let blocker = daedalus_core::servers::install_blocker(lang);
            let text = if failed {
                format!("{name} support: {why}")
            } else if let Some(b) = &blocker {
                format!("{name}: no language server. {b}.")
            } else if recipe.is_automatic() {
                format!("{name}: no language server, so no completion, hover or error checking.")
            } else {
                format!("{name}: no language server. {}", recipe.describe())
            };
            let color = if failed { theme::ERROR } else { theme::TEXT };
            b.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if widgets::icon_button(ui, Icon::Close, theme::TEXT_SECONDARY, "Hide").clicked() {
                    bus.push(Command::DismissInstall(lang));
                }
                if widgets::button_sized(ui, widgets::ButtonKind::Secondary, "Plugins…", None, 24.0)
                    .clicked()
                {
                    bus.push(Command::ShowWindow(daedalus_core::WindowId::Plugins));
                }
                if recipe.is_automatic() && blocker.is_none() {
                    let label = if failed { "Retry" } else { "Install" };
                    if widgets::button_sized(ui, widgets::ButtonKind::Accent, label, None, 24.0)
                        .on_hover_text(format!(
                            "Download and set it up in the background:\n{}",
                            recipe.describe()
                        ))
                        .clicked()
                    {
                        bus.push(Command::InstallServer(lang));
                    }
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let w = ui.available_width();
                    widgets::text(
                        ui,
                        widgets::elide(ui, &text, theme::ui_font(12.5), w),
                        theme::ui_font(12.5),
                        color,
                    )
                    .on_hover_text(why);
                });
            });
        }
        _ => {}
    }
}

fn tab_strip(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    let (strip, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), TAB_STRIP_H), Sense::hover());
    let p = ui.painter_at(strip);
    p.rect_filled(strip, 0.0, theme::BG_BAR);
    p.hline(
        strip.x_range(),
        strip.bottom() - 0.5,
        Stroke::new(1.0, theme::BORDER),
    );

    let mut x = strip.left();
    for (i, tab) in state.editors.iter().enumerate() {
        let active = state.active_editor == Some(i);
        let font = theme::ui_font(13.0);
        let color = if active {
            theme::TEXT_EMPHASIS
        } else {
            theme::TEXT_SECONDARY
        };
        let title = if tab.buffer.is_dirty() {
            format!("{} •", tab.title)
        } else {
            tab.title.clone()
        };
        let galley = p.layout_no_wrap(title, font, color);
        let close_w = 16.0;
        let w = 12.0 + 14.0 + 6.0 + galley.size().x + 8.0 + close_w + 10.0;
        let rect = Rect::from_min_size(pos2(x, strip.top()), vec2(w, TAB_STRIP_H - 1.0));
        let id = ui.scope_id().with(("editor_tab", i));
        let resp = ui.interact(rect, id, Sense::click());
        let close_rect = Rect::from_center_size(
            pos2(rect.right() - 10.0 - close_w / 2.0, rect.center().y),
            vec2(close_w, close_w),
        );
        let close = ui.interact(close_rect, id.with("close"), Sense::click());

        if active {
            p.rect_filled(rect, 0.0, theme::BG_EDITOR);
            p.rect_filled(
                Rect::from_min_size(rect.min, vec2(rect.width(), 2.0)),
                0.0,
                theme::ACCENT,
            );
        } else if resp.hovered() {
            p.rect_filled(rect, 0.0, theme::HOVER);
        }
        icons::paint_file(
            &p,
            icons::icon_rect(pos2(rect.left() + 19.0, rect.center().y), 14.0),
            icons::for_file(&tab.title),
            theme::ICON,
        );
        p.galley(
            pos2(rect.left() + 32.0, rect.center().y - galley.size().y / 2.0),
            galley,
            color,
        );
        if active || resp.hovered() || close.hovered() {
            if close.hovered() {
                p.rect_filled(close_rect, 3.0, theme::BG_BUTTON);
            }
            icons::paint(&p, close_rect.shrink(2.0), Icon::Close, theme::TEXT_DIM);
        }
        if close.clicked() || resp.middle_clicked() {
            bus.push(Command::CloseTab(i));
        } else if resp.clicked() {
            bus.push(Command::ActivateTab(i));
        }
        resp.on_hover_text(
            tab.path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| tab.title.clone()),
        );
        x += w;
    }
}

/// Empty editor: the edition's mark and name, then the main shortcuts as
/// clickable rows with key caps.
fn empty_editor(ui: &mut Ui, bus: &mut CommandBus) {
    let rect = ui.available_rect_before_wrap();
    ui.allocate_rect(rect, Sense::hover());
    let rows: [(&str, &[&str], Command); 4] = [
        ("Search Everywhere", &["Shift", "Shift"], Command::ShowWindow(daedalus_core::WindowId::SearchEverywhere)),
        ("Project view", &["Alt", "1"], Command::ToggleWindow(daedalus_core::WindowId::Project)),
        ("Recent projects", &[], Command::ShowWindow(daedalus_core::WindowId::Welcome)),
        ("New project", &[], Command::NewProject),
    ];
    let row_h = 30.0;
    let block_h = 64.0 + 16.0 + 22.0 + 18.0 + 28.0 + rows.len() as f32 * row_h;
    let compact = rect.height() < block_h + 24.0;
    let mut y = if compact {
        rect.center().y - rows.len() as f32 * row_h / 2.0
    } else {
        rect.center().y - block_h / 2.0
    };
    let cx = rect.center().x;
    let p = ui.painter().clone();
    if !compact {
        let mark = Rect::from_center_size(pos2(cx, y + 32.0), vec2(64.0, 64.0));
        p.circle_filled(mark.center(), 40.0, theme::accent_tint(14));
        icons::paint(&p, mark.shrink(8.0), Icon::Logo, theme::accent_tint(210));
        y += 64.0 + 16.0;
        p.text(
            pos2(cx, y + 11.0),
            Align2::CENTER_CENTER,
            daedalus_core::edition::product_name(),
            theme::semibold(17.0),
            theme::TEXT_EMPHASIS,
        );
        y += 22.0;
        let summary = daedalus_core::edition::current()
            .map(|e| e.summary)
            .unwrap_or("Build your way out of any labyrinth");
        p.text(
            pos2(cx, y + 9.0),
            Align2::CENTER_CENTER,
            summary,
            theme::ui_font(12.5),
            theme::TEXT_SECONDARY,
        );
        y += 18.0 + 28.0;
    }
    let w = 300.0_f32.min(rect.width() - 32.0);
    for (i, (label, keys, cmd)) in rows.into_iter().enumerate() {
        let r = Rect::from_min_size(pos2(cx - w / 2.0, y), vec2(w, row_h - 4.0));
        let resp = ui
            .interact(r, ui.scope_id().with(("empty_row", i)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.hovered() {
            p.rect_filled(r, 6.0, theme::HOVER);
        }
        let color = if resp.hovered() { theme::TEXT_EMPHASIS } else { theme::TEXT };
        p.text(
            pos2(r.left() + 10.0, r.center().y),
            Align2::LEFT_CENTER,
            label,
            theme::ui_font(13.0),
            color,
        );
        // Key caps, right-aligned.
        let mut x = r.right() - 10.0;
        for k in keys.iter().rev() {
            let g = p.layout_no_wrap((*k).to_owned(), theme::mono(11.0), theme::TEXT_SECONDARY);
            let cap = Rect::from_min_max(
                pos2(x - g.size().x - 12.0, r.center().y - 10.0),
                pos2(x, r.center().y + 10.0),
            );
            p.rect(cap, 4.0, theme::BG_BAR, Stroke::new(1.0, theme::BORDER_INPUT), egui::StrokeKind::Inside);
            p.galley(cap.center() - g.size() / 2.0, g, theme::TEXT_SECONDARY);
            x = cap.left() - 4.0;
        }
        if keys.is_empty() {
            icons::paint(
                &p,
                icons::icon_rect(pos2(r.right() - 16.0, r.center().y), 12.0),
                Icon::ChevronRight,
                theme::TEXT_DIM,
            );
        }
        if resp.clicked() {
            bus.push(cmd);
        }
        y += row_h;
    }
}

#[derive(Clone, Copy)]
struct ViewOptions {
    minimap: bool,
    current_line: bool,
    take_focus: bool,
}

/// Per-buffer cached facts (recomputed only when the buffer version changes).
#[derive(Clone, Copy, Default)]
struct Cache {
    version: u64,
    max_visual_cols: usize,
    last_cursor: usize,
}

fn code_area(
    ui: &mut Ui,
    tab_index: usize,
    tab: &EditorTab,
    diags: &[Diagnostic],
    opts: ViewOptions,
    state: &AppState,
    bus: &mut CommandBus,
) {
    let ViewOptions {
        minimap,
        current_line,
        take_focus,
    } = opts;
    let buf = &tab.buffer;
    let area = ui.available_rect_before_wrap();
    ui.allocate_rect(area, Sense::hover());
    let font = theme::mono(FONT_SIZE);
    let cw = ui.fonts_mut(|f| f.glyph_width(&font, 'M'));
    let lines = buf.len_lines();

    let digits = lines.max(1).to_string().len() as f32;
    let gutter_w = (digits * cw + 24.0).max(52.0);
    let minimap_w = if minimap { MINIMAP_W } else { 0.0 };
    let gutter = Rect::from_min_max(area.min, pos2(area.left() + gutter_w, area.bottom()));
    let minimap_rect = Rect::from_min_max(pos2(area.right() - minimap_w, area.top()), area.max);
    let text_rect = Rect::from_min_max(
        pos2(gutter.right() + 1.0, area.top()),
        pos2(minimap_rect.left(), area.bottom()),
    );

    let cache_id = Id::unique(("editor_cache", tab_index));
    let mut cache: Cache = ui.data(|d| d.get_temp(cache_id)).unwrap_or_default();
    if cache.version != buf.version() || cache.max_visual_cols == 0 {
        cache.max_visual_cols = (0..lines)
            .map(|l| visual_col(buf.line_content(l), usize::MAX))
            .max()
            .unwrap_or(0)
            .max(1);
        cache.version = buf.version();
    }
    let cursor = buf.cursor_line_col();
    let cursor_moved = cache.last_cursor != buf.cursor();
    cache.last_cursor = buf.cursor();
    ui.data_mut(|d| d.insert_temp(cache_id, cache));

    let scroll_id = Id::unique(("editor_scroll", tab_index));
    let jump_id = scroll_id.with("jump");
    let mut sa = ScrollArea::both()
        .id_salt(scroll_id)
        .auto_shrink(false)
        .scroll_source(
            egui::scroll_area::ScrollSource::MOUSE_WHEEL
                | egui::scroll_area::ScrollSource::SCROLL_BAR,
        );
    if let Some(y) = ui.data_mut(|d| d.remove_temp::<f32>(jump_id)) {
        sa = sa.vertical_scroll_offset(y);
    }

    let mut text_ui = ui.new_child(UiBuilder::new().max_rect(text_rect));
    text_ui.set_clip_rect(text_rect);
    let out = sa.show_viewport(&mut text_ui, |ui, viewport| {
        let content = vec2(
            PAD_LEFT + cache.max_visual_cols as f32 * cw + 64.0,
            PAD_TOP + lines as f32 * LH + text_rect.height() * 0.5,
        );
        let origin = ui.min_rect().min;
        let content_rect = Rect::from_min_size(origin, content);
        ui.allocate_rect(content_rect, Sense::hover());
        let text_id = Id::unique(("editor_text", tab_index));
        // Interact over the visible part only (the content can be huge).
        let resp = ui.interact(
            viewport.translate(origin.to_vec2()),
            text_id,
            Sense::click_and_drag(),
        );
        if take_focus && ui.memory(|m| m.focused().is_none()) {
            resp.request_focus();
        }
        let completion_open = state
            .completion
            .as_ref()
            .is_some_and(|c| !c.visible.is_empty());
        let popups = Popups {
            completion: completion_open,
            any: state.completion.is_some()
                || state
                    .signature
                    .as_ref()
                    .is_some_and(|s| !s.label.is_empty()),
        };
        if resp.has_focus() {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    text_id,
                    egui::EventFilter {
                        tab: true,
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        // Escape closes a popup instead of leaving the editor.
                        escape: popups.any,
                    },
                )
            });
            keyboard(ui, bus, popups);
        }
        let painter = ui.painter();

        let first = (((viewport.top() - PAD_TOP) / LH).floor().max(0.0)) as usize;
        let last = ((((viewport.bottom() - PAD_TOP) / LH).ceil()) as usize + 1).min(lines);
        let line_top = |l: usize| origin.y + PAD_TOP + l as f32 * LH;
        let full_w = content.x.max(viewport.width() + viewport.left());

        // Line the debugger stopped on.
        if let Some(pl) = tab.path.as_deref().and_then(|p| state.paused_line(p))
            && (first..last).contains(&(pl - 1))
        {
            painter.rect_filled(
                Rect::from_min_size(pos2(origin.x, line_top(pl - 1)), vec2(full_w, LH)),
                0.0,
                PAUSED_LINE,
            );
        }
        // Current line.
        if current_line && (first..last).contains(&cursor.line) {
            painter.rect_filled(
                Rect::from_min_size(pos2(origin.x, line_top(cursor.line)), vec2(full_w, LH)),
                0.0,
                CURRENT_LINE,
            );
        }

        // Selection.
        if let Some(sel) = buf.selection() {
            let s = buf.line_col(sel.start);
            let e = buf.line_col(sel.end);
            for l in first.max(s.line)..last.min(e.line + 1) {
                let content = buf.line_content(l);
                let c0 = if l == s.line { s.col } else { 0 };
                let c1 = if l == e.line {
                    e.col
                } else {
                    content.len_chars()
                };
                let x0 = visual_col(content, c0) as f32 * cw;
                let mut x1 = visual_col(content, c1) as f32 * cw;
                if l != e.line {
                    x1 += cw * 0.6; // show the selected line break
                }
                painter.rect_filled(
                    Rect::from_min_max(
                        pos2(origin.x + PAD_LEFT + x0, line_top(l)),
                        pos2(origin.x + PAD_LEFT + x1, line_top(l) + LH),
                    ),
                    0.0,
                    theme::SELECTION,
                );
            }
        }

        // Indent guides: a faint line at each indent step the line is
        // indented past. Blank lines take the smaller indent of their
        // neighbours, so guides run through gaps but stop at closing braces.
        let indent_of = |l: usize| -> Option<usize> {
            let mut col = 0;
            for ch in buf.line_content(l).chars() {
                match ch {
                    ' ' => col += 1,
                    '\t' => col += TAB_WIDTH - col % TAB_WIDTH,
                    '\r' | '\n' => return None,
                    _ => return Some(col),
                }
            }
            None
        };
        let near = |l: usize, up: bool| -> usize {
            let mut i = l;
            for _ in 0..200 {
                if up {
                    if i == 0 {
                        return 0;
                    }
                    i -= 1;
                } else {
                    i += 1;
                    if i >= lines {
                        return 0;
                    }
                }
                if let Some(c) = indent_of(i) {
                    return c;
                }
            }
            0
        };
        let indents: Vec<usize> = (first..last)
            .map(|l| indent_of(l).unwrap_or_else(|| near(l, true).min(near(l, false))))
            .collect();
        let unit = indents
            .iter()
            .copied()
            .filter(|&c| c > 0)
            .min()
            .unwrap_or(TAB_WIDTH)
            .clamp(2, 8);
        for (l, &ind) in (first..last).zip(&indents) {
            for col in (0..ind).step_by(unit) {
                let x = (origin.x + PAD_LEFT + col as f32 * cw).round() + 0.5;
                painter.vline(
                    x,
                    line_top(l)..=line_top(l) + LH,
                    Stroke::new(1.0, INDENT_GUIDE),
                );
            }
        }

        // Matching brackets around the caret.
        if let Some((a, b)) = buf.bracket_pair() {
            for idx in [a, b] {
                let lc = buf.line_col(idx);
                if !(first..last).contains(&lc.line) {
                    continue;
                }
                let content = buf.line_content(lc.line);
                let x = origin.x + PAD_LEFT + visual_col(content, lc.col) as f32 * cw;
                let r = Rect::from_min_size(pos2(x, line_top(lc.line) + 1.0), vec2(cw, LH - 2.0));
                painter.rect_filled(r, 2.0, BRACKET_BG);
                painter.rect_stroke(r, 2.0, Stroke::new(1.0, BRACKET_BORDER), StrokeKind::Inside);
            }
        }

        // Text.
        let baseline_off = (LH - FONT_SIZE * 1.25) / 2.0;
        let highlights = tab
            .syntax
            .as_ref()
            .map(|s| s.highlight_lines(buf, first..last));
        for l in first..last {
            let hl = highlights.as_ref().map(|h| h[l - first].as_slice());
            let job = line_job(buf.line_content(l), hl, &font);
            let galley = painter.layout_job(job);
            painter.galley(
                pos2(origin.x + PAD_LEFT, line_top(l) + baseline_off),
                galley,
                theme::syntax::PLAIN,
            );
        }

        // Diagnostics: wavy underline, tooltip on hover.
        let hover = ui.ctx().pointer_hover_pos();
        let mut hovered: Vec<&Diagnostic> = Vec::new();
        for d in diags {
            if d.line < first || d.line >= last {
                continue;
            }
            let content = buf.line_content(d.line);
            let text = content.to_string();
            let c0 = lsp::char_col(&text, d.col, d.unit);
            let c1 = if d.end_line == d.line {
                lsp::char_col(&text, d.end_col, d.unit).max(c0 + 1)
            } else {
                content.len_chars().max(c0 + 1)
            };
            let x0 = origin.x + PAD_LEFT + visual_col(content, c0) as f32 * cw;
            let x1 = origin.x + PAD_LEFT + visual_col(content, c1) as f32 * cw;
            let x1 = x1.max(x0 + cw);
            let y = line_top(d.line) + LH - 3.0;
            squiggle(
                painter,
                x0,
                x1,
                y,
                crate::windows::problems::severity_color(d.severity),
            );
            let band =
                Rect::from_min_max(pos2(x0, line_top(d.line)), pos2(x1, line_top(d.line) + LH));
            if hover.is_some_and(|p| band.contains(p)) {
                hovered.push(d);
            }
        }
        if !hovered.is_empty() {
            egui::Tooltip::always_open(
                ui.ctx().clone(),
                ui.layer_id(),
                text_id.with("diagnostic"),
                egui::PopupAnchor::Pointer,
            )
            .show(|ui| {
                for d in &hovered {
                    let mut t = d.message.clone();
                    if let Some(code) = &d.code {
                        t.push_str(&format!("  [{code}]"));
                    }
                    ui.label(
                        egui::RichText::new(t)
                            .color(crate::windows::problems::severity_color(d.severity)),
                    );
                }
            });
        }

        // Caret.
        let caret_x =
            origin.x + PAD_LEFT + visual_col(buf.line_content(cursor.line), cursor.col) as f32 * cw;
        let caret = Rect::from_min_size(pos2(caret_x - 1.0, line_top(cursor.line)), vec2(2.0, LH));
        let blink_on = ui.input(|i| (i.time * 1.6).fract() < 0.6);
        if resp.has_focus() && blink_on || !resp.has_focus() && take_focus {
            painter.rect_filled(caret, 0.0, theme::TEXT_EMPHASIS);
        }
        if resp.has_focus() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(300));
        }
        if cursor_moved {
            ui.scroll_to_rect(caret.expand2(vec2(cw * 4.0, LH)), None);
        }

        // Mouse → caret.
        if let Some(pos) = resp.interact_pointer_pos()
            && resp.double_clicked()
        {
            let idx = pos_to_char(buf, pos - origin, cw);
            bus.push(Command::Edit(EditorAction::SelectWord { char_idx: idx }));
        } else if let Some(pos) = resp.interact_pointer_pos()
            && (resp.clicked() || resp.drag_started() || resp.dragged())
        {
            let ctrl = ui.input(|i| i.modifiers.command);
            let extend = resp.dragged() && !resp.drag_started() || ui.input(|i| i.modifiers.shift);
            let idx = pos_to_char(buf, pos - origin, cw);
            bus.push(Command::Edit(EditorAction::SetCursor {
                char_idx: idx,
                extend,
            }));
            // Ctrl+click: Go to Declaration (as IntelliJ).
            if ctrl && resp.clicked() {
                bus.push(Command::Insight(InsightAction::GotoDefinition(Some(idx))));
            }
            resp.request_focus();
        }
        // Resting the mouse on a name shows what it is.
        match resp.hover_pos() {
            Some(pos) if ui.input(|i| i.pointer.time_since_last_movement()) > 0.45 => {
                let rel = pos - origin;
                let line = ((rel.y - PAD_TOP) / LH).floor();
                let in_text = line >= 0.0
                    && (line as usize) < lines
                    && rel.x - PAD_LEFT
                        < visual_col(buf.line_content(line as usize), usize::MAX) as f32 * cw;
                if in_text {
                    // The glyph under the pointer (pos_to_char rounds to the nearer side).
                    let col = ((rel.x - PAD_LEFT) / cw).floor().max(0.0) as usize;
                    let under = buf.char_idx(LineCol {
                        line: line as usize,
                        col: col.min(buf.line_len(line as usize)),
                    });
                    if state
                        .hover
                        .as_ref()
                        .is_none_or(|h| !word_covers(buf, h.char_idx, under))
                    {
                        bus.push(Command::Insight(InsightAction::HoverAt(under)));
                    }
                } else if state.hover.is_some() {
                    bus.push(Command::Insight(InsightAction::HoverEnd));
                }
            }
            Some(_) => {}
            None => {
                if state.hover.is_some() {
                    bus.push(Command::Insight(InsightAction::HoverEnd));
                }
            }
        }
        if resp.hovered() && ui.input(|i| i.modifiers.command) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        insight_popups(ui, state, tab, caret, bus);
        resp.on_hover_cursor(egui::CursorIcon::Text);
    });
    let offset_y = out.state.clamped_offset().y;

    // Gutter (outside the scroll area so it never scrolls horizontally).
    let gp = ui.painter_at(gutter);
    gp.rect_filled(gutter, 0.0, theme::BG_EDITOR);
    gp.vline(
        gutter.right() + 0.5,
        gutter.y_range(),
        Stroke::new(1.0, theme::BG_BAR),
    );
    let first = ((offset_y - PAD_TOP) / LH).floor().max(0.0) as usize;
    let visible = (area.height() / LH).ceil() as usize + 2;
    let marks = tab
        .path
        .as_deref()
        .map(|p| state.bookmark_lines(p))
        .unwrap_or_default();
    let breaks = tab
        .path
        .as_deref()
        .map(|p| state.breakpoint_lines(p))
        .unwrap_or_default();
    let paused = tab.path.as_deref().and_then(|p| state.paused_line(p));
    // Clicking the gutter toggles a breakpoint on that line.
    let gresp = ui.interact(gutter, Id::unique(("gutter", tab_index)), Sense::click());
    let line_at = |y: f32| ((y - gutter.top() - PAD_TOP + offset_y) / LH).floor();
    if let Some(path) = &tab.path
        && let Some(pos) = gresp.interact_pointer_pos()
        && gresp.clicked()
    {
        let l = line_at(pos.y);
        if l >= 0.0 && (l as usize) < lines {
            bus.push(Command::Debug(
                daedalus_core::DebugAction::ToggleBreakpoint {
                    path: path.clone(),
                    line: l as usize + 1,
                },
            ));
        }
    }
    let hover_line = gresp
        .hover_pos()
        .map(|p| line_at(p.y))
        .filter(|l| *l >= 0.0)
        .map(|l| l as usize);
    let gresp = gresp.on_hover_text_at_pointer("Click to toggle a breakpoint");
    let _ = gresp;
    for l in first..(first + visible).min(lines) {
        let y = gutter.top() + PAD_TOP + l as f32 * LH - offset_y + LH / 2.0;
        // Breakpoint: red dot (hollow when disabled, dim if not verified).
        let bp_center = pos2(gutter.left() + 11.0, y);
        if let Some((_, enabled, verified)) = breaks.iter().find(|(bl, _, _)| *bl == l + 1) {
            let red = if *verified == Some(false) {
                theme::ERROR.gamma_multiply(0.45)
            } else {
                theme::ERROR
            };
            if *enabled {
                gp.circle_filled(bp_center, 5.5, red);
            } else {
                gp.circle_stroke(bp_center, 5.0, Stroke::new(1.5, red));
            }
        } else if hover_line == Some(l) && tab.path.is_some() {
            gp.circle_filled(bp_center, 5.0, theme::ERROR.gamma_multiply(0.3));
        }
        if paused == Some(l + 1) {
            gp.text(
                bp_center,
                Align2::CENTER_CENTER,
                "➜",
                theme::semibold(12.0),
                theme::INFO,
            );
        }
        // Bookmark at the gutter's left edge: digit badge or star.
        if let Some((_, digit)) = marks.iter().find(|(ml, _)| *ml == l) {
            let r = Rect::from_center_size(pos2(gutter.left() + 10.0, y), vec2(14.0, 14.0));
            match digit {
                Some(d) => {
                    gp.rect_filled(r, 3.0, crate::windows::bookmarks::digit_color(*d));
                    gp.text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        d.to_string(),
                        theme::semibold(10.0),
                        theme::BG_EDITOR,
                    );
                }
                None => {
                    gp.text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        "★",
                        theme::ui_font(11.0),
                        theme::ACCENT,
                    );
                }
            }
        }
        let worst = diags
            .iter()
            .filter(|d| d.line == l)
            .map(|d| d.severity)
            .min();
        let color = match worst {
            Some(Severity::Error) => theme::ERROR,
            Some(Severity::Warning) => theme::WARNING,
            _ if l == cursor.line => theme::TEXT_SECONDARY,
            _ => theme::GUTTER_TEXT,
        };
        gp.text(
            pos2(gutter.right() - 12.0, y),
            Align2::RIGHT_CENTER,
            (l + 1).to_string(),
            font.clone(),
            color,
        );
    }

    if minimap {
        let viewport_h = text_rect.height();
        if let Some(y) = minimap_ui(ui, minimap_rect, buf, diags, offset_y, viewport_h) {
            ui.data_mut(|d| d.insert_temp(jump_id, y));
            ui.ctx().request_repaint();
        }
    }
}

/// Colour for a highlight class.
pub fn highlight_color(h: Highlight) -> egui::Color32 {
    use theme::syntax as c;
    match h {
        Highlight::Plain => c::PLAIN,
        Highlight::Keyword => c::KEYWORD,
        Highlight::String => c::STRING,
        Highlight::Comment => c::COMMENT,
        Highlight::Function => c::FUNCTION,
        Highlight::Number => c::NUMBER,
        Highlight::Type | Highlight::Constant => c::TYPE,
        Highlight::Annotation => c::ANNOTATION,
    }
}

/// Layout job for one line, with tabs expanded and coloured runs.
/// `hl` holds one class per byte of the line.
fn line_job(line: RopeSlice<'_>, hl: Option<&[Highlight]>, font: &egui::FontId) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut run = String::new();
    let mut run_kind = Highlight::Plain;
    let mut col = 0;
    let mut byte = 0;
    let flush = |run: &mut String, kind: Highlight, job: &mut LayoutJob| {
        if !run.is_empty() {
            job.append(
                run,
                0.0,
                egui::TextFormat::simple(font.clone(), highlight_color(kind)),
            );
            run.clear();
        }
    };
    for c in line.chars() {
        let kind = hl.and_then(|h| h.get(byte).copied()).unwrap_or_default();
        if kind != run_kind {
            flush(&mut run, run_kind, &mut job);
            run_kind = kind;
        }
        if c == '\t' {
            let n = TAB_WIDTH - col % TAB_WIDTH;
            run.extend(std::iter::repeat_n(' ', n));
            col += n;
        } else {
            run.push(c);
            col += 1;
        }
        byte += c.len_utf8();
    }
    flush(&mut run, run_kind, &mut job);
    job
}

/// Translate key events into editor commands (runs while the editor has focus).
#[derive(Clone, Copy)]
struct Popups {
    /// The completion list has rows (arrows / Enter / Tab go to it).
    completion: bool,
    /// Some popup is up (Escape closes it).
    any: bool,
}

fn keyboard(ui: &Ui, bus: &mut CommandBus, popups: Popups) {
    use egui::{Event, Key};
    let events = ui.input(|i| i.events.clone());
    for ev in events {
        // Keys the completion popup takes while it is open.
        if let Event::Key {
            key,
            pressed: true,
            modifiers: m,
            ..
        } = &ev
        {
            let insight = match key {
                Key::ArrowUp if popups.completion && !m.shift => Some(InsightAction::Nav(-1)),
                Key::ArrowDown if popups.completion && !m.shift => Some(InsightAction::Nav(1)),
                Key::PageUp if popups.completion => Some(InsightAction::Nav(-8)),
                Key::PageDown if popups.completion => Some(InsightAction::Nav(8)),
                Key::Enter | Key::Tab if popups.completion && !m.shift => {
                    Some(InsightAction::Accept)
                }
                Key::Escape if popups.any => Some(InsightAction::Cancel),
                Key::Space if m.command => Some(InsightAction::Complete),
                Key::B if m.command && !m.shift => Some(InsightAction::GotoDefinition(None)),
                Key::P if m.command && !m.shift => Some(InsightAction::ParameterInfo),
                _ => None,
            };
            if let Some(a) = insight {
                bus.push(Command::Insight(a));
                continue;
            }
        }
        let action = match ev {
            // Ctrl+Space also arrives as a space on some platforms.
            Event::Text(t) if t == " " && ui.input(|i| i.modifiers.command) => None,
            Event::Text(t) => Some(EditorAction::Insert(t)),
            Event::Copy => {
                bus.push(Command::Copy);
                None
            }
            Event::Cut => {
                bus.push(Command::Cut);
                None
            }
            Event::Paste(t) => {
                bus.push(Command::Paste(t));
                None
            }
            Event::Key {
                key,
                pressed: true,
                modifiers: m,
                ..
            } => {
                let extend = m.shift;
                let word = m.command || m.alt;
                match key {
                    Key::ArrowLeft => Some(EditorAction::Left { extend, word }),
                    Key::ArrowRight => Some(EditorAction::Right { extend, word }),
                    Key::ArrowUp => Some(EditorAction::Up { extend }),
                    Key::ArrowDown => Some(EditorAction::Down { extend }),
                    Key::PageUp => Some(EditorAction::PageUp { extend }),
                    Key::PageDown => Some(EditorAction::PageDown { extend }),
                    Key::Home => Some(EditorAction::Home { extend }),
                    Key::End => Some(EditorAction::End { extend }),
                    Key::Enter if !m.command && !m.alt => Some(EditorAction::Newline),
                    Key::Backspace => Some(EditorAction::Backspace),
                    Key::Delete => Some(EditorAction::Delete),
                    Key::Tab if !m.shift => Some(EditorAction::Indent),
                    _ => None,
                }
            }
            _ => None,
        };
        if let Some(a) = action {
            bus.push(Command::Edit(a));
        }
    }
}

/// Whether the identifier starting at `start` covers char `idx`.
fn word_covers(buf: &TextBuffer, start: usize, idx: usize) -> bool {
    if idx < start {
        return false;
    }
    let rope = buf.rope();
    let mut e = start;
    while e < rope.len_chars() && daedalus_core::intellisense::is_ident_char(rope.char(e)) {
        e += 1;
    }
    idx < e.max(start + 1)
}

const POPUP_ROWS: usize = 10;
const POPUP_ROW_H: f32 = 22.0;
const POPUP_W: f32 = 460.0;

fn badge_color(kind: ItemKind) -> Color32 {
    match kind {
        ItemKind::Method | ItemKind::Function | ItemKind::Constructor => theme::syntax::FUNCTION,
        ItemKind::Class | ItemKind::Interface | ItemKind::Enum | ItemKind::Module => {
            theme::syntax::TYPE
        }
        ItemKind::Field | ItemKind::Property | ItemKind::Variable => theme::syntax::NUMBER,
        ItemKind::Constant | ItemKind::EnumMember => theme::syntax::TYPE,
        ItemKind::Keyword => theme::syntax::KEYWORD,
        _ => theme::TEXT_SECONDARY,
    }
}

/// Completion list under the caret, parameter info above it, and the
/// hover card at the pointer.
fn insight_popups(ui: &Ui, state: &AppState, tab: &EditorTab, caret: Rect, bus: &mut CommandBus) {
    let ctx = ui.ctx();
    let screen = ctx.content_rect();
    let same_file = |p: Option<&std::path::Path>| p.is_none() || p == tab.path.as_deref();

    if let Some(c) = state
        .completion
        .as_ref()
        .filter(|c| c.visible.is_empty() && c.explicit && same_file(c.path.as_deref()))
    {
        let text = if c.waiting.is_some() {
            "Asking the language server…"
        } else {
            "No suggestions"
        };
        egui::Area::new(egui::Id::unique("completion_empty"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos2(caret.left() - 8.0, caret.bottom() + 2.0))
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(theme::BG_BAR)
                    .stroke(Stroke::new(1.0, theme::BORDER_INPUT))
                    .corner_radius(4)
                    .inner_margin(egui::Margin::symmetric(10, 5))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(text)
                                .font(theme::ui_font(12.0))
                                .color(theme::TEXT_SECONDARY),
                        );
                    });
            });
    }
    if let Some(c) = state
        .completion
        .as_ref()
        .filter(|c| !c.visible.is_empty() && same_file(c.path.as_deref()))
    {
        let rows = c.visible.len().min(POPUP_ROWS);
        let h = rows as f32 * POPUP_ROW_H + 8.0 + 20.0;
        let mut pos = pos2(caret.left() - 24.0, caret.bottom() + 2.0);
        if pos.y + h > screen.bottom() {
            pos.y = caret.top() - h - 2.0; // flip above near the bottom edge
        }
        pos.x = pos.x.min(screen.right() - POPUP_W - 8.0).max(screen.left());
        egui::Area::new(egui::Id::unique("completion_popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(theme::BG_BAR)
                    .stroke(Stroke::new(1.0, theme::BORDER_INPUT))
                    .corner_radius(6)
                    .inner_margin(egui::Margin::same(4))
                    .shadow(ctx.global_style().visuals.popup_shadow)
                    .show(ui, |ui| {
                        ui.set_width(POPUP_W);
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let first = c.selected.saturating_sub(rows - 1);
                        let prefix: String = tab
                            .buffer
                            .rope()
                            .slice(c.anchor.min(tab.buffer.cursor())..tab.buffer.cursor())
                            .to_string();
                        for (row, &i) in c.visible.iter().enumerate().skip(first).take(rows) {
                            let item = &c.items[i];
                            let (r, resp) =
                                ui.allocate_exact_size(vec2(POPUP_W, POPUP_ROW_H), Sense::click());
                            let p = ui.painter();
                            if row == c.selected {
                                p.rect_filled(r, 4.0, theme::SELECTION);
                            } else if resp.hovered() {
                                p.rect_filled(r, 4.0, theme::HOVER);
                            }
                            let badge = Rect::from_center_size(
                                pos2(r.left() + 13.0, r.center().y),
                                vec2(16.0, 16.0),
                            );
                            p.rect_filled(badge, 3.0, theme::BG_BUTTON);
                            p.text(
                                badge.center(),
                                Align2::CENTER_CENTER,
                                item.kind.badge(),
                                theme::semibold(11.0),
                                badge_color(item.kind),
                            );
                            // Label with the matched prefix in bold.
                            let mut job = egui::text::LayoutJob::default();
                            let n = prefix.chars().count();
                            let label_lower = item.label.to_lowercase();
                            let bold_n = if label_lower.starts_with(&prefix.to_lowercase()) {
                                n
                            } else {
                                0
                            };
                            let split = item
                                .label
                                .char_indices()
                                .nth(bold_n)
                                .map_or(item.label.len(), |(b, _)| b);
                            job.append(
                                &item.label[..split],
                                0.0,
                                egui::TextFormat::simple(theme::mono(13.0), theme::INFO),
                            );
                            job.append(
                                &item.label[split..],
                                0.0,
                                egui::TextFormat::simple(theme::mono(13.0), theme::TEXT_EMPHASIS),
                            );
                            let g = ui.fonts_mut(|f| f.layout_job(job));
                            let label_w = g.size().x;
                            p.galley(
                                pos2(r.left() + 28.0, r.center().y - g.size().y / 2.0),
                                g,
                                theme::TEXT,
                            );
                            if !item.detail.is_empty() {
                                let room = POPUP_W - 28.0 - label_w - 24.0;
                                if room > 40.0 {
                                    let d = crate::widgets::elide(
                                        ui,
                                        &item.detail,
                                        theme::ui_font(12.0),
                                        room,
                                    );
                                    p.text(
                                        pos2(r.right() - 8.0, r.center().y),
                                        Align2::RIGHT_CENTER,
                                        d,
                                        theme::ui_font(12.0),
                                        theme::TEXT_DIM,
                                    );
                                }
                            }
                            if resp.clicked() {
                                let d = row as i32 - c.selected as i32;
                                if d != 0 {
                                    bus.push(Command::Insight(InsightAction::Nav(d)));
                                }
                                bus.push(Command::Insight(InsightAction::Accept));
                            }
                        }
                        let (foot, _) = ui.allocate_exact_size(vec2(POPUP_W, 20.0), Sense::hover());
                        let hint = if c.waiting.is_some() {
                            format!("{} matches · asking the language server…", c.visible.len())
                        } else {
                            format!(
                                "{} matches · Enter/Tab to insert · Esc to close",
                                c.visible.len()
                            )
                        };
                        ui.painter().text(
                            pos2(foot.left() + 8.0, foot.center().y),
                            Align2::LEFT_CENTER,
                            hint,
                            theme::ui_font(11.0),
                            theme::TEXT_DIM,
                        );
                    });
            });
    }

    if let Some(sig) = state.signature.as_ref().filter(|s| {
        !s.label.is_empty()
            && (s.path.as_os_str().is_empty() || Some(s.path.as_path()) == tab.path.as_deref())
    }) {
        let mut job = egui::text::LayoutJob::default();
        let active = sig.params.get(sig.active).copied();
        let chars: Vec<char> = sig.label.chars().collect();
        let (a, b) = active.unwrap_or((0, 0));
        let seg = |s: usize, e: usize| {
            chars[s.min(chars.len())..e.min(chars.len())]
                .iter()
                .collect::<String>()
        };
        job.append(
            &seg(0, a),
            0.0,
            egui::TextFormat::simple(theme::mono(12.0), theme::TEXT),
        );
        job.append(
            &seg(a, b),
            0.0,
            egui::TextFormat::simple(theme::mono(12.0), theme::ACCENT),
        );
        job.append(
            &seg(b, chars.len()),
            0.0,
            egui::TextFormat::simple(theme::mono(12.0), theme::TEXT),
        );
        let g = ui.fonts_mut(|f| f.layout_job(job));
        let pos = pos2(
            (caret.left() - 20.0)
                .min(screen.right() - g.size().x - 24.0)
                .max(screen.left()),
            caret.top() - g.size().y - 14.0,
        );
        egui::Area::new(egui::Id::unique("signature_popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(theme::BG_BAR)
                    .stroke(Stroke::new(1.0, theme::BORDER_INPUT))
                    .corner_radius(4)
                    .inner_margin(egui::Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.label(g);
                    });
            });
    }

    if let Some(h) = state
        .hover
        .as_ref()
        .filter(|h| !h.text.is_empty() && Some(h.path.as_path()) == tab.path.as_deref())
        && let Some(pointer) = ctx.pointer_hover_pos()
    {
        egui::Area::new(egui::Id::unique("hover_card"))
            .order(egui::Order::Tooltip)
            .fixed_pos(pointer + vec2(12.0, 18.0))
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(theme::BG_BAR)
                    .stroke(Stroke::new(1.0, theme::BORDER_INPUT))
                    .corner_radius(6)
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .shadow(ctx.global_style().visuals.popup_shadow)
                    .show(ui, |ui| {
                        ui.set_max_width(560.0);
                        let text: String = h.text.lines().take(24).collect::<Vec<_>>().join("\n");
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(text)
                                    .font(theme::mono(12.0))
                                    .color(theme::TEXT),
                            )
                            .wrap(),
                        );
                    });
            });
    }
}

/// Visual column (tabs expanded) of char column `col` in `line`.
fn visual_col(line: RopeSlice<'_>, col: usize) -> usize {
    let mut v = 0;
    for c in line.chars().take(col) {
        v += if c == '\t' {
            TAB_WIDTH - v % TAB_WIDTH
        } else {
            1
        };
    }
    v
}

/// Char index for a point relative to the content origin.
fn pos_to_char(buf: &TextBuffer, rel: egui::Vec2, cw: f32) -> usize {
    let line = (((rel.y - PAD_TOP) / LH).floor().max(0.0) as usize).min(buf.len_lines() - 1);
    let target = ((rel.x - PAD_LEFT) / cw).round().max(0.0) as usize;
    let content = buf.line_content(line);
    let mut v = 0;
    let mut col = 0;
    for c in content.chars() {
        let w = if c == '\t' {
            TAB_WIDTH - v % TAB_WIDTH
        } else {
            1
        };
        // Snap to whichever side of the glyph is nearer.
        if target < v + w.div_ceil(2) {
            break;
        }
        v += w;
        col += 1;
    }
    buf.char_idx(LineCol { line, col })
}

/// Paints the minimap; returns a new scroll offset when clicked/dragged.
/// Wavy underline from `x0` to `x1` at baseline `y`.
fn squiggle(p: &egui::Painter, x0: f32, x1: f32, y: f32, color: egui::Color32) {
    let mut pts = Vec::new();
    let mut x = x0;
    let mut up = false;
    while x <= x1 {
        pts.push(pos2(x, if up { y - 1.5 } else { y + 1.0 }));
        up = !up;
        x += 2.5;
    }
    if pts.len() >= 2 {
        p.add(egui::Shape::line(pts, Stroke::new(1.0, color)));
    }
}

fn minimap_ui(
    ui: &mut Ui,
    rect: Rect,
    buf: &TextBuffer,
    diags: &[Diagnostic],
    offset_y: f32,
    viewport_h: f32,
) -> Option<f32> {
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, theme::BG_EDITOR);
    p.vline(
        rect.left() + 0.5,
        rect.y_range(),
        Stroke::new(1.0, theme::BG_BAR),
    );
    let inner = rect.shrink2(vec2(14.0, 8.0));
    let lines = buf.len_lines().max(1);
    // Minimap pixels per line: 3 px for short files, compressed for long ones.
    let rh = (inner.height() / lines as f32).min(3.0);
    let step_px = rh.max(1.5);
    let max_cols = 80.0;
    let mut y = inner.top();
    while y < inner.bottom() {
        let l = ((y - inner.top()) / rh) as usize;
        if l >= lines {
            break;
        }
        let content = buf.line_content(l);
        let indent = content.chars().take_while(|c| c.is_whitespace()).count() as f32;
        let len = content.len_chars() as f32;
        if len > indent {
            let x0 = inner.left() + (indent / max_cols).min(1.0) * inner.width();
            let x1 = inner.left() + (len / max_cols).min(1.0) * inner.width();
            p.rect_filled(
                Rect::from_min_max(
                    pos2(x0, y),
                    pos2(x1.max(x0 + 1.0), y + (step_px - 1.0).max(1.0)),
                ),
                0.0,
                theme::BG_BAR,
            );
        }
        y += step_px;
    }

    // Viewport indicator: minimap px per document px.
    let scale = rh / LH;
    // Problem markers on the right edge.
    for d in diags {
        let y = inner.top() + d.line as f32 * rh;
        if y <= inner.bottom() {
            p.rect_filled(
                Rect::from_min_size(pos2(rect.right() - 5.0, y), vec2(4.0, 3.0)),
                0.0,
                crate::windows::problems::severity_color(d.severity),
            );
        }
    }
    let doc_h = PAD_TOP + lines as f32 * LH;
    let top = inner.top() + offset_y * scale;
    let h = (viewport_h * scale).max(12.0);
    let indicator = Rect::from_min_size(pos2(rect.left() + 4.0, top), vec2(rect.width() - 8.0, h));
    p.rect_filled(indicator, 3.0, Color32::from_white_alpha(10));
    p.rect_filled(
        Rect::from_min_size(pos2(rect.right() - 3.0, top), vec2(2.0, h)),
        1.0,
        theme::accent_tint(120),
    );

    let resp = ui.interact(rect, ui.scope_id().with("minimap"), Sense::click_and_drag());
    if let Some(pos) = resp.interact_pointer_pos()
        && (resp.clicked() || resp.dragged())
    {
        let target = (pos.y - inner.top()) / scale - viewport_h / 2.0;
        return Some(target.clamp(0.0, (doc_h - viewport_h * 0.5).max(0.0)));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visual_columns_expand_tabs() {
        let b = TextBuffer::from_text("\tab\tc");
        let l = b.line_content(0);
        assert_eq!(visual_col(l, 0), 0);
        assert_eq!(visual_col(l, 1), 4);
        assert_eq!(visual_col(l, 3), 6);
        assert_eq!(visual_col(l, 4), 8);
    }

    #[test]
    fn clicks_map_to_chars() {
        let b = TextBuffer::from_text("hello\n\tworld");
        let cw = 8.0;
        let at = |line: f32, x_cols: f32| {
            pos_to_char(
                &b,
                vec2(PAD_LEFT + x_cols * cw, PAD_TOP + line * LH + 2.0),
                cw,
            )
        };
        assert_eq!(at(0.0, 0.0), 0);
        assert_eq!(at(0.0, 2.0), 2);
        assert_eq!(at(0.0, 99.0), 5);
        // Inside the tab (visual cols 0..4) snaps to either side.
        assert_eq!(at(1.0, 1.0), 6);
        assert_eq!(at(1.0, 3.0), 7);
        assert_eq!(at(1.0, 5.0), 8);
        assert_eq!(at(9.0, 0.0), 6);
    }
}
