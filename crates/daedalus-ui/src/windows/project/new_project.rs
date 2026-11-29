//! New Project wizard: template picker, project details, review & create
//! (NewProject-1/2/3 artboards). The draft lives in `AppState::wizard`.

use daedalus_core::new_project::{
    self, Field, JDK_VERSIONS, KOTLIN_VERSIONS, ProgressState, Template, WizardState, WizardStep,
};
use daedalus_core::{AppState, BrowsePurpose, Command, CommandBus, WindowId, WizardAction};
use egui::{Align, Align2, Layout, Margin, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::windows::modal;
use crate::theme;
use crate::widgets::{self, ButtonKind};

const STEPPER_W: f32 = 220.0;

pub fn show(ctx: &egui::Context, state: &AppState, bus: &mut CommandBus) {
    let Some(w) = &state.wizard else {
        return;
    };
    let title = match w.step {
        WizardStep::Template => "New Project".to_owned(),
        WizardStep::Details => format!("New Project · {}", w.spec.template.title()),
        WizardStep::Review => "New Project · Review".to_owned(),
    };
    let mut cmds: Vec<Command> = Vec::new();
    let r = modal::show_bare(
        ctx,
        "new_project",
        &title,
        vec2(1000.0, 720.0),
        48.0,
        |ui| {
            let full = ui.max_rect();
            let nav = Rect::from_min_size(full.min, vec2(STEPPER_W, full.height()));
            ui.painter().vline(
                nav.right() + 0.5,
                nav.y_range(),
                Stroke::new(1.0, theme::BORDER),
            );
            let mut nav_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(nav.shrink2(vec2(18.0, 20.0)))
                    .layout(Layout::top_down(Align::Min)),
            );
            stepper(&mut nav_ui, w);
            let content = Rect::from_min_max(pos2(nav.right() + 1.0, full.top()), full.max);
            let (px, py) = if w.step == WizardStep::Template {
                (22.0, 20.0)
            } else {
                (26.0, 22.0)
            };
            let inner = content.shrink2(vec2(px, py));
            let footer = Rect::from_min_max(pos2(inner.left(), inner.bottom() - 46.0), inner.max);
            let body = Rect::from_min_max(inner.min, pos2(inner.right(), footer.top() - 4.0));
            let mut body_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(body)
                    .layout(Layout::top_down(Align::Min)),
            );
            body_ui.set_clip_rect(body);
            match w.step {
                WizardStep::Template => templates(&mut body_ui, w, &mut cmds),
                WizardStep::Details => details(&mut body_ui, w, &mut cmds),
                WizardStep::Review => review(&mut body_ui, w),
            }
            ui.painter().hline(
                footer.x_range(),
                footer.top() + 0.5,
                Stroke::new(1.0, theme::BORDER),
            );
            let mut foot = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(Rect::from_min_max(
                        pos2(footer.left(), footer.top() + 16.0),
                        footer.max,
                    ))
                    .layout(Layout::right_to_left(Align::Center)),
            );
            foot.spacing_mut().item_spacing.x = 8.0;
            footer_buttons(&mut foot, w, &mut cmds);
        },
    );
    if r.dismissed && !w.creating {
        cmds.push(Command::CloseWindow(WindowId::NewProject));
    }
    for c in cmds {
        bus.push(c);
    }
}

fn act(cmds: &mut Vec<Command>, a: WizardAction) {
    cmds.push(Command::Wizard(a));
}

fn footer_buttons(ui: &mut Ui, w: &WizardState, cmds: &mut Vec<Command>) {
    let busy = w.creating;
    match w.step {
        WizardStep::Review => {
            ui.add_enabled_ui(!busy, |ui| {
                if widgets::button(ui, ButtonKind::Accent, "Create").clicked() {
                    act(cmds, WizardAction::Create);
                }
            });
        }
        _ => {
            ui.add_enabled_ui(w.can_advance(), |ui| {
                if widgets::button(ui, ButtonKind::Accent, "Next").clicked() {
                    act(cmds, WizardAction::Next);
                }
            });
        }
    }
    ui.add_enabled_ui(!busy, |ui| {
        if widgets::button(ui, ButtonKind::Secondary, "Cancel").clicked() {
            cmds.push(Command::CloseWindow(WindowId::NewProject));
        }
        if w.step != WizardStep::Template
            && widgets::button(ui, ButtonKind::Secondary, "Back").clicked()
        {
            act(cmds, WizardAction::Back);
        }
    });
    // Enter advances, like the default button of a native wizard.
    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.is_none());
    if enter && !busy && w.can_advance() && !ui.ctx().egui_wants_keyboard_input() {
        act(
            cmds,
            if w.step == WizardStep::Review {
                WizardAction::Create
            } else {
                WizardAction::Next
            },
        );
    }
}

