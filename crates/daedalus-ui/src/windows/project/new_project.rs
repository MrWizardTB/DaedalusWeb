//! New Project wizard in the IntelliJ IDEA style, kept in three steps:
//! 1. sidebar (New Project, Empty Project, Generators by language) with an
//!    overview and the file tree preview,
//! 2. an IDEA-like form (Language and Build system buttons, JDK, Advanced
//!    Settings, recent locations, which window to open in),
//! 3. review with the preview and progress.
//!
//! The draft lives in `AppState::wizard`.

use daedalus_core::new_project::{
    self, Field, JDK_VERSIONS, KOTLIN_VERSIONS, ProgressState, Template, WizardState, WizardStep,
};
use daedalus_core::{AppState, BrowsePurpose, Command, CommandBus, WindowId, WizardAction};
use egui::{Align, Align2, Layout, Margin, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, ButtonKind};
use crate::windows::modal;

const STEPPER_W: f32 = 200.0;
const SIDEBAR_W: f32 = 250.0;
const LABEL_W: f32 = 120.0;

pub fn show(ctx: &egui::Context, state: &AppState, bus: &mut CommandBus) {
    let Some(w) = &state.wizard else {
        return;
    };
    let title = match w.step {
        WizardStep::Template => "New Project".to_owned(),
        WizardStep::Details => format!("New Project · {}", entry_title(w)),
        WizardStep::Review => "New Project · Review".to_owned(),
    };
    let has_project = state.project.root.is_some();
    let mut cmds: Vec<Command> = Vec::new();
    let r = modal::show_bare(
        ctx,
        "new_project",
        &title,
        vec2(1040.0, 720.0),
        48.0,
        |ui| {
            let full = ui.max_rect();
            let nav = Rect::from_min_size(full.min, vec2(STEPPER_W, full.height()));
            ui.painter().rect_filled(nav, 0.0, theme::bg_bar());
            ui.painter().vline(
                nav.right() + 0.5,
                nav.y_range(),
                Stroke::new(1.0, theme::border()),
            );
            let mut nav_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(nav.shrink2(vec2(16.0, 20.0)))
                    .layout(Layout::top_down(Align::Min)),
            );
            stepper(&mut nav_ui, w);
            let content = Rect::from_min_max(pos2(nav.right() + 1.0, full.top()), full.max);
            let inner = content.shrink2(vec2(22.0, 18.0));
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
                WizardStep::Details => details(&mut body_ui, w, has_project, &mut cmds),
                WizardStep::Review => review(&mut body_ui, w, has_project),
            }
            ui.painter().hline(
                footer.x_range(),
                footer.top() + 0.5,
                Stroke::new(1.0, theme::border()),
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

/// What the sidebar shows as selected ("New Project", "Empty Project" or
/// the generator's title).
fn entry_title(w: &WizardState) -> String {
    if w.generic {
        w.spec.template.language().to_owned()
    } else if w.spec.template == Template::Empty {
        "Empty Project".to_owned()
    } else {
        w.spec.template.title().to_owned()
    }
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
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
        let c = pos2(rect.left() + 10.0, rect.center().y);
        let p = ui.painter();
        let (fill, text) = match i.cmp(&current) {
            std::cmp::Ordering::Less => (Some(theme::success()), theme::text_secondary()),
            std::cmp::Ordering::Equal => (Some(theme::ACCENT), theme::text_emphasis()),
            std::cmp::Ordering::Greater => (None, theme::text_secondary()),
        };
        match fill {
            Some(f) => {
                p.circle_filled(c, 10.0, f);
            }
            None => {
                p.circle_stroke(c, 9.5, Stroke::new(1.0, theme::border_button()));
            }
        }
        if i < current {
            let pts = vec![
                c + vec2(-4.0, 0.0),
                c + vec2(-1.2, 3.2),
                c + vec2(4.0, -3.2),
            ];
            p.add(egui::Shape::line(pts, Stroke::new(1.8, theme::bg_editor())));
        } else {
            p.text(
                c,
                Align2::CENTER_CENTER,
                (i + 1).to_string(),
                theme::semibold(11.0),
                if fill.is_some() {
                    theme::bg_editor()
                } else {
                    theme::text_secondary()
                },
            );
        }
        p.text(
            pos2(rect.left() + 28.0, rect.center().y),
            Align2::LEFT_CENTER,
            step.title(),
            theme::ui_font(13.0),
            text,
        );
    }
    ui.add_space(24.0);
    info_card(
        ui,
        match w.step {
            WizardStep::Template => {
                "New Project picks a language's standard layout; Generators add a framework. Double-click to continue."
            }
            WizardStep::Details => {
                "Your location, language, build system and JDK are remembered for the next project."
            }
            WizardStep::Review => "The tree shows every file that will be written.",
        },
    );
}

fn info_card(ui: &mut Ui, text: &str) {
    egui::Frame::new()
        .fill(theme::bg_card())
        .corner_radius(6)
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(
                egui::Label::new(
                    egui::RichText::new(text)
                        .font(theme::ui_font(12.0))
                        .color(theme::text_secondary()),
                )
                .wrap(),
            );
        });
}

