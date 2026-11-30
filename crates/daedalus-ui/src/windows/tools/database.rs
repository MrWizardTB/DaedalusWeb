//! Database tool window (Database artboard): database picker, connection
//! state, Run / Refresh; tables with their columns; a SQL editor; and the
//! result grid with row count and timing. Side by side when wide, stacked
//! when narrow.

use daedalus_core::database::DbTarget;
use daedalus_core::db_ui::DatabaseState;
use daedalus_core::mysql::MySqlConn;
use daedalus_core::{AppState, Command, CommandBus, DbAction, WindowId};
use egui::{Align2, Rect, RichText, ScrollArea, Sense, Stroke, Ui, pos2, vec2};

use crate::theme;
use crate::widgets;

const BAR_H: f32 = 38.0;
const TREE_W: f32 = 240.0;
const ROW_H: f32 = 24.0;
const GRID_ROW_H: f32 = 26.0;
const FOOT_H: f32 = 28.0;

fn act(bus: &mut CommandBus, a: DbAction) {
    bus.push(Command::Db(a));
}

pub fn show(ui: &mut Ui, state: &AppState, bus: &mut CommandBus) {
    let full = ui.available_rect_before_wrap();
    let db = &state.db;
    let bar = Rect::from_min_size(full.min, vec2(full.width(), BAR_H));
    toolbar(ui, bar, state, bus);
    let mut rest = Rect::from_min_max(pos2(full.left(), bar.bottom()), full.max);
    if let Some(form) = &db.mysql_form {
        let h = mysql_form(ui, rest, form, bus);
        rest.min.y += h;
    }
    if db.current.is_none() {
        let msg = if state.project.root.is_none() && db.targets.is_empty() {
            "Open a project to browse its databases, or add a MySQL connection (+ MySQL)."
        } else {
            "No database yet.\nAdd a .sqlite file and ↻ Refresh, put DB_* keys in .env,\nor add a MySQL / MariaDB connection (+ MySQL)."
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
    let wide = rest.width() >= 700.0;
    let (tree, work) = if wide {
        let t = Rect::from_min_size(rest.min, vec2(TREE_W, rest.height()));
        ui.painter().vline(
            t.right() + 0.5,
            t.y_range(),
            Stroke::new(1.0, theme::border()),
        );
        (
            t,
            Rect::from_min_max(pos2(t.right() + 1.0, rest.top()), rest.max),
        )
    } else {
        let h = (rest.height() * 0.32).clamp(90.0, 240.0);
        let t = Rect::from_min_size(rest.min, vec2(rest.width(), h));
        ui.painter().hline(
            t.x_range(),
            t.bottom() + 0.5,
            Stroke::new(1.0, theme::border()),
        );
        (
            t,
            Rect::from_min_max(pos2(rest.left(), t.bottom() + 1.0), rest.max),
        )
    };
    let mut tui = ui.new_child(egui::UiBuilder::new().max_rect(tree));
    tui.set_clip_rect(tree);
    tables(&mut tui, db, bus);

    // SQL editor on top, results below.
    let sql_h = (work.height() * 0.3).clamp(70.0, 180.0);
    let sql = Rect::from_min_size(
        work.min + vec2(10.0, 10.0),
        vec2(work.width() - 20.0, sql_h),
    );
    let mut sql_text = db.sql.clone();
    let edit = egui::TextEdit::multiline(&mut sql_text)
        .id_salt("db_sql")
        .font(theme::mono(13.0))
        .text_color(theme::text_emphasis())
        .hint_text(RichText::new("SELECT * FROM table;   Ctrl+Enter runs").color(theme::text_dim()))
        .margin(egui::Margin::symmetric(10, 8))
        .code_editor();
    let resp = ui.put(sql, edit);
    if resp.changed() {
        act(bus, DbAction::SetSql(sql_text));
    }
    if resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.command) {
        act(bus, DbAction::Run);
    }
    let grid = Rect::from_min_max(pos2(work.left(), sql.bottom() + 10.0), work.max);
    ui.painter().hline(
        grid.x_range(),
        grid.top() + 0.5,
        Stroke::new(1.0, theme::border()),
    );
    let mut gui = ui.new_child(egui::UiBuilder::new().max_rect(grid));
    gui.set_clip_rect(grid);
    results(&mut gui, db);
    ui.allocate_rect(full, Sense::hover());
}

fn toolbar(ui: &mut Ui, bar: Rect, state: &AppState, bus: &mut CommandBus) {
    let db = &state.db;
    ui.painter().rect_filled(bar, 0.0, theme::bg_bar());
    ui.painter().hline(
        bar.x_range(),
        bar.bottom() - 0.5,
        Stroke::new(1.0, theme::border()),
    );
    let mut t = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(bar.shrink2(vec2(12.0, 0.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    t.spacing_mut().item_spacing.x = 12.0;
    widgets::text(&mut t, "Database", theme::semibold(13.0), theme::accent());
    if let Some(cur) = &db.current {
        let name = match cur {
            DbTarget::Sqlite(p) => p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            DbTarget::MySql(c) => format!("🐬 {}", c.label()),
        };
        let resp = t.add(
            egui::Button::new(RichText::new(format!("{name} ▾")).color(theme::text_emphasis()))
                .fill(theme::bg_button())
                .corner_radius(4),
        );
        egui::Popup::menu(&resp).show(|ui| {
            ui.set_min_width(260.0);
            let root = state.project.root.clone().unwrap_or_default();
            for t in &db.targets {
                let label = match t {
                    DbTarget::Sqlite(_) => t.label(&root),
                    DbTarget::MySql(c) if c.from_env => format!("🐬 {}  (.env)", c.label()),
                    DbTarget::MySql(c) => format!("🐬 {}", c.label()),
                };
                ui.horizontal(|ui| {
                    if ui
                        .add(egui::Button::new(label).selected(Some(t) == db.current.as_ref()))
                        .clicked()
                    {
                        act(bus, DbAction::Select(t.clone()));
                        ui.close();
                    }
                    if let DbTarget::MySql(c) = t
                        && !c.from_env
                        && ui
                            .small_button("✕")
                            .on_hover_text("Forget this connection")
                            .clicked()
                    {
                        act(bus, DbAction::RemoveMySql(c.clone()));
                        ui.close();
                    }
                });
            }
        });
        let (dot, label, color) = match &db.schema {
            Some(Ok(_)) => ("●", "Connected", theme::success()),
            Some(Err(_)) => ("●", "Error", theme::error()),
            None => ("○", "Connecting…", theme::text_dim()),
        };
        let r = widgets::text(
            &mut t,
            format!("{dot} {label}"),
            theme::ui_font(12.0),
            color,
        );
        if let Some(Err(e)) = &db.schema {
            r.on_hover_text(e);
        } else if let Some(Ok(s)) = &db.schema {
            r.on_hover_text(s.version.clone());
        }
    }
    t.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if widgets::icon_toggle(
            ui,
            crate::icons::Icon::Minimize,
            theme::text_secondary(),
            false,
            "Hide",
            vec2(22.0, 22.0),
        )
        .clicked()
        {
            bus.push(Command::CloseWindow(WindowId::Database));
        }
        if ui
            .add(egui::Button::new("+ MySQL").selected(db.mysql_form.is_some()))
            .on_hover_text("Connect to a MySQL or MariaDB server (uses the mysql client on PATH)")
            .clicked()
        {
            act(bus, DbAction::ToggleMySqlForm);
        }
        if ui
            .button("↻ Refresh")
            .on_hover_text("Rescan the project and reload the schema")
            .clicked()
        {
            act(bus, DbAction::Refresh);
        }
        let can = db.current.is_some() && !db.running && !db.sql.trim().is_empty();
        if ui
            .add_enabled(
                can,
                egui::Button::new(RichText::new("▶ Run").color(theme::success())),
            )
            .on_hover_text("Ctrl+Enter in the editor")
            .clicked()
        {
            act(bus, DbAction::Run);
        }
        if db.running {
            ui.add(egui::Spinner::new().size(12.0));
        }
    });
}

fn tables(ui: &mut Ui, db: &DatabaseState, bus: &mut CommandBus) {
    let r = ui.max_rect();
    let (head, _) = ui.allocate_exact_size(vec2(r.width(), 28.0), Sense::hover());
    ui.painter().text(
        pos2(head.left() + 12.0, head.center().y),
        Align2::LEFT_CENTER,
        "Tables",
        theme::ui_font(12.0),
        theme::text_secondary(),
    );
    let schema = match &db.schema {
        Some(Ok(s)) => s,
        Some(Err(e)) => {
            ui.add(
                egui::Label::new(
                    RichText::new(e)
                        .color(theme::error())
                        .font(theme::ui_font(12.0)),
                )
                .wrap(),
            );
            return;
        }
        None => return,
    };
    ScrollArea::vertical()
        .id_salt("db_tables")
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for t in &schema.tables {
                let open = db.expanded.contains(&t.name);
                let (row, resp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(row, 0.0, theme::hover());
                }
                let p = ui.painter();
                p.text(
                    pos2(row.left() + 14.0, row.center().y),
                    Align2::CENTER_CENTER,
                    if open { "▾" } else { "▸" },
                    theme::ui_font(11.0),
                    theme::text_secondary(),
                );
                let name_r = p.text(
                    pos2(row.left() + 26.0, row.center().y),
                    Align2::LEFT_CENTER,
                    &t.name,
                    theme::ui_font(13.0),
                    if t.view {
                        theme::syntax::ty()
                    } else {
                        theme::text_emphasis()
                    },
                );
                let extra = match (t.view, t.rows) {
                    (true, _) => "view".to_owned(),
                    (false, Some(n)) if n > 100_000 => "100k+ rows".to_owned(),
                    (false, Some(n)) => format!("{n} rows"),
                    _ => String::new(),
                };
                if name_r.right() + 70.0 < row.right() {
                    p.text(
                        pos2(row.right() - 10.0, row.center().y),
                        Align2::RIGHT_CENTER,
                        extra,
                        theme::ui_font(11.0),
                        theme::text_dim(),
                    );
                }
                let resp = resp.on_hover_text("Click: columns · Double-click: query");
                if resp.double_clicked() {
                    act(bus, DbAction::QueryTable(t.name.clone()));
                } else if resp.clicked() {
                    act(bus, DbAction::ToggleTable(t.name.clone()));
                }
                if open {
                    for c in &t.columns {
                        let (cr, _) = ui
                            .allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
                        let p = ui.painter();
                        let key = if c.primary_key { "🔑" } else { "·" };
                        p.text(
                            pos2(cr.left() + 34.0, cr.center().y),
                            Align2::CENTER_CENTER,
                            key,
                            theme::ui_font(10.0),
                            theme::accent(),
                        );
                        let n = p.text(
                            pos2(cr.left() + 44.0, cr.center().y),
                            Align2::LEFT_CENTER,
                            &c.name,
                            theme::mono(12.0),
                            theme::text(),
                        );
                        let ty = if c.not_null {
                            format!("{} not null", c.ty)
                        } else {
                            c.ty.clone()
                        };
                        p.text(
                            pos2(n.right() + 8.0, cr.center().y),
                            Align2::LEFT_CENTER,
                            ty.to_lowercase(),
                            theme::mono(11.0),
                            theme::text_dim(),
                        );
                    }
                }
            }
        });
}

