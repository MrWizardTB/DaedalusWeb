//! MySQL and MariaDB for the Database tool window, through the `mysql` (or
//! `mariadb`) command-line client on PATH: no driver is compiled in and
//! nothing is downloaded.
//!
//! - Connections come from the project's `.env` (Laravel `DB_*` keys or a
//!   Symfony `DATABASE_URL`) and from the settings file (no passwords are
//!   saved there).
//! - SQL goes to the client's stdin in batch mode; after every statement a
//!   `SELECT ROW_COUNT()` marker splits the output back into statements.
//! - The password reaches the client through `MYSQL_PWD` in its own
//!   environment only, never on its command line.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::database::{Column, QueryResult, ROW_LIMIT, Schema, Table, split_statements};

/// Client output read at most; a bigger result is cut.
const MAX_OUTPUT: u64 = 64 << 20;
const MARKER: &str = "__daedalus_end_";

/// One MySQL / MariaDB server and database.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(default)]
pub struct MySqlConn {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub database: String,
    /// Kept in memory only: from `.env` or typed for this session.
    #[serde(skip)]
    pub password: Option<String>,
    /// Read from the project's `.env`.
    #[serde(skip)]
    pub from_env: bool,
}

impl Default for MySqlConn {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".into(),
            port: 3306,
            user: "root".into(),
            database: String::new(),
            password: None,
            from_env: false,
        }
    }
}

impl MySqlConn {
    /// `user@host:port/database`.
    pub fn label(&self) -> String {
        format!(
            "{}@{}:{}/{}",
            self.user, self.host, self.port, self.database
        )
    }

    /// Same server, user and database (the password may differ).
    pub fn same_place(&self, other: &Self) -> bool {
        self.host == other.host
            && self.port == other.port
            && self.user == other.user
            && self.database == other.database
    }

    /// Whether every field is usable: no option-like or control characters.
    pub fn validate(&self) -> Result<(), String> {
        let bad = |s: &str| s.starts_with('-') || s.chars().any(|c| c.is_control());
        if self.host.trim().is_empty() || bad(&self.host) || self.host.contains(char::is_whitespace)
        {
            return Err("Host is not valid".into());
        }
        if self.port == 0 {
            return Err("Port is not valid".into());
        }
        if self.user.is_empty() || bad(&self.user) {
            return Err("User is not valid".into());
        }
        if bad(&self.database) {
            return Err("Database name is not valid".into());
        }
        Ok(())
    }
}

/// The connection described by `root/.env`, when it names MySQL or MariaDB.
pub fn from_env(root: &Path) -> Option<MySqlConn> {
    let file = std::fs::File::open(root.join(".env")).ok()?;
    let mut text = String::new();
    file.take(256 << 10).read_to_string(&mut text).ok()?;
    parse_env(&text)
}

fn parse_env(text: &str) -> Option<MySqlConn> {
    let mut vars = std::collections::HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        let line = line.strip_prefix("export ").unwrap_or(line);
        if line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let v = v.trim();
        let v = if let Some(q) = v.strip_prefix('"').and_then(|v| v.split_once('"')) {
            q.0
        } else if let Some(q) = v.strip_prefix('\'').and_then(|v| v.split_once('\'')) {
            q.0
        } else {
            v.split(" #").next().unwrap_or("").trim()
        };
        vars.insert(k.trim().to_owned(), v.to_owned());
    }
    let mut c = if let Some(url) = vars.get("DATABASE_URL") {
        parse_url(url)?
    } else {
        let driver = vars.get("DB_CONNECTION")?.to_ascii_lowercase();
        if driver != "mysql" && driver != "mariadb" {
            return None;
        }
        let d = MySqlConn::default();
        MySqlConn {
            host: vars.get("DB_HOST").cloned().unwrap_or(d.host),
            port: vars
                .get("DB_PORT")
                .and_then(|p| p.parse().ok())
                .unwrap_or(d.port),
            user: vars.get("DB_USERNAME").cloned().unwrap_or(d.user),
            database: vars.get("DB_DATABASE").cloned().unwrap_or_default(),
            password: vars.get("DB_PASSWORD").filter(|p| !p.is_empty()).cloned(),
            from_env: true,
        }
    };
    c.from_env = true;
    c.validate().ok()?;
    Some(c)
}