// ---- step 1: sidebar + overview ------------------------------------------------

/// Icon of a language: the icon of its usual file.
fn lang_icon(lang: &str) -> icons::FileIcon {
    match new_project::language_named(lang) {
        Some(l) => icons::for_file(&format!("x.{}", l.primary_extension())),
        None => icons::FileIcon::Ui(Icon::Folder),
    }
}

/// Sidebar row: icon, label, selection fill.
fn side_row(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    icon: icons::FileIcon,
    label: &str,
    selected: bool,
    indent: f32,
) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
    let resp = ui.interact(rect, ui.scope_id().with(id), Sense::click());
    let bg = if selected {
        Some(theme::selection())
    } else if resp.hovered() {
        Some(theme::hover())
    } else {
        None
    };
    if let Some(bg) = bg {
        ui.painter().rect_filled(rect, 4.0, bg);
    }
    let x = rect.left() + 8.0 + indent;
    icons::paint_file(
        ui.painter(),
        icons::icon_rect(pos2(x + 7.0, rect.center().y), 14.0),
        icon,
        theme::text_secondary(),
    );
    ui.painter().text(
        pos2(x + 20.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        theme::ui_font(13.0),
        if selected {
            theme::text_emphasis()
        } else {
            theme::text()
        },
    );
    resp
}

fn group_header(ui: &mut Ui, text: &str) {
    ui.add_space(8.0);
    widgets::text(ui, text, theme::semibold(11.0), theme::text_dim());
    ui.add_space(2.0);
}

fn templates(ui: &mut Ui, w: &WizardState, cmds: &mut Vec<Command>) {
    let full = ui.max_rect();
    let side = Rect::from_min_size(full.min, vec2(SIDEBAR_W, full.height()));
    let right = Rect::from_min_max(pos2(side.right() + 20.0, full.top()), full.max);
    ui.painter().vline(
        side.right() + 10.5,
        side.y_range(),
        Stroke::new(1.0, theme::border()),
    );

    let mut s = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(side)
            .layout(Layout::top_down(Align::Min)),
    );
    if let Some(f) = widgets::text_input(
        &mut s,
        "np_search",
        &w.filter,
        SIDEBAR_W,
        "Search templates or languages",
        false,
    ) {
        act(cmds, WizardAction::SetFilter(f));
    }
    s.add_space(8.0);
    s.spacing_mut().item_spacing.y = 1.0;
    egui::ScrollArea::vertical()
        .id_salt("np_templates")
        .auto_shrink([false, false])
        .show(&mut s, |ui| {
            let empty = w.spec.template == Template::Empty && !w.generic;
            if w.filter.trim().is_empty() {
                let r = side_row(
                    ui,
                    "np_new",
                    icons::FileIcon::Ui(Icon::FolderOpen),
                    "New Project",
                    w.generic,
                    0.0,
                );
                if r.clicked() {
                    act(cmds, WizardAction::SelectNewProject);
                }
                if r.double_clicked() {
                    act(cmds, WizardAction::Next);
                }
                let r = side_row(
                    ui,
                    "np_empty",
                    icons::FileIcon::Ui(Icon::Folder),
                    "Empty Project",
                    empty,
                    0.0,
                );
                if r.clicked() {
                    act(cmds, WizardAction::SelectTemplate(Template::Empty));
                }
                if r.double_clicked() {
                    act(cmds, WizardAction::Next);
                }
            }
            group_header(ui, "GENERATORS");
            let groups = new_project::generator_groups(w);
            if groups.is_empty() {
                widgets::text(
                    ui,
                    "No templates match.",
                    theme::ui_font(13.0),
                    theme::text_secondary(),
                );
            }
            for (lang, list) in groups {
                widgets::text(ui, lang, theme::ui_font(11.0), theme::text_secondary());
                for t in list {
                    let selected = !w.generic && w.spec.template == t;
                    let r = side_row(ui, ("tpl", t), lang_icon(lang), t.title(), selected, 6.0);
                    if r.clicked() {
                        act(cmds, WizardAction::SelectTemplate(t));
                    }
                    if r.double_clicked() {
                        act(cmds, WizardAction::Next);
                    }
                }
            }
        });

    let mut r = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(right)
            .layout(Layout::top_down(Align::Min)),
    );
    overview(&mut r, w, cmds);
}

