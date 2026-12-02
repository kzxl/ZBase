#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::todo,
        clippy::unimplemented
    )
)]

mod decode;
mod schema;

use rusqlite::Connection;
use std::path::Path;
use std::sync::Mutex;
use std::time::Instant;
use zbase_core::{
    CatalogNode, CatalogNodeKind, ConnectionProfile, DbDriver, DbError, DbKind, DbSession, EnvGuard,
    MessageSeverity, ObjectDependency, ProgrammableExt, ProgrammableKind, ProgrammableObject,
    QueryMessage, QueryOutput, RuntimeSecret, TableSchemaInfo,
};
use zbase_dialect::{split_batches, SqlDialectKind};

/// Default row cap per result set to guard workbench memory on unbounded SELECT queries.
pub const DEFAULT_MAX_ROWS: usize = 50_000;

pub struct SqliteDriver;

impl DbDriver for SqliteDriver {
    fn kind(&self) -> DbKind {
        DbKind::Sqlite
    }

    fn connect_with_secret(
        &self,
        profile: &ConnectionProfile,
        _secret: &RuntimeSecret,
    ) -> Result<Box<dyn DbSession>, DbError> {
        let session = if profile.host == ":memory:" || profile.host.is_empty() {
            SqliteSession::open_in_memory(profile.clone())?
        } else {
            SqliteSession::open_file(Path::new(&profile.host), profile.clone())?
        };
        Ok(Box::new(session))
    }
}

pub struct SqliteSession {
    profile: ConnectionProfile,
    conn: Mutex<Connection>,
    max_rows: usize,
}

impl SqliteSession {
    pub fn open_in_memory(profile: ConnectionProfile) -> Result<Self, DbError> {
        let conn = Connection::open_in_memory().map_err(|e| DbError::Connection(e.to_string()))?;
        Ok(Self {
            profile,
            conn: Mutex::new(conn),
            max_rows: DEFAULT_MAX_ROWS,
        })
    }

    pub fn open_file(path: &Path, profile: ConnectionProfile) -> Result<Self, DbError> {
        let conn = Connection::open(path).map_err(|e| DbError::Connection(e.to_string()))?;
        Ok(Self {
            profile,
            conn: Mutex::new(conn),
            max_rows: DEFAULT_MAX_ROWS,
        })
    }

    /// Sets the maximum rows collected per result set (`0` = unlimited).
    pub fn with_max_rows(mut self, max_rows: usize) -> Self {
        self.max_rows = max_rows;
        self
    }

    pub fn max_rows(&self) -> usize {
        self.max_rows
    }
}

impl DbSession for SqliteSession {
    fn profile(&self) -> &ConnectionProfile {
        &self.profile
    }

    fn execute(&self, sql: &str) -> Result<QueryOutput, DbError> {
        EnvGuard::check_sql(self.profile.env, self.profile.read_only, sql)?;
        let batches = split_batches(sql, SqlDialectKind::Sqlite);
        if batches.is_empty() {
            return Err(DbError::InvalidArgument("no executable SQL statements".into()));
        }

        let started = Instant::now();
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut output = QueryOutput::default();

        for stmt_sql in batches {
            let mut stmt = conn
                .prepare(&stmt_sql)
                .map_err(|e| DbError::Query(e.to_string()))?;
            let col_count = stmt.column_count();
            if col_count == 0 {
                let changed = stmt.execute([]).map_err(|e| DbError::Query(e.to_string()))? as u64;
                output.affected_rows += changed;
                output.messages.push(QueryMessage {
                    severity: MessageSeverity::Info,
                    line: None,
                    text: format!("{changed} row(s) affected."),
                });
            } else {
                let (rs, truncated) = decode::collect_result_set(&mut stmt, col_count, self.max_rows)?;
                let rows = rs.row_count();
                output.result_sets.push(rs);
                output.messages.push(QueryMessage {
                    severity: MessageSeverity::Info,
                    line: None,
                    text: format!("{rows} row(s) returned."),
                });
                if truncated {
                    output.messages.push(QueryMessage {
                        severity: MessageSeverity::Warning,
                        line: None,
                        text: format!(
                            "Result set truncated at {} row(s) to protect memory.",
                            self.max_rows
                        ),
                    });
                }
            }
        }

        output.elapsed_ms = started.elapsed().as_millis() as u64;
        Ok(output)
    }