/// `mysql://user:pass@host:port/db?…` (Symfony, Doctrine).
fn parse_url(url: &str) -> Option<MySqlConn> {
    let rest = url
        .strip_prefix("mysql://")
        .or_else(|| url.strip_prefix("mariadb://"))?;
    let rest = rest.split(['?', '#']).next()?;
    let (auth, place) = match rest.rsplit_once('@') {
        Some((a, p)) => (Some(a), p),
        None => (None, rest),
    };
    let (hostport, db) = place.split_once('/').unwrap_or((place, ""));
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) => (h, p.parse().ok()?),
        None => (hostport, 3306),
    };
    let (user, password) = match auth {
        Some(a) => match a.split_once(':') {
            Some((u, p)) => (percent_decode(u), Some(percent_decode(p))),
            None => (percent_decode(a), None),
        },
        None => ("root".into(), None),
    };
    Some(MySqlConn {
        host: host.to_owned(),
        port,
        user,
        database: percent_decode(db),
        password: password.filter(|p| !p.is_empty()),
        from_env: true,
    })
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(hex) = std::str::from_utf8(&b[i + 1..i + 3])
            && let Ok(v) = u8::from_str_radix(hex, 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The client found on PATH.
pub fn client() -> Option<String> {
    ["mysql", "mariadb"].into_iter().find_map(crate::lsp::which)
}

/// What one statement printed.
#[derive(Debug, Default, PartialEq, Eq)]
struct StmtOutput {
    columns: Vec<String>,
    rows: Vec<Vec<String>>,
    truncated: bool,
    /// `ROW_COUNT()`: rows changed, 0 for DDL, -1 for queries.
    row_count: i64,
}

/// The script sent to the client: each statement, then its marker.
fn script(statements: &[String]) -> String {
    let mut s = String::new();
    for (i, st) in statements.iter().enumerate() {
        s.push_str(st);
        // On its own line, so a trailing `-- comment` cannot swallow it.
        s.push_str(&format!(
            "\n;\nSELECT ROW_COUNT() AS `{MARKER}{}`;\n",
            i + 1
        ));
    }
    s
}

/// Batch output (`--batch`): tab-separated, a header line per result set,
/// `\t` `\n` `\\` `\0` escaped, NULL as `NULL`.
fn unescape(field: &str) -> String {
    if !field.contains('\\') {
        return field.to_owned();
    }
    let mut out = String::with_capacity(field.len());
    let mut it = field.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('0') => out.push('\0'),
            Some(o) => out.push(o),
            None => out.push('\\'),
        }
    }
    out
}

fn parse_output(out: &str) -> Vec<StmtOutput> {
    let mut done = Vec::new();
    let mut block: Vec<&str> = Vec::new();
    let mut lines = out.lines();
    while let Some(line) = lines.next() {
        if line.starts_with(MARKER) && line[MARKER.len()..].bytes().all(|b| b.is_ascii_digit()) {
            let row_count = lines
                .next()
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(-1);
            let mut s = StmtOutput {
                row_count,
                ..Default::default()
            };
            if let Some((head, rows)) = block.split_first() {
                s.columns = head.split('\t').map(unescape).collect();
                s.truncated = rows.len() > ROW_LIMIT;
                s.rows = rows
                    .iter()
                    .take(ROW_LIMIT)
                    .map(|r| r.split('\t').map(unescape).collect())
                    .collect();
            }
            done.push(s);
            block.clear();
        } else {
            block.push(line);
        }
    }
    done
}

/// `ERROR 1146 (42S02) at line 3: Table 'x' doesn't exist` → the message.
fn error_message(stderr: &str, completed: usize) -> String {
    let line = stderr
        .lines()
        .find(|l| l.starts_with("ERROR"))
        .or_else(|| stderr.lines().find(|l| !l.trim().is_empty()))
        .unwrap_or("mysql failed")
        .trim();
    let msg = match line.split_once(": ") {
        Some((head, rest)) if head.starts_with("ERROR") => {
            let code = head.split(" at line").next().unwrap_or(head);
            format!("{code}: {rest}")
        }
        _ => line.to_owned(),
    };
    if line.contains(" at line ") {
        format!("Statement {}: {msg}", completed + 1)
    } else {
        msg
    }
}