/// Language buttons (IDEA's segmented "Language:" row).
fn chip_row(
    ui: &mut Ui,
    options: &[&'static str],
    is_on: impl Fn(&str) -> bool,
    mut pick: impl FnMut(&'static str),
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for o in options {
            if seg_button(ui, o, is_on(o)).clicked() {
                pick(o);
            }
        }
    });
}

/// Outlined toggle button; accent border and tint when on.
fn seg_button(ui: &mut Ui, text: &str, on: bool) -> egui::Response {
    let font = if on {
        theme::semibold(12.5)
    } else {
        theme::ui_font(12.5)
    };
    let fg = if on {
        theme::text_emphasis()
    } else {
        theme::text()
    };
    let galley = ui.painter().layout_no_wrap(text.into(), font, fg);
    let (rect, resp) = ui.allocate_exact_size(galley.size() + vec2(22.0, 12.0), Sense::click());
    let p = ui.painter();
    let bg = if on {
        theme::selection()
    } else if resp.hovered() {
        theme::hover()
    } else {
        theme::bg_button()
    };
    p.rect_filled(rect, 5.0, bg);
    p.rect_stroke(
        rect,
        5.0,
        Stroke::new(
            1.0,
            if on {
                theme::ACCENT
            } else {
                theme::border_button()
            },
        ),
        StrokeKind::Inside,
    );
    p.galley(rect.center() - galley.size() / 2.0, galley, fg);
    resp
}

/// Every language of this edition, for an Empty Project.
fn edition_languages() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = daedalus_core::language::Language::every()
        .filter(|l| *l != daedalus_core::language::Language::PlainText)
        .map(|l| l.display_name())
        .filter(|l| daedalus_core::edition::offers_language(l))
        .collect();
    v.sort_unstable_by_key(|l| l.to_lowercase());
    v.dedup();
    v
}

fn overview(ui: &mut Ui, w: &WizardState, cmds: &mut Vec<Command>) {
    let t = w.spec.template;
    ui.spacing_mut().item_spacing.y = 6.0;
    let (title, sub) = if w.generic {
        (
            "New Project".to_owned(),
            "A project in the standard layout of a language. Pick the build system and JDK next."
                .to_owned(),
        )
    } else if t == Template::Empty {
        (
            "Empty Project".to_owned(),
            "src/, tests/, docs/ and a run configuration for any language.".to_owned(),
        )
    } else {
        (t.title().to_owned(), t.subtitle().to_owned())
    };
    widgets::text(ui, title, theme::semibold(18.0), theme::text_emphasis());
    widgets::text(ui, sub, theme::ui_font(13.0), theme::text_secondary());
    ui.add_space(10.0);
    if w.generic {
        widgets::field_label(ui, "Language");
        let langs = new_project::new_project_languages();
        chip_row(
            ui,
            &langs,
            |l| l == t.language(),
            |l| act(cmds, WizardAction::PickLanguage(l)),
        );
        ui.add_space(6.0);
    } else if t == Template::Empty {
        widgets::field_label(ui, "Language");
        let langs = edition_languages();
        let current = w.spec.language.map(|l| l.display_name());
        chip_row(
            ui,
            &langs,
            |l| current == Some(l),
            |l| act(cmds, WizardAction::SetEmptyLanguage(Some(l))),
        );
        ui.add_space(6.0);
    }
    let facts = [
        ("Template", t.title().to_owned()),
        ("Build", t.build_options().join(" · ")),
        (
            "Tests",
            if t.has_tests() {
                "sample tests available".to_owned()
            } else {
                "none".to_owned()
            },
        ),
    ];
    egui::Grid::new("np_facts")
        .spacing(vec2(14.0, 4.0))
        .show(ui, |ui| {
            for (k, v) in facts {
                widgets::text(ui, k, theme::ui_font(12.0), theme::text_dim());
                widgets::text(ui, v, theme::ui_font(12.0), theme::text());
                ui.end_row();
            }
        });
    ui.add_space(10.0);
    widgets::text(ui, "Files", theme::semibold(13.0), theme::text_emphasis());
    file_tree(ui, &w.spec, "np_tree_1");
}