    fn list_nodes(&self, parent: Option<&str>) -> Result<Vec<CatalogNode>, DbError> {
        if parent.is_none() {
            return Ok(vec![
                CatalogNode {
                    id: "folder:tables".into(),
                    parent_id: None,
                    label: "Tables".into(),
                    kind: CatalogNodeKind::Folder,
                    has_children: true,
                    badge: None,
                },
                CatalogNode {
                    id: "folder:views".into(),
                    parent_id: None,
                    label: "Views".into(),
                    kind: CatalogNodeKind::Folder,
                    has_children: true,
                    badge: None,
                },
                CatalogNode {
                    id: "folder:triggers".into(),
                    parent_id: None,
                    label: "Triggers".into(),
                    kind: CatalogNodeKind::Folder,
                    has_children: true,
                    badge: None,
                },
            ]);
        }

        let Some((sql_type, node_kind)) = (match parent {
            Some("folder:tables") => Some(("table", CatalogNodeKind::Table)),
            Some("folder:views") => Some(("view", CatalogNodeKind::View)),
            Some("folder:triggers") => Some(("trigger", CatalogNodeKind::Trigger)),
            _ => None,
        }) else {
            return Ok(Vec::new());
        };

        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn
            .prepare(
                "SELECT name FROM sqlite_master WHERE type = ?1 AND name NOT LIKE 'sqlite_%' ORDER BY name",
            )
            .map_err(|e| DbError::Query(e.to_string()))?;
        let rows = stmt
            .query_map([sql_type], |r| r.get::<_, String>(0))
            .map_err(|e| DbError::Query(e.to_string()))?;

        let mut nodes = Vec::new();
        for name_res in rows {
            let name = name_res.map_err(|e| DbError::Query(e.to_string()))?;
            nodes.push(CatalogNode {
                id: format!("{sql_type}:{name}"),
                parent_id: parent.map(ToString::to_string),
                label: name,
                kind: node_kind,
                has_children: false,
                badge: Some("main".into()),
            });
        }
        Ok(nodes)
    }

    fn inspect_table(&self, schema: &str, table: &str) -> Result<TableSchemaInfo, DbError> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        schema::inspect_sqlite_table(&conn, schema, table)
    }

    fn explain_plan(&self, sql: &str, actual: bool) -> Result<(QueryOutput, String), DbError> {
        let batches = split_batches(sql, SqlDialectKind::Sqlite);
        let Some(target) = batches.last().cloned() else {
            return Err(DbError::InvalidArgument("no executable SQL statements".into()));
        };

        let output = if actual {
            self.execute(sql)?
        } else {
            QueryOutput {
                messages: vec![QueryMessage {
                    severity: MessageSeverity::Info,
                    line: None,
                    text: "Estimated execution plan generated without executing query.".into(),
                }],
                ..Default::default()
            }
        };

        let eqp_sql = format!("EXPLAIN QUERY PLAN {target}");
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn
            .prepare(&eqp_sql)
            .map_err(|e| DbError::Query(e.to_string()))?;
        let col_count = stmt.column_count();
        let (eqp_rs, _) = decode::collect_result_set(&mut stmt, col_count, self.max_rows)?;
        let mut raw_lines = Vec::with_capacity(eqp_rs.row_count());
        for row_idx in 0..eqp_rs.row_count() {
            let id = eqp_rs.format_cell(row_idx, 0);
            let parent = eqp_rs.format_cell(row_idx, 1);
            let notused = eqp_rs.format_cell(row_idx, 2);
            let detail = eqp_rs.format_cell(row_idx, 3);
            raw_lines.push(format!("{id}\t{parent}\t{notused}\t{detail}"));
        }

        Ok((output, raw_lines.join("\n")))
    }

    fn programmable(&self) -> Option<&dyn ProgrammableExt> {
        Some(self)
    }
}

impl ProgrammableExt for SqliteSession {
    fn list_programmables(&self) -> Result<Vec<ProgrammableObject>, DbError> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn
            .prepare(
                "SELECT name, type, COALESCE(sql, '') FROM sqlite_master
                 WHERE type IN ('view', 'trigger') ORDER BY type, name",
            )
            .map_err(|e| DbError::Query(e.to_string()))?;
        let rows = stmt
            .query_map([], |r| {
                let name: String = r.get(0)?;
                let kind_s: String = r.get(1)?;
                let sql: String = r.get(2)?;
                Ok((name, kind_s, sql))
            })
            .map_err(|e| DbError::Query(e.to_string()))?;

