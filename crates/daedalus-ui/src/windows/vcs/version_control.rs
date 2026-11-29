//! Git tool window, docked in the left sidebar: toolbar with the branch
//! picker and Pull / Push / Fetch, then tabs: Changes (changed files and
//! the commit form), the Log of all branches, the Stash list and Remotes.

use daedalus_core::git_ui::{VcsState, VcsTab};
use daedalus_core::vcs::{ChangeKind, CommitInfo, RemoteInfo, RepoSnapshot, StashEntry};
use daedalus_core::{AppState, Command, CommandBus, VcsAction};
use egui::{Align, Align2, Layout, Rect, RichText, ScrollArea, Sense, Stroke, Ui, pos2, vec2};

use crate::theme;
use crate::widgets::{self, ButtonKind};

const TOOLBAR_H: f32 = 38.0;
const TABS_H: f32 = 30.0;
const ROW_H: f32 = 34.0;
const FILE_H: f32 = 26.0;

/// Colours of the log's commit dots, cycled per author.
const DOTS: [egui::Color32; 5] = [
    theme::SUCCESS,
    theme::ACCENT,
    theme::INFO,
    theme::syntax::TYPE,
    theme::TEXT_SECONDARY,
];

fn act(bus: &mut CommandBus, a: VcsAction) {
    bus.push(Command::Vcs(a));
}

pub fn change_color(kind: ChangeKind) -> egui::Color32 {
    match kind {
        ChangeKind::Modified | ChangeKind::Renamed => theme::ACCENT,
        ChangeKind::Added => theme::SUCCESS,
        ChangeKind::Deleted | ChangeKind::Conflicted => theme::ERROR,
        ChangeKind::Untracked => theme::TEXT_SECONDARY,
    }
}

pub fn body(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    let v = &state.vcs;
    let snap = match &v.repo {
        None => return centered(ui, "Reading repository…"),
        Some(Err(e)) => {
            let msg = if state.project.root.is_none() {
                "Open a project to see its Git history.".to_owned()
            } else {
                format!("{e}.\nInitialise one with `git init`.")
            };
            return centered(ui, &msg);
        }
        Some(Ok(s)) => s,
    };
    let full = ui.available_rect_before_wrap();
    let bar = Rect::from_min_size(full.min, vec2(full.width(), TOOLBAR_H));
    toolbar(ui, bar, state, snap, bus);
    let tabs = Rect::from_min_size(pos2(full.left(), bar.bottom()), vec2(full.width(), TABS_H));
    tab_row(ui, tabs, state, snap, bus);
    let rest = Rect::from_min_max(pos2(full.left(), tabs.bottom()), full.max);
    let mut pui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rest)
            .layout(Layout::top_down(Align::Min)),
    );
    pui.set_clip_rect(rest);
    match v.tab {
        VcsTab::Changes => commit_panel(&mut pui, state, v, snap, bus),
        VcsTab::Log => log_panel(&mut pui, v, snap, bus),
        VcsTab::Stash => stash_panel(&mut pui, v, snap, bus),
        VcsTab::Remotes => remotes_panel(&mut pui, v, snap, bus),
    }
    ui.allocate_rect(full, Sense::hover());
}