/// The preview: every file the project gets, as the Project tree shows it.
fn file_tree(ui: &mut Ui, spec: &new_project::ProjectSpec, id: &str) {
    let rows = new_project::preview_tree(spec);
    egui::Frame::new()
        .fill(theme::bg_editor())
        .stroke(Stroke::new(1.0, theme::border()))
        .corner_radius(6)
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::ScrollArea::vertical()
                .id_salt(id)
                .auto_shrink([false, false])
                .max_height(ui.available_height().max(120.0))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for r in &rows {
                        let (rect, _) = ui
                            .allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
                        let x = rect.left() + 4.0 + r.depth as f32 * 16.0;
                        let icon = if r.dir {
                            icons::FileIcon::Ui(if r.depth == 0 {
                                Icon::FolderOpen
                            } else {
                                Icon::Folder
                            })
                        } else {
                            icons::for_file(&r.name)
                        };
                        icons::paint_file(
                            ui.painter(),
                            icons::icon_rect(pos2(x + 7.0, rect.center().y), 14.0),
                            icon,
                            theme::text_secondary(),
                        );
                        ui.painter().text(
                            pos2(x + 20.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            &r.name,
                            if r.depth == 0 {
                                theme::semibold(12.5)
                            } else {
                                theme::mono(12.0)
                            },
                            if r.dir {
                                theme::text_emphasis()
                            } else {
                                theme::text()
                            },
                        );
                    }
                });
        });
}

// ---- step 2: IDEA-style form ---------------------------------------------------

/// One form row: right-aligned label, then the field.
fn form_row<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(LABEL_W, 30.0), Sense::hover());
        if !label.is_empty() {
            ui.painter().text(
                pos2(rect.right() - 4.0, rect.center().y),
                Align2::RIGHT_CENTER,
                format!("{label}:"),
                theme::ui_font(13.0),
                theme::text_secondary(),
            );
        }
        ui.vertical(add).inner
    })
    .inner
}

fn error_line(ui: &mut Ui, e: Option<&str>) {
    if let Some(e) = e {
        widgets::text(ui, e, theme::ui_font(12.0), theme::error());
    }
}

