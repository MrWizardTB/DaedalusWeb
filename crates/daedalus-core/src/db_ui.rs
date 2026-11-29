//! State behind the Database tool window: which file is open, its schema,
//! the SQL editor and the last result. Queries run on a background thread
//! in the app layer.

use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::command::{Command, DbAction};
use crate::database::{QueryResult, Schema};
use crate::state::AppState;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DatabaseState {
    /// SQLite files found in the project (absolute).
    pub files: Vec<PathBuf>,
    pub current: Option<PathBuf>,
    pub schema: Option<Result<Schema, String>>,
    /// Tables whose columns are shown.
    pub expanded: BTreeSet<String>,
    pub sql: String,
    pub result: Option<Result<QueryResult, String>>,
    pub running: bool,
}

impl AppState {
    /// Scan the project for databases and open the first (or the current).
    pub(crate) fn refresh_databases(&mut self) {
        let Some(root) = self.project.root.clone() else {
            self.db = DatabaseState::default();
            return;
        };
        self.db.files = crate::database::find(&root);
        let keep = self
            .db
            .current
            .clone()
            .filter(|c| self.db.files.contains(c));
        match keep.or_else(|| self.db.files.first().cloned()) {
            Some(p) => self.select_database(p),
            None => {
                self.db.current = None;
                self.db.schema = None;
            }
        }
    }

    fn select_database(&mut self, path: PathBuf) {
        if self.db.current.as_ref() != Some(&path) {
            self.db.result = None;
            self.db.expanded.clear();
        }
        self.db.current = Some(path.clone());
        self.effects.push(Command::DbLoad(path));
    }

    pub(crate) fn db_action(&mut self, action: DbAction) {
        match action {
            DbAction::Select(p) => self.select_database(p),
            DbAction::Refresh => self.refresh_databases(),
            DbAction::ToggleTable(t) => {
                if !self.db.expanded.remove(&t) {
                    self.db.expanded.insert(t);
                }
            }
            DbAction::SetSql(s) => self.db.sql = s,
            DbAction::QueryTable(t) => {
                self.db.sql = select_all(&t);
                self.run_sql();
            }
            DbAction::Run => self.run_sql(),
        }
    }

    fn run_sql(&mut self) {
        let Some(path) = self.db.current.clone() else {
            self.report(
                "No database: add a .sqlite or .db file to the project",
                true,
            );
            return;
        };
        if self.db.running || self.db.sql.trim().is_empty() {
            return;
        }
        self.db.running = true;
        self.effects.push(Command::DbRun {
            path,
            sql: self.db.sql.clone(),
        });
    }

    pub(crate) fn db_loaded(&mut self, path: PathBuf, schema: Result<Schema, String>) {
        if self.db.current.as_ref() == Some(&path) {
            if self.db.sql.is_empty()
                && let Ok(s) = &schema
                && let Some(t) = s.tables.iter().find(|t| !t.view)
            {
                self.db.sql = select_all(&t.name);
            }
            self.db.schema = Some(schema);
        }
    }

    pub(crate) fn db_ran(&mut self, path: PathBuf, result: Result<QueryResult, String>) {
        self.db.running = false;
        if self.db.current.as_ref() != Some(&path) {
            return;
        }
        // Writes may change tables and counts.
        let wrote = result.as_ref().is_ok_and(|r| r.affected.is_some());
        self.db.result = Some(result);
        if wrote {
            self.effects.push(Command::DbLoad(path));
        }
    }
}

/// `SELECT * FROM "<table>"`, the name quoted so `a"b` or `x; DROP …` stay
/// one identifier.
fn select_all(table: &str) -> String {
    format!(
        "SELECT * FROM \"{}\" LIMIT 100;",
        table.replace('"', "\"\"")
    )
}

#[cfg(test)]
mod quoting_tests {
    #[test]
    fn table_names_are_quoted() {
        assert_eq!(
            super::select_all("x\"; DROP TABLE t; --"),
            "SELECT * FROM \"x\"\"; DROP TABLE t; --\" LIMIT 100;"
        );
    }
}