/// Changes · Log · Stash · Remotes, under the toolbar.
fn tab_row(ui: &mut Ui, row: Rect, state: &AppState, snap: &RepoSnapshot, bus: &mut CommandBus) {
    ui.painter().rect_filled(row, 0.0, theme::BG_BAR);
    ui.painter().hline(
        row.x_range(),
        row.bottom() - 0.5,
        Stroke::new(1.0, theme::BORDER),
    );
    let mut t = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(row.shrink2(vec2(8.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    t.spacing_mut().item_spacing.x = 4.0;
    let count = |name: &str, n: usize| match n {
        0 => name.to_owned(),
        n => format!("{name} ({n})"),
    };
    for (tab, label) in [
        (VcsTab::Changes, count("Changes", snap.changes.len())),
        (VcsTab::Log, "Log".to_owned()),
        (VcsTab::Stash, count("Stash", snap.stashes.len())),
        (VcsTab::Remotes, "Remotes".to_owned()),
    ] {
        let active = state.vcs.tab == tab;
        let resp = widgets::header_tab(&mut t, &label, active);
        if active {
            t.painter().hline(
                resp.rect.x_range(),
                row.bottom() - 1.5,
                Stroke::new(2.0, theme::ACCENT),
            );
        }
        if resp.clicked() {
            act(bus, VcsAction::Tab(tab));
        }
    }
}

fn centered(ui: &mut Ui, msg: &str) {
    let r = ui.available_rect_before_wrap();
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        msg,
        theme::ui_font(13.0),
        theme::TEXT_SECONDARY,
    );
    ui.allocate_rect(r, Sense::hover());
}

fn section_header(ui: &mut Ui, text: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
    ui.painter().text(
        pos2(r.left() + 10.0, r.center().y),
        Align2::LEFT_CENTER,
        text.to_uppercase(),
        theme::semibold(12.0),
        theme::TEXT_SECONDARY,
    );
    ui.painter().hline(
        r.x_range(),
        r.bottom() - 0.5,
        Stroke::new(1.0, theme::BORDER),
    );
}

fn toolbar(ui: &mut Ui, bar: Rect, state: &AppState, snap: &RepoSnapshot, bus: &mut CommandBus) {
    ui.painter().rect_filled(bar, 0.0, theme::BG_BAR);
    ui.painter().hline(
        bar.x_range(),
        bar.bottom() - 0.5,
        Stroke::new(1.0, theme::BORDER),
    );
    let mut t = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(bar.shrink2(vec2(12.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    t.spacing_mut().item_spacing.x = 14.0;
    widgets::text(&mut t, "Git", theme::semibold(13.0), theme::ACCENT);
    branch_picker(&mut t, snap, bus);
    if let Some(busy) = &state.vcs.busy {
        // The sidebar is narrow: the running step shows on hover.
        t.add(egui::Spinner::new().size(12.0).color(theme::TEXT_SECONDARY))
            .on_hover_text(busy);
    } else if state.vcs.loading {
        t.add(egui::Spinner::new().size(12.0).color(theme::TEXT_DIM));
    }
    t.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let idle = state.vcs.busy.is_none();
        ui.add_enabled_ui(idle, |ui| {
            if bar_button(ui, "Fetch", None)
                .on_hover_text("git fetch --all --prune")
                .clicked()
            {
                act(bus, VcsAction::Fetch);
            }
            let push_tip = match &snap.upstream {
                Some(u) => format!("Push {} to {u}", snap.branch),
                None => format!(
                    "Push {} and set origin/{} as upstream",
                    snap.branch, snap.branch
                ),
            };
            let ahead = (snap.ahead > 0).then(|| snap.ahead.to_string());
            if bar_button(ui, "Push", ahead.as_deref())
                .on_hover_text(push_tip)
                .clicked()
            {
                act(bus, VcsAction::Push);
            }
            let behind = (snap.behind > 0).then(|| snap.behind.to_string());
            if bar_button(ui, "Pull", behind.as_deref())
                .on_hover_text("git pull --ff-only")
                .clicked()
            {
                act(bus, VcsAction::Pull);
            }
        });
        if !state.vcs.last_output.trim().is_empty() && ui.available_width() > 60.0 {
            widgets::text(ui, "Output", theme::ui_font(12.0), theme::TEXT_DIM)
                .on_hover_text(state.vcs.last_output.trim());
        }
    });
}

/// Grey toolbar button with an optional green count (Push 2).
fn bar_button(ui: &mut Ui, label: &str, count: Option<&str>) -> egui::Response {
    let font = theme::ui_font(13.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.into(), font.clone(), theme::TEXT);
    let count_w = count.map_or(0.0, |c| {
        ui.painter()
            .layout_no_wrap(c.into(), font.clone(), theme::SUCCESS)
            .size()
            .x
            + 6.0
    });
    let size = vec2(galley.size().x + count_w + 20.0, 24.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let fill = if resp.hovered() && ui.is_enabled() {
        theme::HOVER.lerp_to_gamma(theme::BG_BUTTON, 0.4)
    } else {
        theme::BG_BUTTON
    };
    ui.painter().rect_filled(rect, 4.0, fill);
    let color = if ui.is_enabled() {
        theme::TEXT
    } else {
        theme::TEXT_DIM
    };
    ui.painter().galley(
        pos2(rect.left() + 10.0, rect.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
    if let Some(c) = count {
        ui.painter().text(
            pos2(rect.right() - 10.0, rect.center().y),
            Align2::RIGHT_CENTER,
            c,
            font,
            theme::SUCCESS,
        );
    }
    resp
}

fn branch_picker(ui: &mut Ui, snap: &RepoSnapshot, bus: &mut CommandBus) {
    let label = if snap.detached {
        format!("{} (detached) ▾", snap.branch)
    } else {
        format!("{} ▾", snap.branch)
    };
    let resp = ui.add(
        egui::Button::new(
            RichText::new(label)
                .color(theme::TEXT_EMPHASIS)
                .font(theme::ui_font(13.0)),
        )
        .fill(theme::BG_BUTTON)
        .corner_radius(4),
    );
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_min_width(220.0);
        widgets::text(
            ui,
            "Local branches",
            theme::ui_font(12.0),
            theme::TEXT_SECONDARY,
        );
        for b in &snap.branches {
            let current = *b == snap.branch && !snap.detached;
            if ui
                .add_enabled(!current, egui::Button::new(b.as_str()).selected(current))
                .clicked()
            {
                act(bus, VcsAction::Checkout(b.clone()));
                ui.close();
            }
        }
        ui.separator();
        widgets::text(
            ui,
            "New branch from HEAD",
            theme::ui_font(12.0),
            theme::TEXT_SECONDARY,
        );
        let id = ui.make_persistent_id("new_branch_name");
        let mut name: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
        let r = ui.add(
            egui::TextEdit::singleline(&mut name)
                .hint_text("feature/name, Enter to create")
                .desired_width(200.0),
        );
        if r.lost_focus()
            && ui.input(|i| i.key_pressed(egui::Key::Enter))
            && !name.trim().is_empty()
        {
            act(bus, VcsAction::NewBranch(std::mem::take(&mut name)));
            ui.close();
        }
        ui.data_mut(|d| d.insert_temp(id, name));
    });
}

fn log_panel(ui: &mut Ui, v: &VcsState, snap: &RepoSnapshot, bus: &mut CommandBus) {
    section_header(ui, "Log · all branches");
    if snap.log.is_empty() {
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            widgets::text(
                ui,
                "No commits yet.",
                theme::ui_font(13.0),
                theme::TEXT_SECONDARY,
            );
        });
        return;
    }
    let now = daedalus_core::config::unix_now();
    // Details of the selected commit take the bottom of the column.
    let detail_h = if v.selected_commit.is_some() {
        120.0
    } else {
        0.0
    };
    let avail = ui.available_height() - detail_h;
    ui.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::vertical()
        .id_salt("vcs_log")
        .max_height(avail)
        .auto_shrink(false)
        .show_rows(ui, ROW_H, snap.log.len(), |ui, range| {
            for i in range {
                commit_row(ui, &snap.log[i], i, v.selected_commit == Some(i), now, bus);
            }
        });
    if let Some(c) = v.selected_commit.and_then(|i| snap.log.get(i)) {
        commit_details(ui, c);
    }
}

fn hint_row(ui: &mut Ui, text: &str) {
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.add(
            egui::Label::new(
                RichText::new(text)
                    .font(theme::ui_font(12.5))
                    .color(theme::TEXT_SECONDARY),
            )
            .wrap(),
        );
    });
}