fn results(ui: &mut Ui, db: &DatabaseState) {
    let r = ui.max_rect();
    let foot = Rect::from_min_max(pos2(r.left(), r.bottom() - FOOT_H), r.max);
    ui.painter().hline(
        foot.x_range(),
        foot.top() + 0.5,
        Stroke::new(1.0, theme::border()),
    );
    let body = Rect::from_min_max(r.min, pos2(r.right(), foot.top()));
    let res = match &db.result {
        None => {
            ui.painter().text(
                body.center(),
                Align2::CENTER_CENTER,
                "Run a query to see results",
                theme::ui_font(13.0),
                theme::text_secondary(),
            );
            return;
        }
        Some(Err(e)) => {
            let mut e_ui = ui.new_child(egui::UiBuilder::new().max_rect(body.shrink(12.0)));
            e_ui.add(
                egui::Label::new(
                    RichText::new(e)
                        .font(theme::mono(12.0))
                        .color(theme::error()),
                )
                .wrap(),
            );
            return;
        }
        Some(Ok(res)) => res,
    };
    let summary = match (res.columns.is_empty(), res.affected) {
        (true, Some(n)) => format!(
            "{n} row{} affected · {} ms",
            if n == 1 { "" } else { "s" },
            res.elapsed_ms
        ),
        _ => format!(
            "{}{} row{} · {} ms{}",
            res.rows.len(),
            if res.truncated { "+" } else { "" },
            if res.rows.len() == 1 { "" } else { "s" },
            res.elapsed_ms,
            res.affected
                .map(|n| format!(" · {n} changed"))
                .unwrap_or_default()
        ),
    };
    ui.painter().text(
        pos2(foot.left() + 12.0, foot.center().y),
        Align2::LEFT_CENTER,
        summary,
        theme::ui_font(12.0),
        theme::text_dim(),
    );
    if res.columns.is_empty() {
        return;
    }
    // Column widths from the header and the first rows.
    let font = theme::mono(12.5);
    let width_of = |s: &str| {
        ui.painter()
            .layout_no_wrap(s.to_owned(), font.clone(), theme::text())
            .size()
            .x
    };
    let widths: Vec<f32> = (0..res.columns.len())
        .map(|c| {
            let mut w = width_of(&res.columns[c]);
            for row in res.rows.iter().take(50) {
                w = w.max(width_of(row.get(c).map_or("", String::as_str)));
            }
            (w + 28.0).clamp(60.0, 320.0)
        })
        .collect();
    let total: f32 = widths.iter().sum();
    let mut gui = ui.new_child(egui::UiBuilder::new().max_rect(body));
    ScrollArea::both()
        .id_salt("db_grid")
        .auto_shrink(false)
        .show(&mut gui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let (head, _) =
                ui.allocate_exact_size(vec2(total.max(body.width()), GRID_ROW_H), Sense::hover());
            ui.painter().rect_filled(head, 0.0, theme::bg_card());
            let mut x = head.left();
            for (c, w) in res.columns.iter().zip(&widths) {
                ui.painter().text(
                    pos2(x + 12.0, head.center().y),
                    Align2::LEFT_CENTER,
                    c,
                    theme::semibold(12.0),
                    theme::text_secondary(),
                );
                x += w;
            }
            for (i, row) in res.rows.iter().enumerate() {
                let (rr, resp) = ui
                    .allocate_exact_size(vec2(total.max(body.width()), GRID_ROW_H), Sense::hover());
                if !ui.is_rect_visible(rr) {
                    continue;
                }
                let p = ui.painter();
                if resp.hovered() {
                    p.rect_filled(rr, 0.0, theme::hover());
                } else if i % 2 == 1 {
                    p.rect_filled(rr, 0.0, theme::bg_editor().gamma_multiply(1.15));
                }
                p.hline(
                    rr.x_range(),
                    rr.bottom() - 0.5,
                    Stroke::new(1.0, theme::bg_card()),
                );
                let mut x = rr.left();
                for (v, w) in row.iter().zip(&widths) {
                    let color = if v == "NULL" {
                        theme::text_dim()
                    } else {
                        theme::text()
                    };
                    let cell = Rect::from_min_size(pos2(x, rr.top()), vec2(*w, GRID_ROW_H));
                    p.with_clip_rect(cell.shrink2(vec2(4.0, 0.0)).intersect(p.clip_rect()))
                        .text(
                            pos2(x + 12.0, rr.center().y),
                            Align2::LEFT_CENTER,
                            v,
                            font.clone(),
                            color,
                        );
                    x += w;
                }
            }
        });
}