fn details(ui: &mut Ui, w: &WizardState, has_project: bool, cmds: &mut Vec<Command>) {
    let spec = &w.spec;
    let t = spec.template;
    let err = spec.validate().err();
    let err_for = |f: Field| {
        err.as_ref()
            .filter(|(ef, _)| *ef == f)
            .map(|(_, m)| m.as_str())
    };
    let field_w = (ui.available_width() - LABEL_W - 16.0).min(560.0);
    ui.spacing_mut().item_spacing = vec2(8.0, 12.0);

    egui::ScrollArea::vertical()
        .id_salt("np_details")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            form_row(ui, "Name", |ui| {
                let (changed, _) = widgets::text_input_sized(
                    ui,
                    "np_name",
                    &spec.name,
                    vec2(field_w, 30.0),
                    "",
                    false,
                    err_for(Field::Name).is_some(),
                );
                if let Some(n) = changed {
                    act(cmds, WizardAction::SetName(n));
                }
                error_line(ui, err_for(Field::Name));
            });

            form_row(ui, "Location", |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.horizontal(|ui| {
                    let recent = !w.recent_parents.is_empty();
                    let extra = if recent { 196.0 } else { 100.0 };
                    let loc = daedalus_core::project::tilde(&spec.location);
                    let (changed, _) = widgets::text_input_sized(
                        ui,
                        "np_location",
                        &loc,
                        vec2(field_w - extra, 30.0),
                        "",
                        false,
                        err_for(Field::Location).is_some(),
                    );
                    if let Some(l) = changed {
                        act(cmds, WizardAction::SetLocation(l));
                    }
                    if recent {
                        let labels: Vec<String> = w
                            .recent_parents
                            .iter()
                            .map(|p| daedalus_core::project::tilde(p))
                            .collect();
                        let opts: Vec<(&str, bool)> = labels
                            .iter()
                            .zip(&w.recent_parents)
                            .map(|(l, p)| (l.as_str(), *p == w.parent))
                            .collect();
                        if let Some(i) = widgets::dropdown(ui, "np_recent", "Recent", 64.0, &opts) {
                            act(cmds, WizardAction::SetParent(w.recent_parents[i].clone()));
                        }
                    }
                    if widgets::button_sized(ui, ButtonKind::Secondary, "Browse…", Some(86.0), 30.0)
                        .clicked()
                    {
                        cmds.push(Command::BrowseFolder(BrowsePurpose::ProjectLocation));
                    }
                });
                match err_for(Field::Location) {
                    Some(e) => error_line(ui, Some(e)),
                    None => {
                        widgets::text(
                            ui,
                            format!(
                                "Project will be created in: {}",
                                daedalus_core::project::tilde(&spec.location)
                            ),
                            theme::ui_font(12.0),
                            theme::text_dim(),
                        );
                    }
                }
            });

            form_row(ui, "", |ui| {
                if widgets::checkbox(ui, spec.git_init, "Create Git repository").clicked() {
                    act(cmds, WizardAction::ToggleGit);
                }
            });

            if w.generic {
                form_row(ui, "Language", |ui| {
                    ui.set_max_width(field_w);
                    chip_row(
                        ui,
                        &new_project::new_project_languages(),
                        |l| l == t.language(),
                        |l| act(cmds, WizardAction::PickLanguage(l)),
                    );
                });
            } else if t == Template::Empty {
                form_row(ui, "Language", |ui| {
                    ui.set_max_width(field_w);
                    let current = spec.language.map(|l| l.display_name());
                    chip_row(
                        ui,
                        &edition_languages(),
                        |l| current == Some(l),
                        |l| act(cmds, WizardAction::SetEmptyLanguage(Some(l))),
                    );
                });
            }

            form_row(ui, "Build system", |ui| {
                ui.set_max_width(field_w);
                let opts = t.build_options();
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for (i, o) in opts.iter().enumerate() {
                        if seg_button(ui, o, spec.build_label() == *o).clicked() {
                            act(cmds, WizardAction::SetBuild(i));
                        }
                    }
                });
            });

            if t.is_jvm() {
                form_row(ui, "JDK", |ui| {
                    dropdown(ui, "np_jdk", &spec.jdk, 160.0, &JDK_VERSIONS, |i| {
                        act(cmds, WizardAction::SetJdk(JDK_VERSIONS[i].into()))
                    });
                });
            }
            if t.is_kotlin() {
                form_row(ui, "Kotlin", |ui| {
                    dropdown(
                        ui,
                        "np_kotlin",
                        &spec.kotlin,
                        160.0,
                        &KOTLIN_VERSIONS,
                        |i| act(cmds, WizardAction::SetKotlin(KOTLIN_VERSIONS[i].into())),
                    );
                });
            }

            form_row(ui, "", |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                if t.has_tests()
                    && widgets::checkbox(ui, spec.sample_tests, "Add sample code and tests")
                        .clicked()
                {
                    act(cmds, WizardAction::ToggleSampleTests);
                }
            });

            form_row(ui, "Open in", |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if seg_button(ui, "This window", !w.new_window).clicked() {
                        act(cmds, WizardAction::SetNewWindow(false));
                    }
                    if seg_button(ui, "New window", w.new_window).clicked() {
                        act(cmds, WizardAction::SetNewWindow(true));
                    }
                });
                if w.new_window && !has_project {
                    widgets::text(
                        ui,
                        "No project is open, so it opens in this window.",
                        theme::ui_font(12.0),
                        theme::text_dim(),
                    );
                }
            });

            // Advanced Settings, collapsed like IDEA's.
            ui.add_space(4.0);
            let arrow = if w.advanced { "▾" } else { "▸" };
            let r = ui.add(
                egui::Label::new(
                    egui::RichText::new(format!("{arrow}  Advanced Settings"))
                        .font(theme::semibold(13.0))
                        .color(theme::text_emphasis()),
                )
                .sense(Sense::click()),
            );
            if r.clicked() {
                act(cmds, WizardAction::ToggleAdvanced);
            }
            if w.advanced {
                let names = daedalus_core::starters::Names::new(spec.name.trim());
                if let Some(label) = t.group_label() {
                    let label = if t.is_jvm() { "GroupId" } else { label };
                    form_row(ui, label, |ui| {
                        let (changed, _) = widgets::text_input_sized(
                            ui,
                            "np_group",
                            &spec.group,
                            vec2(field_w, 30.0),
                            "",
                            true,
                            err_for(Field::Group).is_some(),
                        );
                        if let Some(g) = changed {
                            act(cmds, WizardAction::SetGroup(g));
                        }
                        error_line(ui, err_for(Field::Group));
                    });
                }
                form_row(ui, "ArtifactId", |ui| {
                    widgets::text(ui, &names.kebab, theme::mono(12.5), theme::text());
                });
                form_row(ui, "Module name", |ui| {
                    widgets::text(ui, &names.snake, theme::mono(12.5), theme::text());
                });
            } else if let Some(e) = err_for(Field::Group) {
                // A bad package stays visible with the section closed.
                form_row(ui, "", |ui| error_line(ui, Some(e)));
            }

            if let Some(h) = hint(t) {
                ui.add_space(8.0);
                info_card(ui, h);
            }
        });
}