/// Stash tab: stash the work tree (message, untracked), then the list
/// with Apply / Pop / Drop.
fn stash_panel(ui: &mut Ui, v: &VcsState, snap: &RepoSnapshot, bus: &mut CommandBus) {
    section_header(ui, &format!("Stashes · {}", snap.stashes.len()));
    ui.add_space(6.0);
    // Two rows: the sidebar is narrow.
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        let w = (ui.available_width() - 10.0).max(100.0);
        if let Some(m) = widgets::text_input(
            ui,
            "stash_message",
            &v.stash_message,
            w,
            "Stash message (optional)",
            false,
        ) {
            act(bus, VcsAction::StashMessage(m));
        }
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.spacing_mut().item_spacing.x = 8.0;
        if widgets::checkbox(ui, v.stash_untracked, "Untracked")
            .on_hover_text("Include untracked files (git stash -u)")
            .clicked()
        {
            act(bus, VcsAction::ToggleStashUntracked);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(10.0);
            let can = !snap.changes.is_empty();
            let resp = ui.add_enabled_ui(can, |ui| {
                widgets::button_sized(ui, ButtonKind::Accent, "Stash", Some(70.0), 30.0)
            });
            let tip = if can {
                "git stash push"
            } else {
                "No local changes"
            };
            if resp.inner.on_hover_text(tip).clicked() {
                act(bus, VcsAction::StashSave);
            }
        });
    });
    ui.add_space(6.0);
    if snap.stashes.is_empty() {
        hint_row(
            ui,
            "No stashes. Stash puts your local changes aside and restores a clean work tree.",
        );
        return;
    }
    ui.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::vertical()
        .id_salt("vcs_stashes")
        .auto_shrink(false)
        .show(ui, |ui| {
            for s in &snap.stashes {
                stash_row(ui, s, bus);
            }
        });
}