const FORM_H: f32 = 76.0;

/// New MySQL connection: host, port, user, password, database; Connect.
/// Returns the height it took.
fn mysql_form(ui: &mut Ui, rest: Rect, form: &MySqlConn, bus: &mut CommandBus) -> f32 {
    let r = Rect::from_min_size(rest.min, vec2(rest.width(), FORM_H));
    ui.painter().rect_filled(r, 0.0, theme::bg_bar());
    ui.painter().hline(
        r.x_range(),
        r.bottom() - 0.5,
        Stroke::new(1.0, theme::border()),
    );
    let mut f = form.clone();
    let mut changed = false;
    let mut connect = false;
    let mut cancel = false;
    let mut u = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(r.shrink2(vec2(12.0, 8.0)))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    u.set_clip_rect(r);
    widgets::text(
        &mut u,
        "New MySQL / MariaDB connection (the password is kept for this session only)",
        theme::ui_font(12.0),
        theme::text_secondary(),
    );
    u.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let mut field = |ui: &mut Ui, label: &str, v: &mut String, w: f32, pw: bool| {
            ui.label(RichText::new(label).color(theme::text_dim()));
            let resp = ui.add(
                egui::TextEdit::singleline(v)
                    .id_salt(("mysql_form", label))
                    .desired_width(w)
                    .password(pw),
            );
            changed |= resp.changed();
            connect |= resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        };
        field(ui, "Host", &mut f.host, 120.0, false);
        let mut port = f.port.to_string();
        field(ui, "Port", &mut port, 50.0, false);
        if let Ok(p) = port.trim().parse() {
            f.port = p;
        } else if port.trim().is_empty() {
            f.port = 0;
        }
        field(ui, "User", &mut f.user, 90.0, false);
        let mut pw = f.password.clone().unwrap_or_default();
        field(ui, "Password", &mut pw, 100.0, true);
        f.password = (!pw.is_empty()).then_some(pw);
        field(ui, "Database", &mut f.database, 110.0, false);
        connect |= ui
            .add_enabled(
                f.validate().is_ok(),
                egui::Button::new(RichText::new("Connect").color(theme::success())),
            )
            .clicked();
        cancel = ui.button("Cancel").clicked();
    });
    if changed {
        act(bus, DbAction::SetMySqlForm(f));
    }
    if connect {
        act(bus, DbAction::AddMySql);
    } else if cancel {
        act(bus, DbAction::ToggleMySqlForm);
    }
    FORM_H
}
