//! State behind the Database tool window: which database is open (a
//! SQLite file or a MySQL / MariaDB connection), its schema, the SQL editor
//! and the last result. Queries run on a background thread in the app
//! layer.

use std::collections::BTreeSet;

use crate::command::{Command, DbAction};
use crate::database::{DbTarget, QueryResult, Schema};
use crate::mysql::MySqlConn;
use crate::state::AppState;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DatabaseState {
    /// SQLite files found in the project, the `.env` connection and the
    /// saved MySQL connections.
    pub targets: Vec<DbTarget>,
    pub current: Option<DbTarget>,
    pub schema: Option<Result<Schema, String>>,
    /// Tables whose columns are shown.
    pub expanded: BTreeSet<String>,
    pub sql: String,
    pub result: Option<Result<QueryResult, String>>,
    pub running: bool,
    /// New MySQL connection form, when open.
    pub mysql_form: Option<MySqlConn>,
}

impl AppState {
    /// Find the project's databases and open the current one (or the first).
    pub(crate) fn refresh_databases(&mut self) {
        let root = self.project.root.clone();
        let saved = self.config.database.mysql.clone();
        self.db.targets = match &root {
            Some(r) => crate::database::targets(r, &saved),
            None => saved.into_iter().map(DbTarget::MySql).collect(),
        };
        // Keep a typed password across refreshes.
        if let Some(DbTarget::MySql(cur)) = &self.db.current {
            for t in &mut self.db.targets {
                if let DbTarget::MySql(c) = t
                    && c.same_place(cur)
                    && c.password.is_none()
                {
                    c.password = cur.password.clone();
                }
            }
        }
        let keep = self
            .db
            .current
            .as_ref()
            .and_then(|c| self.db.targets.iter().find(|t| same_target(t, c)).cloned());
        match keep.or_else(|| self.db.targets.first().cloned()) {
            Some(t) => self.select_database(t),
            None => {
                self.db.current = None;
                self.db.schema = None;
            }
        }
    }

    fn select_database(&mut self, target: DbTarget) {
        if !self
            .db
            .current
            .as_ref()
            .is_some_and(|c| same_target(c, &target))
        {
            self.db.result = None;
            self.db.expanded.clear();
            self.db.sql.clear();
        }
        self.db.schema = None;
        self.db.current = Some(target.clone());
        self.effects.push(Command::DbLoad(target));
    }

    pub(crate) fn db_action(&mut self, action: DbAction) {
        match action {
            DbAction::Select(t) => self.select_database(t),
            DbAction::Refresh => self.refresh_databases(),
            DbAction::ToggleTable(t) => {
                if !self.db.expanded.remove(&t) {
                    self.db.expanded.insert(t);
                }
            }
            DbAction::SetSql(s) => self.db.sql = s,
            DbAction::QueryTable(t) => {
                if let Some(cur) = &self.db.current {
                    self.db.sql = cur.select_all(&t);
                    self.run_sql();
                }
            }
            DbAction::Run => self.run_sql(),
            DbAction::ToggleMySqlForm => {
                self.db.mysql_form = match self.db.mysql_form.take() {
                    Some(_) => None,
                    None => Some(MySqlConn::default()),
                };
            }
            DbAction::SetMySqlForm(c) => self.db.mysql_form = Some(c),
            DbAction::AddMySql => self.add_mysql(),
            DbAction::RemoveMySql(c) => {
                let before = self.config.database.mysql.len();
                self.config.database.mysql.retain(|s| !s.same_place(&c));
                if self.config.database.mysql.len() != before {
                    self.effects.push(Command::SaveConfig);
                }
                if matches!(&self.db.current, Some(DbTarget::MySql(cur)) if cur.same_place(&c)) {
                    self.db.current = None;
                }
                self.refresh_databases();
            }
        }
    }