fn stash_row(ui: &mut Ui, s: &StashEntry, bus: &mut CommandBus) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::hover());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 0.0, theme::HOVER);
    }
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, theme::BG_BUTTON),
    );
    // Name and buttons on the first line, the message across the second.
    let buttons_w = 170.0;
    let text_w = rect.width() - 20.0;
    ui.painter().text(
        pos2(rect.left() + 10.0, rect.top() + 9.0),
        Align2::LEFT_TOP,
        format!("stash@{{{}}} · {}", s.index, s.short),
        theme::mono(11.5),
        theme::TEXT_DIM,
    );
    ui.painter().text(
        pos2(rect.left() + 10.0, rect.top() + 33.0),
        Align2::LEFT_TOP,
        widgets::elide(ui, &s.message, theme::ui_font(12.5), text_w),
        theme::ui_font(12.5),
        theme::TEXT,
    );
    let b = Rect::from_min_max(
        pos2(rect.right() - buttons_w, rect.top()),
        pos2(rect.right() - 10.0, rect.top() + 30.0),
    );
    let mut bui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(b)
            .layout(Layout::right_to_left(Align::Center)),
    );
    bui.spacing_mut().item_spacing.x = 6.0;
    if bar_button(&mut bui, "Drop", None)
        .on_hover_text("Delete this stash")
        .clicked()
    {
        act(bus, VcsAction::StashDrop(s.index));
    }
    if bar_button(&mut bui, "Pop", None)
        .on_hover_text("Apply and delete")
        .clicked()
    {
        act(bus, VcsAction::StashPop(s.index));
    }
    if bar_button(&mut bui, "Apply", None)
        .on_hover_text("Apply and keep the stash")
        .clicked()
    {
        act(bus, VcsAction::StashApply(s.index));
    }
}

