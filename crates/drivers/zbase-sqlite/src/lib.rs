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

mod schema;

use rusqlite::{types::ValueRef, Connection};
use std::path::Path;
use std::sync::Mutex;
use std::time::Instant;
use zbase_core::{
    CatalogNode, CatalogNodeKind, ColumnData, ColumnSchema, ColumnType, ConnectionProfile,
    DbDriver, DbError, DbKind, DbSession, EnvGuard, MessageSeverity, ObjectDependency,
    ProgrammableExt, ProgrammableKind, ProgrammableObject, QueryMessage, QueryOutput, ResultSet,
    RuntimeSecret, TableSchemaInfo,
};
use zbase_dialect::{split_batches, SqlDialectKind};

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
}

impl SqliteSession {
    pub fn open_in_memory(profile: ConnectionProfile) -> Result<Self, DbError> {
        let conn = Connection::open_in_memory().map_err(|e| DbError::Connection(e.to_string()))?;
        Ok(Self {
            profile,
            conn: Mutex::new(conn),
        })
    }

    pub fn open_file(path: &Path, profile: ConnectionProfile) -> Result<Self, DbError> {
        let conn = Connection::open(path).map_err(|e| DbError::Connection(e.to_string()))?;
        Ok(Self {
            profile,
            conn: Mutex::new(conn),
        })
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
                let rs = collect_result_set(&mut stmt, col_count)?;
                let rows = rs.row_count();
                output.result_sets.push(rs);
                output.messages.push(QueryMessage {
                    severity: MessageSeverity::Info,
                    line: None,
                    text: format!("{rows} row(s) returned."),
                });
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

fn collect_result_set(stmt: &mut rusqlite::Statement<'_>, col_count: usize) -> Result<ResultSet, DbError> {
    let mut col_names = Vec::with_capacity(col_count);
    for idx in 0..col_count {
        let name = stmt
            .column_name(idx)
            .map_err(|e| DbError::Query(e.to_string()))?
            .to_string();
        col_names.push(name);
    }

    let mut raw_rows: Vec<Vec<OwnedCell>> = Vec::new();
    let mut rows = stmt.query([]).map_err(|e| DbError::Query(e.to_string()))?;
    while let Some(row) = rows.next().map_err(|e| DbError::Query(e.to_string()))? {
        let mut cells = Vec::with_capacity(col_count);
        for idx in 0..col_count {
            let val = row.get_ref(idx).map_err(|e| DbError::Query(e.to_string()))?;
            cells.push(OwnedCell::from_ref(val));
        }
        raw_rows.push(cells);
    }

    let mut columns = Vec::with_capacity(col_count);
    let mut data = Vec::with_capacity(col_count);
    for (col_idx, name) in col_names.into_iter().enumerate() {
        let inferred = infer_col_type(&raw_rows, col_idx);
        columns.push(ColumnSchema {
            name,
            col_type: inferred,
        });
        data.push(pack_column(&raw_rows, col_idx, inferred));
    }

    Ok(ResultSet { columns, data })
}

#[derive(Clone)]
enum OwnedCell {
    Null,
    Int(i64),
    Float(f64),
    Text(String),
    Bytes(Vec<u8>),
}

impl OwnedCell {
    fn from_ref(v: ValueRef<'_>) -> Self {
        match v {
            ValueRef::Null => Self::Null,
            ValueRef::Integer(n) => Self::Int(n),
            ValueRef::Real(f) => Self::Float(f),
            ValueRef::Text(s) => Self::Text(String::from_utf8_lossy(s).into_owned()),
            ValueRef::Blob(b) => Self::Bytes(b.to_vec()),
        }
    }
}

fn infer_col_type(rows: &[Vec<OwnedCell>], col_idx: usize) -> ColumnType {
    let mut seen: Option<ColumnType> = None;
    for r in rows {
        let t = match &r[col_idx] {
            OwnedCell::Null => continue,
            OwnedCell::Int(_) => ColumnType::Int64,
            OwnedCell::Float(_) => ColumnType::Float64,
            OwnedCell::Text(_) => ColumnType::Text,
            OwnedCell::Bytes(_) => ColumnType::Bytes,
        };
        match seen {
            None => seen = Some(t),
            Some(prev) if prev == t => {}
            Some(_) => return ColumnType::Text,
        }
    }
    seen.unwrap_or(ColumnType::Text)
}

fn pack_column(rows: &[Vec<OwnedCell>], col_idx: usize, col_type: ColumnType) -> ColumnData {
    match col_type {
        ColumnType::Int64 => ColumnData::Int64(
            rows.iter()
                .map(|r| match r[col_idx] {
                    OwnedCell::Int(n) => Some(n),
                    _ => None,
                })
                .collect(),
        ),
        ColumnType::Float64 => ColumnData::Float64(
            rows.iter()
                .map(|r| match r[col_idx] {
                    OwnedCell::Float(f) => Some(f),
                    _ => None,
                })
                .collect(),
        ),
        ColumnType::Bytes => ColumnData::Bytes(
            rows.iter()
                .map(|r| match &r[col_idx] {
                    OwnedCell::Bytes(b) => Some(b.clone()),
                    _ => None,
                })
                .collect(),
        ),
        ColumnType::Bool | ColumnType::Text | ColumnType::Null => ColumnData::Text(
            rows.iter()
                .map(|r| match &r[col_idx] {
                    OwnedCell::Null => None,
                    OwnedCell::Int(n) => Some(n.to_string()),
                    OwnedCell::Float(f) => Some(f.to_string()),
                    OwnedCell::Text(s) => Some(s.clone()),
                    OwnedCell::Bytes(b) => Some(format!("<{} bytes>", b.len())),
                })
                .collect(),
        ),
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
}