fn stepper(ui: &mut Ui, w: &WizardState) {
    let current = w.step.index();
    for (i, step) in WizardStep::ALL.into_iter().enumerate() {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
        let c = pos2(rect.left() + 11.0, rect.center().y);
        let p = ui.painter();
        let (fill, text) = match i.cmp(&current) {
            std::cmp::Ordering::Less => (Some(theme::SUCCESS), theme::TEXT_SECONDARY),
            std::cmp::Ordering::Equal => (Some(theme::ACCENT), theme::TEXT_EMPHASIS),
            std::cmp::Ordering::Greater => (None, theme::TEXT_SECONDARY),
        };
        match fill {
            Some(f) => {
                p.circle_filled(c, 11.0, f);
            }
            None => {
                p.circle_stroke(c, 10.5, Stroke::new(1.0, theme::BORDER_BUTTON));
            }
        }
        if i < current {
            let pts = vec![
                c + vec2(-4.5, 0.0),
                c + vec2(-1.5, 3.5),
                c + vec2(4.5, -3.5),
            ];
            p.add(egui::Shape::line(pts, Stroke::new(1.8, theme::BG_EDITOR)));
        } else {
            p.text(
                c,
                Align2::CENTER_CENTER,
                (i + 1).to_string(),
                theme::semibold(12.0),
                if fill.is_some() {
                    theme::BG_EDITOR
                } else {
                    theme::TEXT_SECONDARY
                },
            );
        }
        p.text(
            pos2(rect.left() + 32.0, rect.center().y),
            Align2::LEFT_CENTER,
            step.title(),
            theme::ui_font(13.0),
            text,
        );
    }
    if w.step == WizardStep::Template {
        ui.add_space(28.0);
        info_card(
            ui,
            "Templates set up the build file, run configuration and a starter file. You can change everything later.",
        );
    }
}

fn info_card(ui: &mut Ui, text: &str) {
    egui::Frame::new()
        .fill(theme::BG_CARD)
        .corner_radius(6)
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(
                egui::Label::new(
                    egui::RichText::new(text)
                        .font(theme::ui_font(12.0))
                        .color(theme::TEXT_SECONDARY),
                )
                .wrap(),
            );
        });
}

fn languages(w: &WizardState) -> Vec<&'static str> {
    let mut v: Vec<&'static str> = Vec::new();
    for t in Template::all() {
        let l = t.language();
        if !l.is_empty() && !v.contains(&l) && w.offers(l) {
            v.push(l);
        }
    }
    // Then every other language the IDE knows: Any Language covers them.
    let mut rest: Vec<&'static str> = daedalus_core::language::Language::every()
        .filter(|l| *l != daedalus_core::language::Language::PlainText)
        .map(|l| l.display_name())
        .filter(|l| !v.contains(l) && w.offers(l))
        .collect();
    rest.sort_unstable_by_key(|l| l.to_lowercase());
    v.extend(rest);
    v
}

fn templates(ui: &mut Ui, w: &WizardState, cmds: &mut Vec<Command>) {
    ui.horizontal(|ui| {
        let lang_w = 150.0;
        let search_w = ui.available_width() - lang_w - 90.0;
        if let Some(f) = widgets::text_input(
            ui,
            "np_search",
            &w.filter,
            search_w,
            "Search templates or languages",
            false,
        ) {
            act(cmds, WizardAction::SetFilter(f));
        }
        widgets::text(ui, "Language:", theme::ui_font(13.0), theme::TEXT_SECONDARY);
        let langs = languages(w);
        let mut opts: Vec<(&str, bool)> = vec![("All", w.language.is_none())];
        opts.extend(langs.iter().map(|l| (*l, w.language == Some(*l))));
        if let Some(i) = widgets::dropdown(
            ui,
            "np_lang",
            w.language.unwrap_or("All"),
            lang_w - 24.0,
            &opts,
        ) {
            act(
                cmds,
                WizardAction::SetLanguage(if i == 0 { None } else { Some(langs[i - 1]) }),
            );
        }
    });
    ui.add_space(16.0);
    let visible = w.visible_templates();
    if visible.is_empty() {
        widgets::text(
            ui,
            "No templates match.",
            theme::ui_font(13.0),
            theme::TEXT_SECONDARY,
        );
        return;
    }
    // About 40 templates: the grid scrolls inside the dialog.
    egui::ScrollArea::vertical()
        .id_salt("np_templates")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let gap = 12.0;
            let cols = 3;
            let cw = (ui.available_width() - gap * (cols - 1) as f32) / cols as f32;
            let ch = 66.0;
            let top = ui.cursor().top();
            let left = ui.max_rect().left();
            for (i, t) in visible.iter().enumerate() {
                let (row, col) = (i / cols, i % cols);
                let rect = Rect::from_min_size(
                    pos2(
                        left + col as f32 * (cw + gap),
                        top + row as f32 * (ch + gap),
                    ),
                    vec2(cw, ch),
                );
                let resp = ui.interact(rect, ui.scope_id().with(("tpl", *t)), Sense::click());
                let selected = *t == w.spec.template;
                let p = ui.painter();
                p.rect_filled(
                    rect,
                    8.0,
                    if resp.hovered() {
                        theme::HOVER
                    } else {
                        theme::BG_CARD
                    },
                );
                let border = if selected {
                    theme::ACCENT
                } else {
                    theme::BORDER_INPUT
                };
                if *t == Template::Empty && !selected {
                    dashed_rect(p, rect.shrink(0.5), border);
                } else {
                    p.rect_stroke(rect, 8.0, Stroke::new(1.0, border), StrokeKind::Inside);
                }
                p.text(
                    pos2(rect.left() + 14.0, rect.top() + 23.0),
                    Align2::LEFT_CENTER,
                    t.title(),
                    theme::semibold(13.0),
                    theme::TEXT_EMPHASIS,
                );
                p.text(
                    pos2(rect.left() + 14.0, rect.top() + 44.0),
                    Align2::LEFT_CENTER,
                    t.subtitle(),
                    theme::ui_font(12.0),
                    theme::TEXT_SECONDARY,
                );
                if resp.clicked() {
                    act(cmds, WizardAction::SelectTemplate(*t));
                }
                if resp.double_clicked() {
                    act(cmds, WizardAction::Next);
                }
            }
            let rows = visible.len().div_ceil(cols);
            ui.allocate_space(vec2(ui.available_width(), rows as f32 * (ch + gap)));
        });
}

