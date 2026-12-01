use rusqlite::{params, Connection};
use std::path::Path;
use zbase_core::{DbError, ObjectDependency, ProgrammableKind, ProgrammableObject};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub schema: String,
    pub name: String,
    pub kind: ProgrammableKind,
    pub snippet: String,
}

/// Local SQLite FTS5 index for sub-20ms SP/View/Function search and dependency traversal.
pub struct CatalogIndex {
    conn: Connection,
}

impl CatalogIndex {
    pub fn open_in_memory() -> Result<Self, DbError> {
        let conn = Connection::open_in_memory().map_err(map_sql_err)?;
        let idx = Self { conn };
        idx.init_schema()?;
        Ok(idx)
    }

    pub fn open(path: &Path) -> Result<Self, DbError> {
        let conn = Connection::open(path).map_err(map_sql_err)?;
        let idx = Self { conn };
        idx.init_schema()?;
        Ok(idx)
    }

    fn init_schema(&self) -> Result<(), DbError> {
        self.conn
            .execute_batch(
                "
                CREATE TABLE IF NOT EXISTS objects (
                    obj_key TEXT PRIMARY KEY,
                    schema_name TEXT NOT NULL,
                    object_name TEXT NOT NULL,
                    kind TEXT NOT NULL,
                    definition TEXT NOT NULL
                );
                CREATE VIRTUAL TABLE IF NOT EXISTS objects_fts USING fts5(
                    obj_key UNINDEXED,
                    schema_name,
                    object_name,
                    kind,
                    definition
                );
                CREATE TABLE IF NOT EXISTS dependencies (
                    caller_key TEXT NOT NULL,
                    callee_key TEXT NOT NULL,
                    relation TEXT NOT NULL,
                    PRIMARY KEY (caller_key, callee_key, relation)
                );
                CREATE INDEX IF NOT EXISTS idx_dep_callee ON dependencies(callee_key);
                ",
            )
            .map_err(map_sql_err)
    }

    fn with_transaction<T>(&self, f: impl FnOnce() -> Result<T, DbError>) -> Result<T, DbError> {
        self.conn
            .execute_batch("BEGIN IMMEDIATE;")
            .map_err(map_sql_err)?;
        match f() {
            Ok(val) => {
                self.conn.execute_batch("COMMIT;").map_err(map_sql_err)?;
                Ok(val)
            }
            Err(err) => {
                let _ = self.conn.execute_batch("ROLLBACK;");
                Err(err)
            }
        }
    }

    pub fn upsert_object(&self, obj: &ProgrammableObject) -> Result<(), DbError> {
        let key = obj.key();
        let kind_str = obj.kind.as_str();
        self.conn
            .execute(
                "INSERT INTO objects(obj_key, schema_name, object_name, kind, definition)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(obj_key) DO UPDATE SET
                   schema_name = excluded.schema_name,
                   object_name = excluded.object_name,
                   kind = excluded.kind,
                   definition = excluded.definition",
                params![key, obj.schema, obj.name, kind_str, obj.definition],
            )
            .map_err(map_sql_err)?;

        self.conn
            .execute("DELETE FROM objects_fts WHERE obj_key = ?1", params![key])
            .map_err(map_sql_err)?;
        self.conn
            .execute(
                "INSERT INTO objects_fts(obj_key, schema_name, object_name, kind, definition)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![key, obj.schema, obj.name, kind_str, obj.definition],
            )
            .map_err(map_sql_err)?;
        Ok(())
    }