/// Remotes tab: each remote with Fetch / Edit / Remove, and a form that
/// adds a remote or changes an existing one's URL.
fn remotes_panel(ui: &mut Ui, v: &VcsState, snap: &RepoSnapshot, bus: &mut CommandBus) {
    let editing = snap.remotes.iter().any(|r| r.name == v.remote_name.trim());
    section_header(ui, &format!("Remotes · {}", snap.remotes.len()));
    ui.add_space(6.0);
    // Name and Add on the first row, the URL below: the sidebar is narrow.
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.spacing_mut().item_spacing.x = 8.0;
        let w = (ui.available_width() - 92.0).max(80.0);
        if let Some(n) =
            widgets::text_input(ui, "remote_name", &v.remote_name, w, "Name (origin)", false)
        {
            act(bus, VcsAction::RemoteName(n));
        }
        let ok = !v.remote_name.trim().is_empty() && !v.remote_url.trim().is_empty();
        let (label, tip) = if editing {
            ("Save", "Change this remote's URL")
        } else {
            ("Add", "git remote add")
        };
        let resp = ui.add_enabled_ui(ok, |ui| {
            widgets::button_sized(ui, ButtonKind::Accent, label, Some(64.0), 30.0)
        });
        if resp.inner.on_hover_text(tip).clicked() {
            act(bus, VcsAction::RemoteSave);
        }
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        let w = (ui.available_width() - 10.0).max(100.0);
        if let Some(u) = widgets::text_input(
            ui,
            "remote_url",
            &v.remote_url,
            w,
            "https://… or git@host:user/repo.git",
            true,
        ) {
            act(bus, VcsAction::RemoteUrl(u));
        }
    });
    ui.add_space(6.0);
    if snap.remotes.is_empty() {
        hint_row(
            ui,
            "No remotes. Add one (usually named origin) to push and pull.",
        );
        return;
    }
    let idle = v.busy.is_none();
    ui.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::vertical()
        .id_salt("vcs_remotes")
        .auto_shrink(false)
        .show(ui, |ui| {
            for r in &snap.remotes {
                remote_row(ui, r, idle, bus);
            }
        });
}

fn remote_row(ui: &mut Ui, r: &RemoteInfo, idle: bool, bus: &mut CommandBus) {
    // Name and buttons on the first line, the URLs across the lines below.
    let h = if r.push_url.is_some() { 70.0 } else { 54.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 0.0, theme::HOVER);
    }
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, theme::BG_BUTTON),
    );
    let buttons_w = 190.0;
    let text_w = rect.width() - 20.0;
    ui.painter().text(
        pos2(rect.left() + 10.0, rect.top() + 8.0),
        Align2::LEFT_TOP,
        widgets::elide(
            ui,
            &r.name,
            theme::semibold(13.0),
            rect.width() - buttons_w - 20.0,
        ),
        theme::semibold(13.0),
        theme::TEXT_EMPHASIS,
    );
    ui.painter().text(
        pos2(rect.left() + 10.0, rect.top() + 33.0),
        Align2::LEFT_TOP,
        widgets::elide(ui, &r.url, theme::mono(11.5), text_w),
        theme::mono(11.5),
        theme::TEXT_SECONDARY,
    );
    if let Some(p) = &r.push_url {
        ui.painter().text(
            pos2(rect.left() + 10.0, rect.top() + 50.0),
            Align2::LEFT_TOP,
            widgets::elide(ui, &format!("push: {p}"), theme::mono(11.5), text_w),
            theme::mono(11.5),
            theme::TEXT_DIM,
        );
    }
    let b = Rect::from_min_max(
        pos2(rect.right() - buttons_w, rect.top()),
        pos2(rect.right() - 10.0, rect.top() + 30.0),
    );
    let mut bui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(b)
            .layout(Layout::right_to_left(Align::Center)),
    );
    bui.spacing_mut().item_spacing.x = 6.0;
    if bar_button(&mut bui, "Remove", None)
        .on_hover_text(format!("git remote remove {}", r.name))
        .clicked()
    {
        act(bus, VcsAction::RemoteRemove(r.name.clone()));
    }
    if bar_button(&mut bui, "Edit", None).clicked() {
        act(bus, VcsAction::RemoteEdit(r.name.clone()));
    }
    bui.add_enabled_ui(idle, |ui| {
        if bar_button(ui, "Fetch", None)
            .on_hover_text(format!("git fetch {} --prune", r.name))
            .clicked()
        {
            act(bus, VcsAction::FetchRemote(r.name.clone()));
        }
    });
}