fn dashed_rect(p: &egui::Painter, r: Rect, color: egui::Color32) {
    let stroke = Stroke::new(1.0, color);
    let pts = [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
        r.left_top(),
    ];
    for seg in pts.windows(2) {
        p.extend(egui::Shape::dashed_line(
            &[seg[0], seg[1]],
            stroke,
            5.0,
            4.0,
        ));
    }
}

fn details(ui: &mut Ui, w: &WizardState, cmds: &mut Vec<Command>) {
    let spec = &w.spec;
    let t = spec.template;
    let err = spec.validate().err();
    let err_for = |f: Field| {
        err.as_ref()
            .filter(|(ef, _)| *ef == f)
            .map(|(_, m)| m.as_str())
    };
    let full = ui.available_width();
    let gap = 16.0;
    ui.spacing_mut().item_spacing = vec2(gap, 18.0);

    let half = (full - gap) / 2.0;
    ui.horizontal_top(|ui| {
        if let Some(n) = widgets::labelled_input(
            ui,
            "Project name",
            &spec.name,
            half,
            err_for(Field::Name),
            false,
        ) {
            act(cmds, WizardAction::SetName(n));
        }
        if let Some(label) = t.group_label()
            && let Some(g) =
                widgets::labelled_input(ui, label, &spec.group, half, err_for(Field::Group), false)
        {
            act(cmds, WizardAction::SetGroup(g));
        }
    });

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
        widgets::field_label(ui, "Location");
        ui.horizontal(|ui| {
            let loc = daedalus_core::project::tilde(&spec.location);
            let (changed, _) = widgets::text_input_sized(
                ui,
                "np_location",
                &loc,
                vec2(full - 100.0, 32.0),
                "",
                false,
                err_for(Field::Location).is_some(),
            );
            if let Some(l) = changed {
                act(cmds, WizardAction::SetLocation(l));
            }
            if widgets::button_sized(ui, ButtonKind::Secondary, "Browse…", Some(92.0), 32.0)
                .clicked()
            {
                cmds.push(Command::BrowseFolder(BrowsePurpose::ProjectLocation));
            }
        });
        if let Some(e) = err_for(Field::Location) {
            widgets::text(ui, e, theme::ui_font(12.0), theme::ERROR);
        }
    });

    let third = (full - 2.0 * gap) / 3.0;
    ui.horizontal_top(|ui| {
        labelled_dropdown(
            ui,
            "Build system",
            "np_build",
            spec.build_label(),
            third,
            t.build_options(),
            |i| act(cmds, WizardAction::SetBuild(i)),
        );
        if t.is_jvm() {
            labelled_dropdown(ui, "JDK", "np_jdk", &spec.jdk, third, &JDK_VERSIONS, |i| {
                act(cmds, WizardAction::SetJdk(JDK_VERSIONS[i].into()))
            });
        }
        if t.is_kotlin() {
            labelled_dropdown(
                ui,
                "Kotlin version",
                "np_kotlin",
                &spec.kotlin,
                third,
                &KOTLIN_VERSIONS,
                |i| act(cmds, WizardAction::SetKotlin(KOTLIN_VERSIONS[i].into())),
            );
        }
    });

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        widgets::field_label(ui, "Starter content");
        if t == Template::MazeSolver
            && widgets::checkbox(ui, spec.maze_starter, "Include a maze generator and solver")
                .clicked()
        {
            act(cmds, WizardAction::ToggleMazeStarter);
        }
        if t.has_tests()
            && widgets::checkbox(ui, spec.sample_tests, "Add sample unit tests").clicked()
        {
            act(cmds, WizardAction::ToggleSampleTests);
        }
        if widgets::checkbox(ui, spec.git_init, "Initialise a Git repository").clicked() {
            act(cmds, WizardAction::ToggleGit);
        }
    });

    let hint = match t {
        _ if t.is_kotlin() => Some(
            "The JDK and Kotlin versions are pinned in gradle/libs.versions.toml, so teammates build with the same toolchain.",
        ),
        Template::JavaApplication => Some(
            "The JDK release is set in the build file; Run uses Maven's exec plugin or Gradle's application plugin.",
        ),
        Template::PythonPackage => {
            Some("Run uses `uv run`, which creates the virtual environment on first use.")
        }
        Template::TypeScriptWeb => Some(
            "Run starts the Vite dev server (`npm run dev`); run `npm install` first in the Terminal.",
        ),
        Template::CppCmake => Some(
            "Add a Shell command run configuration for your CMake build, e.g. `cmake -B build && cmake --build build`.",
        ),
        _ => None,
    };
    if let Some(h) = hint {
        let rest = ui.available_rect_before_wrap();
        let card_h = 44.0;
        if rest.height() > card_h + 18.0 {
            let mut c = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(Rect::from_min_max(
                        pos2(rest.left(), rest.bottom() - card_h - 4.0),
                        rest.max,
                    ))
                    .layout(Layout::top_down(Align::Min)),
            );
            info_card(&mut c, h);
        }
    }
}