    pub fn upsert_objects(&self, objects: &[ProgrammableObject]) -> Result<(), DbError> {
        if objects.is_empty() {
            return Ok(());
        }
        self.with_transaction(|| {
            let mut upsert_obj = self
                .conn
                .prepare(
                    "INSERT INTO objects(obj_key, schema_name, object_name, kind, definition)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT(obj_key) DO UPDATE SET
                       schema_name = excluded.schema_name,
                       object_name = excluded.object_name,
                       kind = excluded.kind,
                       definition = excluded.definition",
                )
                .map_err(map_sql_err)?;
            let mut del_fts = self
                .conn
                .prepare("DELETE FROM objects_fts WHERE obj_key = ?1")
                .map_err(map_sql_err)?;
            let mut ins_fts = self
                .conn
                .prepare(
                    "INSERT INTO objects_fts(obj_key, schema_name, object_name, kind, definition)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                )
                .map_err(map_sql_err)?;

            for obj in objects {
                let key = obj.key();
                let kind_str = obj.kind.as_str();
                upsert_obj
                    .execute(params![key, obj.schema, obj.name, kind_str, obj.definition])
                    .map_err(map_sql_err)?;
                del_fts.execute(params![key]).map_err(map_sql_err)?;
                ins_fts
                    .execute(params![key, obj.schema, obj.name, kind_str, obj.definition])
                    .map_err(map_sql_err)?;
            }
            Ok(())
        })
    }

    pub fn replace_dependencies(&self, deps: &[ObjectDependency]) -> Result<(), DbError> {
        self.with_transaction(|| {
            self.conn
                .execute("DELETE FROM dependencies", [])
                .map_err(map_sql_err)?;
            let mut stmt = self
                .conn
                .prepare(
                    "INSERT OR IGNORE INTO dependencies(caller_key, callee_key, relation) VALUES (?1, ?2, ?3)",
                )
                .map_err(map_sql_err)?;
            for d in deps {
                stmt.execute(params![d.caller_key, d.callee_key, d.relation])
                    .map_err(map_sql_err)?;
            }
            Ok(())
        })
    }

    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>, DbError> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return self.list_all(limit);
        }
        let fts_expr = build_fts_query(trimmed);
        let mut stmt = self
            .conn
            .prepare(
                "SELECT schema_name, object_name, kind,
                        snippet(objects_fts, 4, '[', ']', '...', 12)
                 FROM objects_fts
                 WHERE objects_fts MATCH ?1
                 ORDER BY rank
                 LIMIT ?2",
            )
            .map_err(map_sql_err)?;

        let rows = stmt
            .query_map(params![fts_expr, limit as i64], |r| {
                let schema: String = r.get(0)?;
                let name: String = r.get(1)?;
                let kind_s: String = r.get(2)?;
                let snippet: String = r.get(3)?;
                Ok((schema, name, kind_s, snippet))
            })
            .map_err(map_sql_err)?;

        let mut hits = Vec::new();
        for row in rows {
            let (schema, name, kind_s, snippet) = row.map_err(map_sql_err)?;
            let kind = ProgrammableKind::from_str_name(&kind_s).unwrap_or(ProgrammableKind::Procedure);
            hits.push(SearchHit {
                schema,
                name,
                kind,
                snippet,
            });
        }
        Ok(hits)
    }

    fn list_all(&self, limit: usize) -> Result<Vec<SearchHit>, DbError> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT schema_name, object_name, kind, substr(definition, 1, 90)
                 FROM objects
                 ORDER BY schema_name, object_name
                 LIMIT ?1",
            )
            .map_err(map_sql_err)?;
        let rows = stmt
            .query_map(params![limit as i64], |r| {
                let schema: String = r.get(0)?;
                let name: String = r.get(1)?;
                let kind_s: String = r.get(2)?;
                let snippet: String = r.get(3)?;
                Ok((schema, name, kind_s, snippet))
            })
            .map_err(map_sql_err)?;

        let mut hits = Vec::new();
        for row in rows {
            let (schema, name, kind_s, snippet) = row.map_err(map_sql_err)?;
            let kind = ProgrammableKind::from_str_name(&kind_s).unwrap_or(ProgrammableKind::Procedure);
            hits.push(SearchHit {
                schema,
                name,
                kind,
                snippet,
            });
        }
        Ok(hits)
    }

    pub fn uses(&self, caller_key: &str) -> Result<Vec<ObjectDependency>, DbError> {
        let mut stmt = self
            .conn
            .prepare("SELECT caller_key, callee_key, relation FROM dependencies WHERE caller_key = ?1 ORDER BY callee_key")
            .map_err(map_sql_err)?;
        collect_deps(&mut stmt, caller_key)
    }

    pub fn used_by(&self, callee_key: &str) -> Result<Vec<ObjectDependency>, DbError> {
        let mut stmt = self
            .conn
            .prepare("SELECT caller_key, callee_key, relation FROM dependencies WHERE callee_key = ?1 ORDER BY caller_key")
            .map_err(map_sql_err)?;
        collect_deps(&mut stmt, callee_key)
    }
}