fn author_dot(author: &str) -> egui::Color32 {
    let h = author
        .bytes()
        .fold(0usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize));
    DOTS[h % DOTS.len()]
}

fn commit_row(
    ui: &mut Ui,
    c: &CommitInfo,
    i: usize,
    selected: bool,
    now: u64,
    bus: &mut CommandBus,
) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, 0.0, theme::SELECTION);
    } else if resp.hovered() {
        p.rect_filled(rect, 0.0, theme::HOVER);
    }
    p.hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, theme::BG_CARD),
    );
    let cy = rect.center().y;
    p.circle_filled(pos2(rect.left() + 15.0, cy), 4.0, author_dot(&c.author));
    let mut x = rect.left() + 28.0;
    for r in &c.refs {
        let g = p.layout_no_wrap(r.clone(), theme::ui_font(11.0), theme::TEXT_EMPHASIS);
        let chip = Rect::from_min_size(pos2(x, cy - 9.0), vec2(g.size().x + 10.0, 18.0));
        p.rect_filled(chip, 3.0, theme::BG_BUTTON);
        p.galley(
            pos2(chip.left() + 5.0, cy - g.size().y / 2.0),
            g,
            theme::TEXT_EMPHASIS,
        );
        x = chip.right() + 6.0;
    }
    let when = daedalus_core::welcome::relative_time(now, c.time.max(0) as u64);
    let right = rect.right() - 10.0;
    p.text(
        pos2(right, cy),
        Align2::RIGHT_CENTER,
        &when,
        theme::ui_font(13.0),
        theme::TEXT_DIM,
    );
    let author_right = right - 80.0;
    let a = p.text(
        pos2(author_right, cy),
        Align2::RIGHT_CENTER,
        &c.author,
        theme::ui_font(13.0),
        theme::TEXT_DIM,
    );
    let color = if selected {
        theme::TEXT_EMPHASIS
    } else {
        theme::TEXT
    };
    let max = (a.left() - 12.0 - x).max(20.0);
    let summary = widgets::elide(ui, &c.summary, theme::ui_font(13.0), max);
    p.text(
        pos2(x, cy),
        Align2::LEFT_CENTER,
        summary,
        theme::ui_font(13.0),
        color,
    );
    if resp.clicked() {
        act(bus, VcsAction::SelectCommit(i));
    }
    resp.on_hover_text(format!("{}  {}\n\n{}", c.short, c.author, c.message));
}

fn commit_details(ui: &mut Ui, c: &CommitInfo) {
    let r = ui.available_rect_before_wrap();
    ui.painter().rect_filled(r, 0.0, theme::BG_CARD);
    ui.painter()
        .hline(r.x_range(), r.top(), Stroke::new(1.0, theme::BORDER));
    let mut d = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(r.shrink2(vec2(12.0, 8.0)))
            .layout(Layout::top_down(Align::Min)),
    );
    d.spacing_mut().item_spacing.y = 4.0;
    widgets::text(
        &mut d,
        format!(
            "{} · {} · {} parent{}",
            c.short,
            c.author,
            c.parents,
            if c.parents == 1 { "" } else { "s" }
        ),
        theme::mono(12.0),
        theme::TEXT_SECONDARY,
    );
    ScrollArea::vertical()
        .id_salt("vcs_commit_msg")
        .show(&mut d, |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(&c.message)
                        .font(theme::mono(12.0))
                        .color(theme::TEXT),
                )
                .wrap()
                .selectable(true),
            );
        });
}