fn hint(t: Template) -> Option<&'static str> {
    match t {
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
    }
}

fn dropdown(
    ui: &mut Ui,
    id: &str,
    current: &str,
    width: f32,
    options: &[&str],
    mut on_pick: impl FnMut(usize),
) {
    let opts: Vec<(&str, bool)> = options.iter().map(|o| (*o, *o == current)).collect();
    ui.add_enabled_ui(options.len() > 1, |ui| {
        if let Some(i) = widgets::dropdown(ui, id, current, width - 24.0, &opts) {
            on_pick(i);
        }
    });
}

// ---- step 3: review ------------------------------------------------------------

fn review(ui: &mut Ui, w: &WizardState, has_project: bool) {
    let spec = &w.spec;
    let full = ui.max_rect();
    let left_w = (full.width() * 0.56).floor();
    let left = Rect::from_min_size(full.min, vec2(left_w, full.height()));
    let right = Rect::from_min_max(pos2(left.right() + 18.0, full.top()), full.max);

    let mut l = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(left)
            .layout(Layout::top_down(Align::Min)),
    );
    let ui = &mut l;
    ui.spacing_mut().item_spacing.y = 4.0;
    widgets::text(
        ui,
        format!("Ready to create {}", spec.name.trim()),
        theme::semibold(16.0),
        theme::text_emphasis(),
    );
    widgets::text(
        ui,
        "Review the settings. You can change them later in Project Structure.",
        theme::ui_font(13.0),
        theme::text_secondary(),
    );
    ui.add_space(12.0);
    let mut rows = new_project::review_rows(spec);
    rows.push((
        "Open in",
        if w.new_window && has_project {
            "New window".to_owned()
        } else {
            "This window".to_owned()
        },
    ));
    widgets::card(ui, Margin::symmetric(16, 6), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let n = rows.len();
        for (i, (k, v)) in rows.iter().enumerate() {
            widgets::kv_row(ui, k, v, *k == "Location", i + 1 == n, theme::bg_editor());
        }
    });
    if !w.progress.is_empty() || w.creating {
        ui.add_space(16.0);
        progress(ui, w);
    }

    let mut r = l.new_child(
        egui::UiBuilder::new()
            .max_rect(right)
            .layout(Layout::top_down(Align::Min)),
    );
    r.spacing_mut().item_spacing.y = 6.0;
    let n = new_project::preview_tree(spec)
        .iter()
        .filter(|r| !r.dir)
        .count();
    widgets::text(
        &mut r,
        format!("Files ({n})"),
        theme::semibold(13.0),
        theme::text_emphasis(),
    );
    file_tree(&mut r, spec, "np_tree_3");
}

fn progress(ui: &mut Ui, w: &WizardState) {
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
            theme::text_emphasis(),
        );
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
        ui.painter().rect_filled(bar, 3.0, theme::bg_editor());
        let mut fill = bar;
        fill.set_width(bar.width() * w.fraction());
        ui.painter().rect_filled(
            fill,
            3.0,
            if failed {
                theme::error()
            } else {
                theme::ACCENT
            },
        );
        ui.spacing_mut().item_spacing.y = 2.0;
        let skip = w.progress.len().saturating_sub(6);
        for p in &w.progress[skip..] {
            let (mark, color, suffix) = match p.state {
                ProgressState::Done => ("✓", theme::success(), ""),
                ProgressState::Running => ("●", theme::ACCENT, "…"),
                ProgressState::Failed => ("✗", theme::error(), ""),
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