        let mut out = Vec::new();
        for row in rows {
            let (name, kind_s, sql) = row.map_err(|e| DbError::Query(e.to_string()))?;
            let kind = if kind_s == "trigger" {
                ProgrammableKind::Trigger
            } else {
                ProgrammableKind::View
            };
            out.push(ProgrammableObject {
                schema: "main".into(),
                name,
                kind,
                definition: sql,
                parameters: Vec::new(),
            });
        }
        Ok(out)
    }

    fn get_definition(&self, _schema: &str, name: &str) -> Result<ProgrammableObject, DbError> {
        self.list_programmables()?
            .into_iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| DbError::Query(format!("programmable '{name}' not found")))
    }

    fn get_dependencies(&self) -> Result<Vec<ObjectDependency>, DbError> {
        Ok(Vec::new())
    }

    fn build_deploy_sql(&self, kind: ProgrammableKind, definition: &str) -> String {
        format!("-- SQLite deploy ({})\n{definition}", kind.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sqlite_executes_batches_reads_columnar_rows_and_lists_catalog() {
        let driver = SqliteDriver;
        let session = driver
            .connect(&ConnectionProfile::sqlite_memory("unit"))
            .expect("connect");

        let out = session
            .execute(
                "CREATE TABLE Invoices (Id INTEGER PRIMARY KEY, Code TEXT, Total REAL);
                 INSERT INTO Invoices VALUES (1, 'INV-01', 120.5), (2, 'INV-02', NULL);
                 CREATE VIEW vw_Invoices AS SELECT Id, Code FROM Invoices;
                 SELECT Id, Code, Total FROM Invoices ORDER BY Id;",
            )
            .expect("execute");

        assert_eq!(out.result_sets.len(), 1);
        let rs = &out.result_sets[0];
        assert_eq!(rs.row_count(), 2);
        assert_eq!(rs.format_cell(0, 1), "INV-01");
        assert_eq!(rs.format_cell(1, 2), "NULL");

        let tables = session.list_nodes(Some("folder:tables")).expect("tables");
        assert_eq!(tables.len(), 1);
        assert_eq!(tables[0].label, "Invoices");

        let prog = session.programmable().expect("prog ext");
        let views = prog.list_programmables().expect("views");
        assert_eq!(views.len(), 1);
        assert_eq!(views[0].name, "vw_Invoices");

        let info = session.inspect_table("main", "Invoices").expect("inspect");
        assert_eq!(info.columns.len(), 3);
        assert!(info.columns[0].is_primary_key);
        assert_eq!(info.columns[0].name, "Id");
        assert_eq!(info.columns[1].sql_type, "TEXT");
    }

    #[test]
    fn truncates_large_result_set_at_max_rows_with_warning() {
        let session = SqliteSession::open_in_memory(ConnectionProfile::sqlite_memory("cap"))
            .expect("open")
            .with_max_rows(5);
        assert_eq!(session.max_rows(), 5);

        let over_cap = session
            .execute(
                "WITH RECURSIVE cnt(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM cnt WHERE x < 10)
                 SELECT x, 'row-' || x AS label, CAST('ab' AS BLOB) AS raw FROM cnt;",
            )
            .expect("over_cap");
        assert_eq!(over_cap.result_sets[0].row_count(), 5);
        assert_eq!(over_cap.result_sets[0].format_cell(4, 1), "row-5");
        assert_eq!(over_cap.result_sets[0].format_cell(4, 2), "<2 bytes>");
        assert!(over_cap
            .messages
            .iter()
            .any(|m| m.severity == MessageSeverity::Warning && m.text.contains("truncated at 5")));

        let exact_cap = session
            .execute(
                "WITH RECURSIVE cnt(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM cnt WHERE x < 5)
                 SELECT x FROM cnt;",
            )
            .expect("exact_cap");
        assert_eq!(exact_cap.result_sets[0].row_count(), 5);
        assert!(!exact_cap
            .messages
            .iter()
            .any(|m| m.severity == MessageSeverity::Warning));
    }

    #[test]
    fn sqlite_explain_plan_captures_estimated_and_actual_eqp() {
        let session = SqliteSession::open_in_memory(ConnectionProfile::sqlite_memory("plan"))
            .expect("open");
        session
            .execute("CREATE TABLE Items (Id INTEGER PRIMARY KEY, Code TEXT); INSERT INTO Items VALUES (1, 'A');")
            .expect("seed");

        let (est_out, est_raw) = session
            .explain_plan("SELECT * FROM Items WHERE Code = 'A';", false)
            .expect("est plan");
        assert!(est_out.result_sets.is_empty());
        assert!(est_raw.contains("SCAN Items"));

        let (act_out, act_raw) = session
            .explain_plan("SELECT * FROM Items WHERE Code = 'A';", true)
            .expect("act plan");
        assert_eq!(act_out.result_sets[0].row_count(), 1);
        assert!(act_raw.contains("SCAN Items"));
    }
}