fn commit_panel(
    ui: &mut Ui,
    state: &AppState,
    v: &VcsState,
    snap: &RepoSnapshot,
    bus: &mut CommandBus,
) {
    let n = snap.changes.len();
    section_header(
        ui,
        &format!("Commit · {n} changed file{}", if n == 1 { "" } else { "s" }),
    );
    // Keep ~150 px for message, options and buttons; files get the rest.
    let files_h = ((n.max(1) as f32) * FILE_H + 16.0)
        .min((ui.available_height() - 150.0).max(42.0))
        .min(ui.available_height() * 0.5);
    let (files_rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), files_h), Sense::hover());
    ui.painter().hline(
        files_rect.x_range(),
        files_rect.bottom() - 0.5,
        Stroke::new(1.0, theme::BORDER),
    );
    let mut fui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(files_rect.shrink2(vec2(0.0, 8.0)))
            .layout(Layout::top_down(Align::Min)),
    );
    if n == 0 {
        fui.horizontal(|ui| {
            ui.add_space(10.0);
            widgets::text(
                ui,
                "No local changes",
                theme::ui_font(13.0),
                theme::TEXT_SECONDARY,
            );
        });
    } else {
        fui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::vertical()
            .id_salt("vcs_changes")
            .auto_shrink(false)
            .show_rows(&mut fui, FILE_H, n, |ui, range| {
                for c in &snap.changes[range] {
                    change_row(ui, v, c, bus);
                }
            });
    }

    // Message, options and buttons: buttons and options are pinned to the
    // bottom so a short panel shrinks the message box, never the buttons.
    let area = ui.available_rect_before_wrap().shrink(12.0);
    let buttons = Rect::from_min_max(pos2(area.left(), area.bottom() - 30.0), area.max);
    let options = Rect::from_min_max(
        pos2(area.left(), buttons.top() - 26.0),
        pos2(area.right(), buttons.top() - 6.0),
    );
    let show_label = options.top() - area.top() > 70.0;
    let msg_top = if show_label {
        area.top() + 24.0
    } else {
        area.top()
    };
    let msg_rect = Rect::from_min_max(
        pos2(area.left(), msg_top),
        pos2(area.right(), (options.top() - 8.0).max(msg_top + 24.0)),
    );
    if show_label {
        let mut l = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_max(area.min, pos2(area.right(), msg_top)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        widgets::field_label(&mut l, "Commit message");
        if n > 0 {
            let all = v.included.len() == n;
            l.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if all { "Exclude all" } else { "Include all" };
                if widgets::link(ui, label).clicked() {
                    act(bus, VcsAction::IncludeAll(!all));
                }
            });
        }
    }
    let mut msg = v.message.clone();
    let edit = egui::TextEdit::multiline(&mut msg)
        .id_salt("vcs_message")
        .font(theme::mono(12.0))
        .text_color(theme::TEXT_EMPHASIS)
        .hint_text(
            RichText::new("Commit message: summary line, blank line, details")
                .color(theme::TEXT_DIM),
        )
        .margin(egui::Margin::symmetric(10, 6));
    let resp = ui.put(msg_rect, edit);
    if resp.changed() {
        act(bus, VcsAction::SetMessage(msg));
    }
    let ctrl_enter =
        resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.command);

    let mut o = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(options)
            .layout(Layout::left_to_right(Align::Center)),
    );
    o.spacing_mut().item_spacing.x = 14.0;
    if widgets::checkbox(&mut o, v.amend, "Amend")
        .on_hover_text("Rewrite the last commit")
        .clicked()
    {
        act(bus, VcsAction::ToggleAmend);
    }
    if widgets::checkbox(&mut o, v.sign_off, "Sign off").clicked() {
        act(bus, VcsAction::ToggleSignOff);
    }
    if widgets::checkbox(&mut o, v.run_hooks, "Pre-commit checks")
        .on_hover_text("Run .git/hooks/pre-commit, when present")
        .clicked()
    {
        act(bus, VcsAction::ToggleHooks);
    }

    let mut b = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(buttons)
            .layout(Layout::right_to_left(Align::Center)),
    );
    b.spacing_mut().item_spacing.x = 8.0;
    let ready =
        v.busy.is_none() && !v.message.trim().is_empty() && (!v.included.is_empty() || v.amend);
    let label = if v.amend { "Amend Commit" } else { "Commit" };
    b.add_enabled_ui(ready, |ui| {
        if widgets::button(ui, ButtonKind::Accent, label)
            .on_hover_text("Ctrl+Enter")
            .clicked()
        {
            act(bus, VcsAction::Commit);
        }
        if widgets::button(ui, ButtonKind::Secondary, "Commit & Push…").clicked() {
            act(bus, VcsAction::CommitAndPush);
        }
    });
    if snap.identity.is_none() {
        let w = b.available_width();
        let text = widgets::elide(
            &b,
            "Set git user.name / user.email to commit",
            theme::ui_font(12.0),
            w,
        );
        widgets::text(&mut b, text, theme::ui_font(12.0), theme::WARNING)
            .on_hover_text("git config --global user.name / user.email");
    } else if state.status.error && !state.status.activity.is_empty() {
        let w = b.available_width();
        let text = widgets::elide(&b, &state.status.activity, theme::ui_font(12.0), w);
        widgets::text(&mut b, text, theme::ui_font(12.0), theme::ERROR);
    }
    if ctrl_enter && ready {
        act(bus, VcsAction::Commit);
    }
}