fn collect_deps(
    stmt: &mut rusqlite::Statement<'_>,
    key: &str,
) -> Result<Vec<ObjectDependency>, DbError> {
    let rows = stmt
        .query_map(params![key], |r| {
            Ok(ObjectDependency {
                caller_key: r.get(0)?,
                callee_key: r.get(1)?,
                relation: r.get(2)?,
            })
        })
        .map_err(map_sql_err)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(map_sql_err)?);
    }
    Ok(out)
}

fn build_fts_query(raw: &str) -> String {
    let tokens: Vec<String> = raw
        .split_whitespace()
        .filter_map(|t| {
            let clean: String = t
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if clean.is_empty() {
                None
            } else {
                Some(format!("{clean}*"))
            }
        })
        .collect();
    if tokens.is_empty() {
        "\"\"".to_string()
    } else {
        tokens.join(" AND ")
    }
}

fn map_sql_err(err: rusqlite::Error) -> DbError {
    DbError::Query(err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fts5_searches_sp_body_and_tracks_dependencies() {
        let idx = CatalogIndex::open_in_memory().expect("open catalog");
        idx.upsert_object(&ProgrammableObject {
            schema: "dbo".into(),
            name: "usp_PostInvoice".into(),
            kind: ProgrammableKind::Procedure,
            definition: "CREATE PROCEDURE dbo.usp_PostInvoice AS INSERT INTO dbo.StockLedger VALUES (1);".into(),
            parameters: vec![],
        })
        .expect("upsert sp");
        idx.upsert_object(&ProgrammableObject {
            schema: "dbo".into(),
            name: "vw_SalesSummary".into(),
            kind: ProgrammableKind::View,
            definition: "CREATE VIEW dbo.vw_SalesSummary AS SELECT * FROM dbo.Invoices;".into(),
            parameters: vec![],
        })
        .expect("upsert view");

        idx.replace_dependencies(&[ObjectDependency {
            caller_key: "dbo.usp_PostInvoice".into(),
            callee_key: "dbo.StockLedger".into(),
            relation: "INSERT".into(),
        }])
        .expect("deps");

        let hits = idx.search("StockLedger", 10).expect("search");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "usp_PostInvoice");

        let callers = idx.used_by("dbo.StockLedger").expect("used_by");
        assert_eq!(callers.len(), 1);
        assert_eq!(callers[0].caller_key, "dbo.usp_PostInvoice");
    }

    #[test]
    fn batch_upsert_objects_updates_and_indexes_in_single_transaction() {
        let idx = CatalogIndex::open_in_memory().expect("open catalog");
        let initial = vec![
            ProgrammableObject {
                schema: "dbo".into(),
                name: "usp_A".into(),
                kind: ProgrammableKind::Procedure,
                definition: "CREATE PROCEDURE dbo.usp_A AS SELECT * FROM dbo.OldTable;".into(),
                parameters: vec![],
            },
            ProgrammableObject {
                schema: "dbo".into(),
                name: "vw_B".into(),
                kind: ProgrammableKind::View,
                definition: "CREATE VIEW dbo.vw_B AS SELECT * FROM dbo.StockLedger;".into(),
                parameters: vec![],
            },
        ];
        idx.upsert_objects(&initial).expect("batch insert");
        assert_eq!(idx.search("OldTable", 10).expect("search").len(), 1);

        let updated = vec![ProgrammableObject {
            schema: "dbo".into(),
            name: "usp_A".into(),
            kind: ProgrammableKind::Procedure,
            definition: "CREATE PROCEDURE dbo.usp_A AS SELECT * FROM dbo.NewTable;".into(),
            parameters: vec![],
        }];
        idx.upsert_objects(&updated).expect("batch update");
        assert!(idx.search("OldTable", 10).expect("old cleared").is_empty());
        assert_eq!(idx.search("NewTable", 10).expect("new indexed").len(), 1);
        assert_eq!(idx.search("StockLedger", 10).expect("vw_B kept").len(), 1);
    }
}