fn exec(c: &MySqlConn, statements: &[String]) -> Result<Vec<StmtOutput>, String> {
    c.validate()?;
    let exe = client().ok_or(
        "No MySQL client on PATH: install `mysql` or `mariadb` (e.g. apt install mariadb-client)",
    )?;
    let mut cmd = Command::new(exe);
    cmd.arg("--batch")
        .arg("--default-character-set=utf8mb4")
        .arg("--connect-timeout=10")
        .arg(format!("--host={}", c.host))
        .arg(format!("--port={}", c.port))
        .arg(format!("--user={}", c.user));
    if c.host != "localhost" {
        cmd.arg("--protocol=TCP");
    }
    if !c.database.is_empty() {
        cmd.arg(format!("--database={}", c.database));
    }
    if let Some(p) = &c.password {
        cmd.env("MYSQL_PWD", p);
    }
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("mysql: {e}"))?;
    let input = script(statements);
    let mut stdin = child.stdin.take().ok_or("mysql: no stdin")?;
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(input.as_bytes());
    });
    let mut stderr = child.stderr.take().ok_or("mysql: no stderr")?;
    let err_reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = (&mut stderr).take(1 << 20).read_to_string(&mut s);
        s
    });
    let mut out = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        let _ = stdout.take(MAX_OUTPUT).read_to_end(&mut out);
    }
    let _ = writer.join();
    let status = child.wait().map_err(|e| format!("mysql: {e}"))?;
    let err = err_reader.join().unwrap_or_default();
    let parsed = parse_output(&String::from_utf8_lossy(&out));
    if !status.success() {
        return Err(error_message(&err, parsed.len()));
    }
    Ok(parsed)
}

/// Run every statement; the last one that returns rows fills the grid.
pub fn run(c: &MySqlConn, sql: &str) -> Result<QueryResult, String> {
    let started = Instant::now();
    let statements = split_statements(sql);
    if statements.is_empty() {
        return Err("Nothing to run".into());
    }
    let outs = exec(c, &statements)?;
    Ok(merge(outs, statements.len(), started.elapsed().as_millis()))
}

fn merge(outs: Vec<StmtOutput>, statements: usize, elapsed_ms: u128) -> QueryResult {
    let mut result = QueryResult {
        statements,
        elapsed_ms,
        ..Default::default()
    };
    let mut affected = 0usize;
    let mut wrote = false;
    for o in outs {
        if !o.columns.is_empty() {
            result.columns = o.columns;
            result.rows = o.rows;
            result.truncated = o.truncated;
        } else if o.row_count >= 0 {
            affected += o.row_count as usize;
            wrote = true;
        }
    }
    if wrote {
        result.affected = Some(affected);
    }
    result
}

const SCHEMA_SQL: [&str; 3] = [
    "SELECT VERSION() AS v",
    "SELECT TABLE_NAME, TABLE_TYPE, IFNULL(TABLE_ROWS, '') FROM information_schema.TABLES \
     WHERE TABLE_SCHEMA = DATABASE() ORDER BY TABLE_NAME",
    "SELECT TABLE_NAME, COLUMN_NAME, COLUMN_TYPE, COLUMN_KEY, IS_NULLABLE \
     FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() \
     ORDER BY TABLE_NAME, ORDINAL_POSITION",
];

/// Tables and views of the connection's database, with their columns.
pub fn schema(c: &MySqlConn) -> Result<Schema, String> {
    if c.database.is_empty() {
        return Err("Pick a database for this connection".into());
    }
    let statements: Vec<String> = SCHEMA_SQL.iter().map(|s| (*s).to_owned()).collect();
    let outs = exec(c, &statements)?;
    Ok(schema_from(&outs))
}

fn schema_from(outs: &[StmtOutput]) -> Schema {
    let version = outs
        .first()
        .and_then(|o| o.rows.first())
        .and_then(|r| r.first())
        .cloned()
        .unwrap_or_default();
    let engine = if version.to_ascii_lowercase().contains("mariadb") {
        "MariaDB"
    } else {
        "MySQL"
    };
    let mut tables: Vec<Table> = outs
        .get(1)
        .map(|o| {
            o.rows
                .iter()
                .filter(|r| r.len() >= 3)
                .map(|r| Table {
                    name: r[0].clone(),
                    view: r[1].contains("VIEW"),
                    columns: Vec::new(),
                    rows: r[2].parse().ok(),
                })
                .collect()
        })
        .unwrap_or_default();
    if let Some(cols) = outs.get(2) {
        for r in cols.rows.iter().filter(|r| r.len() >= 5) {
            if let Some(t) = tables.iter_mut().find(|t| t.name == r[0]) {
                t.columns.push(Column {
                    name: r[1].clone(),
                    ty: r[2].clone(),
                    primary_key: r[3] == "PRI",
                    not_null: r[4] == "NO",
                });
            }
        }
    }
    Schema {
        tables,
        version: format!("{engine} {version}"),
    }
}