fn change_row(ui: &mut Ui, v: &VcsState, c: &daedalus_core::vcs::FileChange, bus: &mut CommandBus) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), FILE_H), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 0.0, theme::HOVER);
    }
    // Tick box.
    let on = v.included.contains(&c.path);
    let bx = Rect::from_center_size(pos2(rect.left() + 18.0, rect.center().y), vec2(12.0, 12.0));
    let box_resp = ui.interact(bx.expand(4.0), resp.id.with("tick"), Sense::click());
    if on {
        ui.painter().rect_filled(bx, 3.0, theme::ACCENT);
        ui.painter().text(
            bx.center(),
            Align2::CENTER_CENTER,
            "✓",
            theme::ui_font(10.0),
            theme::BG_EDITOR,
        );
    } else {
        ui.painter().rect_stroke(
            bx,
            3.0,
            Stroke::new(1.0, theme::TEXT_DIM),
            egui::StrokeKind::Inside,
        );
    }
    let cy = rect.center().y;
    ui.painter().text(
        pos2(rect.left() + 34.0, cy),
        Align2::LEFT_CENTER,
        c.kind.letter(),
        theme::semibold(13.0),
        change_color(c.kind),
    );
    let name_color = if c.kind == ChangeKind::Deleted {
        theme::TEXT_DIM
    } else {
        theme::TEXT
    };
    ui.painter().text(
        pos2(rect.left() + 50.0, cy),
        Align2::LEFT_CENTER,
        &c.path,
        theme::ui_font(13.0),
        name_color,
    );
    if box_resp.clicked() {
        act(bus, VcsAction::ToggleInclude(c.path.clone()));
    } else if resp.double_clicked() {
        act(bus, VcsAction::ShowDiff(c.path.clone()));
    }
    resp.on_hover_text("Double-click to show the diff")
        .context_menu(|ui| {
            if ui.button("Show Diff").clicked() {
                act(bus, VcsAction::ShowDiff(c.path.clone()));
                ui.close();
            }
            if c.kind != ChangeKind::Deleted && ui.button("Open in Editor").clicked() {
                act(bus, VcsAction::OpenChange(c.path.clone()));
                ui.close();
            }
            ui.separator();
            let tip = if c.kind == ChangeKind::Untracked {
                "Rollback (deletes the new file)"
            } else {
                "Rollback"
            };
            if ui.button(tip).clicked() {
                act(bus, VcsAction::Rollback(c.path.clone()));
                ui.close();
            }
        });
}
