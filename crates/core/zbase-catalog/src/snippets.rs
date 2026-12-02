use rusqlite::{params, Connection};
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use zbase_core::DbError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SqlSnippet {
    pub id: i64,
    pub name: String,
    pub category: String,
    pub sql: String,
    pub updated_at: u64,
}

/// Persistent SQLite store for reusable SQL/T-SQL snippets.
pub struct SnippetStore {
    conn: Connection,
}

impl SnippetStore {
    pub fn open_in_memory() -> Result<Self, DbError> {
        let conn = Connection::open_in_memory().map_err(map_sql_err)?;
        let store = Self { conn };
        store.init_schema()?;
        Ok(store)
    }

    pub fn open(path: &Path) -> Result<Self, DbError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path).map_err(map_sql_err)?;
        let store = Self { conn };
        store.init_schema()?;
        Ok(store)
    }

    fn init_schema(&self) -> Result<(), DbError> {
        self.conn
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS sql_snippets (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    name TEXT NOT NULL UNIQUE,
                    category TEXT NOT NULL,
                    sql_body TEXT NOT NULL,
                    updated_at INTEGER NOT NULL
                );",
            )
            .map_err(map_sql_err)
    }

    pub fn save(&self, name: &str, category: &str, sql: &str) -> Result<i64, DbError> {
        let trimmed_name = name.trim();
        let trimmed_sql = sql.trim();
        if trimmed_name.is_empty() || trimmed_sql.is_empty() {
            return Err(DbError::InvalidArgument(
                "snippet name and SQL body cannot be empty".into(),
            ));
        }
        let cat = if category.trim().is_empty() {
            "General"
        } else {
            category.trim()
        };
        let now = now_epoch_secs();
        self.conn
            .execute(
                "INSERT INTO sql_snippets (name, category, sql_body, updated_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(name) DO UPDATE SET
                   category = excluded.category,
                   sql_body = excluded.sql_body,
                   updated_at = excluded.updated_at",
                params![trimmed_name, cat, trimmed_sql, now as i64],
            )
            .map_err(map_sql_err)?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn list(&self, filter: &str, limit: usize) -> Result<Vec<SqlSnippet>, DbError> {
        let cap = limit.clamp(1, 200) as i64;
        let q = filter.trim();
        let mut out = Vec::new();
        if q.is_empty() {
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT id, name, category, sql_body, updated_at
                     FROM sql_snippets ORDER BY updated_at DESC, id DESC LIMIT ?1",
                )
                .map_err(map_sql_err)?;
            let rows = stmt
                .query_map(params![cap], map_row)
                .map_err(map_sql_err)?;
            for r in rows {
                out.push(r.map_err(map_sql_err)?);
            }
        } else {
            let pat = format!("%{q}%");
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT id, name, category, sql_body, updated_at
                     FROM sql_snippets
                     WHERE name LIKE ?1 OR category LIKE ?1 OR sql_body LIKE ?1
                     ORDER BY updated_at DESC, id DESC LIMIT ?2",
                )
                .map_err(map_sql_err)?;
            let rows = stmt
                .query_map(params![pat, cap], map_row)
                .map_err(map_sql_err)?;
            for r in rows {
                out.push(r.map_err(map_sql_err)?);
            }
        }
        Ok(out)
    }

    pub fn delete(&self, id: i64) -> Result<bool, DbError> {
        let changed = self
            .conn
            .execute("DELETE FROM sql_snippets WHERE id = ?1", params![id])
            .map_err(map_sql_err)?;
        Ok(changed > 0)
    }

    pub fn seed_defaults_if_empty(&self) -> Result<(), DbError> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM sql_snippets", [], |r| r.get(0))
            .map_err(map_sql_err)?;
        if count > 0 {
            return Ok(());
        }
        self.save(
            "Top 100 Rows (MSSQL)",
            "Query",
            "SELECT TOP 100 *\nFROM dbo.TableName\nORDER BY 1 DESC;",
        )?;
        self.save(
            "Dry-Run Transaction Wrapper",
            "Safety",
            "BEGIN TRAN;\n-- Verify changes safely\nSELECT @@TRANCOUNT AS OpenTx;\nROLLBACK TRAN;",
        )?;
        self.save(
            "Find Active Blocking Queries",
            "DBA",
            "SELECT session_id, status, blocking_session_id, wait_type, total_elapsed_time\nFROM sys.dm_exec_requests\nWHERE session_id <> @@SPID;",
        )?;
        Ok(())
    }
}

fn map_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<SqlSnippet> {
    Ok(SqlSnippet {
        id: row.get(0)?,
        name: row.get(1)?,
        category: row.get(2)?,
        sql: row.get(3)?,
        updated_at: row.get::<_, i64>(4)?.max(0) as u64,
    })
}

fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn map_sql_err(err: rusqlite::Error) -> DbError {
    DbError::Query(err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_upserts_filters_seeds_and_deletes_snippets() {
        let store = SnippetStore::open_in_memory().expect("open");
        store.seed_defaults_if_empty().expect("seed");
        assert_eq!(store.list("", 20).expect("list").len(), 3);

        let id = store
            .save("Pending Invoices", "ERP", "SELECT * FROM Invoices WHERE Status = 'PENDING';")
            .expect("save");
        let filtered = store.list("ERP", 10).expect("filter");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].name, "Pending Invoices");

        store
            .save("Pending Invoices", "ERP", "SELECT TOP 50 * FROM Invoices WHERE Status = 'PENDING';")
            .expect("upsert");
        let updated = store.list("Pending Invoices", 10).expect("updated");
        assert_eq!(updated.len(), 1);
        assert!(updated[0].sql.contains("TOP 50"));

        assert!(store.delete(id).expect("delete"));
        assert!(store.list("Pending Invoices", 10).expect("after del").is_empty());
        assert!(store.save("  ", "Cat", "SELECT 1").is_err());
    }
}