/// `` SELECT * FROM `table` ``, backticks doubled inside the name.
pub fn select_all(table: &str) -> String {
    format!("SELECT * FROM `{}` LIMIT 100;", table.replace('`', "``"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn laravel_env() {
        let c = parse_env(
            "APP_NAME=Shop\nDB_CONNECTION=mysql\nDB_HOST=db.local\nDB_PORT=3307\n\
             DB_DATABASE=\"shop\"\nDB_USERNAME=app # comment\nDB_PASSWORD='s3 cr#t'\n",
        )
        .unwrap();
        assert_eq!(
            (
                c.host.as_str(),
                c.port,
                c.user.as_str(),
                c.database.as_str()
            ),
            ("db.local", 3307, "app", "shop")
        );
        assert_eq!(c.password.as_deref(), Some("s3 cr#t"));
        assert!(c.from_env);
        assert!(parse_env("DB_CONNECTION=sqlite\nDB_DATABASE=x\n").is_none());
        assert!(parse_env("APP_NAME=x\n").is_none());
    }

    #[test]
    fn symfony_url() {
        let c = parse_env(
            "DATABASE_URL=\"mysql://app:p%40ss@127.0.0.1:3306/blog?serverVersion=8.0\"\n",
        )
        .unwrap();
        assert_eq!(c.user, "app");
        assert_eq!(c.password.as_deref(), Some("p@ss"));
        assert_eq!(c.database, "blog");
        assert!(parse_env("DATABASE_URL=postgresql://a@b/c\n").is_none());
    }

    #[test]
    fn option_like_fields_are_refused() {
        let mut c = MySqlConn {
            database: "x".into(),
            ..Default::default()
        };
        assert!(c.validate().is_ok());
        c.host = "--init-command=DROP".into();
        assert!(c.validate().is_err());
        c.host = "h".into();
        c.user = "-uroot".into();
        assert!(c.validate().is_err());
        assert!(parse_env("DB_CONNECTION=mysql\nDB_HOST=-x\n").is_none());
    }

    #[test]
    fn script_puts_a_marker_after_every_statement() {
        let s = script(&["SELECT 1 -- one".into(), "DELETE FROM t".into()]);
        assert_eq!(
            s,
            "SELECT 1 -- one\n;\nSELECT ROW_COUNT() AS `__daedalus_end_1`;\n\
             DELETE FROM t\n;\nSELECT ROW_COUNT() AS `__daedalus_end_2`;\n"
        );
    }

    #[test]
    fn batch_output_splits_into_statements() {
        let out = "id\tname\n1\tAda\\tL\n2\tNULL\n__daedalus_end_1\n-1\n\
                   __daedalus_end_2\n3\n__daedalus_end_3\n-1\n";
        let o = parse_output(out);
        assert_eq!(o.len(), 3);
        assert_eq!(o[0].columns, ["id", "name"]);
        assert_eq!(o[0].rows, [["1", "Ada\tL"], ["2", "NULL"]]);
        assert_eq!(o[1].row_count, 3);
        assert!(o[1].columns.is_empty());
        let r = merge(o, 3, 5);
        assert_eq!(r.columns, ["id", "name"]);
        assert_eq!(r.affected, Some(3));
        assert_eq!(r.statements, 3);
    }

    #[test]
    fn errors_name_the_statement() {
        assert_eq!(
            error_message(
                "ERROR 1146 (42S02) at line 4: Table 'shop.nope' doesn't exist\n",
                1
            ),
            "Statement 2: ERROR 1146 (42S02): Table 'shop.nope' doesn't exist"
        );
        assert_eq!(
            error_message("ERROR 2003 (HY000): Can't connect to MySQL server\n", 0),
            "ERROR 2003 (HY000): Can't connect to MySQL server"
        );
    }

    #[test]
    fn schema_from_information_schema() {
        let out = "v\n11.4.2-MariaDB\n__daedalus_end_1\n-1\n\
                   TABLE_NAME\tTABLE_TYPE\tIFNULL(TABLE_ROWS, '')\nusers\tBASE TABLE\t2\nv_users\tVIEW\t\n__daedalus_end_2\n-1\n\
                   TABLE_NAME\tCOLUMN_NAME\tCOLUMN_TYPE\tCOLUMN_KEY\tIS_NULLABLE\nusers\tid\tint(11)\tPRI\tNO\nusers\temail\tvarchar(255)\t\tYES\n__daedalus_end_3\n-1\n";
        let s = schema_from(&parse_output(out));
        assert_eq!(s.version, "MariaDB 11.4.2-MariaDB");
        assert_eq!(s.tables.len(), 2);
        assert_eq!(s.tables[0].rows, Some(2));
        assert!(s.tables[1].view);
        assert!(s.tables[0].columns[0].primary_key && s.tables[0].columns[0].not_null);
        assert!(!s.tables[0].columns[1].not_null);
    }

    #[test]
    fn select_all_quotes_with_backticks() {
        assert_eq!(select_all("a`b"), "SELECT * FROM `a``b` LIMIT 100;");
    }
}