    fn add_mysql(&mut self) {
        let Some(mut c) = self.db.mysql_form.clone() else {
            return;
        };
        c.host = c.host.trim().to_owned();
        c.user = c.user.trim().to_owned();
        c.database = c.database.trim().to_owned();
        c.from_env = false;
        if let Err(e) = c.validate() {
            self.report(&e, true);
            return;
        }
        if !self.config.database.mysql.iter().any(|s| s.same_place(&c)) {
            let mut saved = c.clone();
            saved.password = None;
            self.config.database.mysql.push(saved);
            self.effects.push(Command::SaveConfig);
        }
        self.db.mysql_form = None;
        self.db.current = Some(DbTarget::MySql(c));
        self.refresh_databases();
    }

    fn run_sql(&mut self) {
        let Some(target) = self.db.current.clone() else {
            self.report(
                "No database: add a .sqlite file or a MySQL connection",
                true,
            );
            return;
        };
        if self.db.running || self.db.sql.trim().is_empty() {
            return;
        }
        self.db.running = true;
        self.effects.push(Command::DbRun {
            target,
            sql: self.db.sql.clone(),
        });
    }

    pub(crate) fn db_loaded(&mut self, target: DbTarget, schema: Result<Schema, String>) {
        if self.db.current.as_ref() == Some(&target) {
            if self.db.sql.is_empty()
                && let Ok(s) = &schema
                && let Some(t) = s.tables.iter().find(|t| !t.view)
            {
                self.db.sql = target.select_all(&t.name);
            }
            self.db.schema = Some(schema);
        }
    }

    pub(crate) fn db_ran(&mut self, target: DbTarget, result: Result<QueryResult, String>) {
        self.db.running = false;
        if self.db.current.as_ref() != Some(&target) {
            return;
        }
        // Writes may change tables and counts.
        let wrote = result.as_ref().is_ok_and(|r| r.affected.is_some());
        self.db.result = Some(result);
        if wrote {
            self.effects.push(Command::DbLoad(target));
        }
    }
}

/// The same database, whatever password a MySQL connection carries.
fn same_target(a: &DbTarget, b: &DbTarget) -> bool {
    match (a, b) {
        (DbTarget::MySql(x), DbTarget::MySql(y)) => x.same_place(y),
        _ => a == b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn table_names_are_quoted_per_engine() {
        let sqlite = DbTarget::Sqlite(PathBuf::from("/x.db"));
        assert_eq!(
            sqlite.select_all("x\"; DROP TABLE t; --"),
            "SELECT * FROM \"x\"\"; DROP TABLE t; --\" LIMIT 100;"
        );
        let my = DbTarget::MySql(MySqlConn::default());
        assert_eq!(my.select_all("a`b"), "SELECT * FROM `a``b` LIMIT 100;");
    }

    #[test]
    fn added_mysql_is_saved_without_its_password() {
        let _langs = crate::edition::all_languages();
        let mut s = AppState::default();
        s.apply(Command::Db(DbAction::ToggleMySqlForm));
        let conn = MySqlConn {
            database: "shop".into(),
            password: Some("secret".into()),
            ..Default::default()
        };
        s.apply(Command::Db(DbAction::SetMySqlForm(conn.clone())));
        let fx = s.apply(Command::Db(DbAction::AddMySql));
        assert!(fx.contains(&Command::SaveConfig));
        assert_eq!(s.config.database.mysql.len(), 1);
        assert_eq!(s.config.database.mysql[0].password, None);
        assert!(toml::to_string(&s.config).unwrap().find("secret").is_none());
        // The session keeps the typed password for the open connection.
        assert!(
            matches!(&s.db.current, Some(DbTarget::MySql(c)) if c.password.as_deref() == Some("secret"))
        );
        assert!(
            fx.iter()
                .any(|f| matches!(f, Command::DbLoad(DbTarget::MySql(_))))
        );
        // Option-like hosts are refused.
        s.apply(Command::Db(DbAction::ToggleMySqlForm));
        s.apply(Command::Db(DbAction::SetMySqlForm(MySqlConn {
            host: "--init-command=x".into(),
            ..Default::default()
        })));
        s.apply(Command::Db(DbAction::AddMySql));
        assert_eq!(s.config.database.mysql.len(), 1);
        s.apply(Command::Db(DbAction::RemoveMySql(conn)));
        assert!(s.config.database.mysql.is_empty());
    }
}
