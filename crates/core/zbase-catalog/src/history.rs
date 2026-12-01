use rusqlite::{params, Connection};
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use zbase_core::DbError;

const MAX_HISTORY_ROWS: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    pub id: i64,
    pub executed_at_epoch: i64,
    pub database: String,
    pub sql: String,
    pub elapsed_ms: u64,
    pub row_count: usize,
    pub ok: bool,
    pub error: Option<String>,
}

/// Persistent SQLite query execution history store.
pub struct HistoryStore {
    conn: Connection,
}

impl HistoryStore {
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
                "
                CREATE TABLE IF NOT EXISTS query_history (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    executed_at INTEGER NOT NULL,
                    database_name TEXT NOT NULL,
                    sql_text TEXT NOT NULL,
                    elapsed_ms INTEGER NOT NULL,
                    row_count INTEGER NOT NULL,
                    ok INTEGER NOT NULL,
                    error_text TEXT
                );
                CREATE INDEX IF NOT EXISTS idx_history_recent ON query_history(id DESC);
                ",
            )
            .map_err(map_sql_err)
    }

    pub fn record(
        &self,
        database: &str,
        sql: &str,
        elapsed_ms: u64,
        row_count: usize,
        error: Option<&str>,
    ) -> Result<i64, DbError> {
        if sql.trim().is_empty() {
            return Ok(0);
        }
        let epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let ok = if error.is_none() { 1i64 } else { 0i64 };
        self.conn
            .execute(
                "INSERT INTO query_history(executed_at, database_name, sql_text, elapsed_ms, row_count, ok, error_text)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    epoch,
                    database,
                    sql,
                    elapsed_ms as i64,
                    row_count as i64,
                    ok,
                    error,
                ],
            )
            .map_err(map_sql_err)?;
        let id = self.conn.last_insert_rowid();
        let _ = self.conn.execute(
            "DELETE FROM query_history
             WHERE id NOT IN (SELECT id FROM query_history ORDER BY id DESC LIMIT ?1)",
            params![MAX_HISTORY_ROWS as i64],
        );
        Ok(id)
    }

    pub fn recent(&self, filter: &str, limit: usize) -> Result<Vec<HistoryEntry>, DbError> {
        let trimmed = filter.trim();
        let sql = if trimmed.is_empty() {
            "SELECT id, executed_at, database_name, sql_text, elapsed_ms, row_count, ok, error_text
             FROM query_history
             ORDER BY id DESC
             LIMIT ?1"
        } else {
            "SELECT id, executed_at, database_name, sql_text, elapsed_ms, row_count, ok, error_text
             FROM query_history
             WHERE sql_text LIKE ?2 OR database_name LIKE ?2
             ORDER BY id DESC
             LIMIT ?1"
        };

        let mut stmt = self.conn.prepare(sql).map_err(map_sql_err)?;
        let mapper = |r: &rusqlite::Row<'_>| -> rusqlite::Result<HistoryEntry> {
            let elapsed: i64 = r.get(4)?;
            let rows: i64 = r.get(5)?;
            let ok_int: i64 = r.get(6)?;
            Ok(HistoryEntry {
                id: r.get(0)?,
                executed_at_epoch: r.get(1)?,
                database: r.get(2)?,
                sql: r.get(3)?,
                elapsed_ms: elapsed.max(0) as u64,
                row_count: rows.max(0) as usize,
                ok: ok_int != 0,
                error: r.get(7)?,
            })
        };

        let rows = if trimmed.is_empty() {
            stmt.query_map(params![limit as i64], mapper)
        } else {
            let pat = format!("%{trimmed}%");
            stmt.query_map(params![limit as i64, pat], mapper)
        }
        .map_err(map_sql_err)?;

        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(map_sql_err)?);
        }
        Ok(out)
    }

    pub fn clear(&self) -> Result<(), DbError> {
        self.conn
            .execute("DELETE FROM query_history", [])
            .map_err(map_sql_err)?;
        Ok(())
    }
}

fn map_sql_err(err: rusqlite::Error) -> DbError {
    DbError::Query(err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_filters_orders_newest_first_and_clears_history() {
        let store = HistoryStore::open_in_memory().expect("open history");
        assert_eq!(
            store.record("KhoMOP", "   ", 1, 0, None).expect("empty ignored"),
            0
        );
        store
            .record("KhoMOP", "SELECT * FROM dbo.Invoices;", 12, 4, None)
            .expect("rec 1");
        store
            .record(
                "MDSManagement",
                "SELECT * FROM dbo.BadTable;",
                5,
                0,
                Some("Invalid object name"),
            )
            .expect("rec 2");

        let all = store.recent("", 20).expect("recent all");
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].database, "MDSManagement");
        assert!(!all[0].ok);
        assert_eq!(all[0].error.as_deref(), Some("Invalid object name"));
        assert!(all[1].ok);
        assert_eq!(all[1].row_count, 4);

        let filtered = store.recent("Invoices", 20).expect("filter sql");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].database, "KhoMOP");

        let by_db = store.recent("MDS", 20).expect("filter db");
        assert_eq!(by_db.len(), 1);

        store.clear().expect("clear");
        assert!(store.recent("", 20).expect("cleared").is_empty());
    }
}