fn labelled_dropdown(
    ui: &mut Ui,
    label: &str,
    id: &str,
    current: &str,
    width: f32,
    options: &[&str],
    mut on_pick: impl FnMut(usize),
) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        widgets::field_label(ui, label);
        let opts: Vec<(&str, bool)> = options.iter().map(|o| (*o, *o == current)).collect();
        ui.add_enabled_ui(options.len() > 1, |ui| {
            if let Some(i) = widgets::dropdown(ui, id, current, width - 24.0, &opts) {
                on_pick(i);
            }
        });
    });
}

fn review(ui: &mut Ui, w: &WizardState) {
    let spec = &w.spec;
    ui.spacing_mut().item_spacing.y = 4.0;
    widgets::text(
        ui,
        format!("Ready to create {}", spec.name.trim()),
        theme::semibold(16.0),
        theme::TEXT_EMPHASIS,
    );
    widgets::text(
        ui,
        "Review the settings. You can change them later in Project Structure.",
        theme::ui_font(13.0),
        theme::TEXT_SECONDARY,
    );
    ui.add_space(12.0);
    let rows = new_project::review_rows(spec);
    widgets::card(ui, Margin::symmetric(16, 6), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let n = rows.len();
        for (i, (k, v)) in rows.iter().enumerate() {
            widgets::kv_row(ui, k, v, *k == "Location", i + 1 == n, theme::BG_EDITOR);
        }
    });
    if w.progress.is_empty() && !w.creating {
        return;
    }
    ui.add_space(16.0);
    widgets::card(ui, Margin::same(14), |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        let failed = w.progress.iter().any(|p| p.state == ProgressState::Failed);
        widgets::text(
            ui,
            if failed {
                "Could not create the project"
            } else {
                "Creating project"
            },
            theme::semibold(13.0),
            theme::TEXT_EMPHASIS,
        );
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
        ui.painter().rect_filled(bar, 3.0, theme::BG_EDITOR);
        let mut fill = bar;
        fill.set_width(bar.width() * w.fraction());
        ui.painter()
            .rect_filled(fill, 3.0, if failed { theme::ERROR } else { theme::ACCENT });
        // Last few lines, like the artboard's log.
        ui.spacing_mut().item_spacing.y = 2.0;
        let skip = w.progress.len().saturating_sub(6);
        for p in &w.progress[skip..] {
            let (mark, color, suffix) = match p.state {
                ProgressState::Done => ("✓", theme::SUCCESS, ""),
                ProgressState::Running => ("●", theme::ACCENT, "…"),
                ProgressState::Failed => ("✗", theme::ERROR, ""),
            };
            ui.add(
                egui::Label::new(
                    egui::RichText::new(format!("{mark} {}{suffix}", p.text))
                        .font(theme::mono(12.0))
                        .color(color),
                )
                .wrap(),
            );
        }
    });
}
