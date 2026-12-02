use crate::session::MysqlSession;
use zbase_core::{ActiveSessionInfo, DbError, DbaMonitorSnapshot, TableStorageInfo};

pub const MYSQL_ACTIVE_SESSIONS_SQL: &str = "SELECT
    CAST(ID AS CHAR) AS session_id,
    COALESCE(STATE, COALESCE(COMMAND, 'unknown')) AS status,
    COALESCE(DB, '') AS database_name,
    COMMAND AS wait_type,
    NULL AS blocking_session_id,
    CAST(COALESCE(TIME, 0) * 1000 AS UNSIGNED) AS elapsed_ms,
    COALESCE(LEFT(INFO, 200), '') AS sql_preview
FROM information_schema.processlist
WHERE ID <> CONNECTION_ID()
  AND COMMAND <> 'Sleep'
ORDER BY TIME DESC
LIMIT 100;";

pub const MYSQL_TABLE_STORAGE_SQL: &str = "SELECT
    TABLE_SCHEMA AS schema_name,
    TABLE_NAME AS table_name,
    CAST(COALESCE(TABLE_ROWS, 0) AS UNSIGNED) AS row_count,
    CAST(COALESCE(DATA_LENGTH, 0) DIV 1024 AS UNSIGNED) AS data_kb,
    CAST(COALESCE(INDEX_LENGTH, 0) DIV 1024 AS UNSIGNED) AS index_kb,
    CAST((COALESCE(DATA_LENGTH, 0) + COALESCE(INDEX_LENGTH, 0)) DIV 1024 AS UNSIGNED) AS total_kb
FROM information_schema.tables
WHERE TABLE_TYPE = 'BASE TABLE'
  AND TABLE_SCHEMA NOT IN ('mysql', 'information_schema', 'performance_schema', 'sys')
ORDER BY (COALESCE(DATA_LENGTH, 0) + COALESCE(INDEX_LENGTH, 0)) DESC, TABLE_SCHEMA, TABLE_NAME
LIMIT 100;";

pub(crate) fn collect_mysql_monitor(sess: &MysqlSession) -> Result<DbaMonitorSnapshot, DbError> {
    let mut active_sessions = Vec::new();
    if let Ok(sets) = sess.run_raw_query(MYSQL_ACTIVE_SESSIONS_SQL, 100) {
        if let Some((rs, _)) = sets.first() {
            for r in 0..rs.row_count() {
                active_sessions.push(ActiveSessionInfo {
                    session_id: rs.format_cell(r, 0).into_owned(),
                    status: rs.format_cell(r, 1).into_owned(),
                    database: rs.format_cell(r, 2).into_owned(),
                    wait_type: (!rs.is_null(r, 3)).then(|| rs.format_cell(r, 3).into_owned()),
                    blocking_session_id: (!rs.is_null(r, 4))
                        .then(|| rs.format_cell(r, 4).into_owned()),
                    elapsed_ms: rs.format_cell(r, 5).parse::<u64>().unwrap_or(0),
                    sql_preview: rs.format_cell_single_line(r, 6, 160),
                });
            }
        }
    }

    let mut table_storage = Vec::new();
    if let Ok(sets) = sess.run_raw_query(MYSQL_TABLE_STORAGE_SQL, 100) {
        if let Some((rs, _)) = sets.first() {
            for r in 0..rs.row_count() {
                table_storage.push(TableStorageInfo {
                    schema: rs.format_cell(r, 0).into_owned(),
                    name: rs.format_cell(r, 1).into_owned(),
                    row_count: rs.format_cell(r, 2).parse::<u64>().unwrap_or(0),
                    data_kb: rs.format_cell(r, 3).parse::<u64>().ok(),
                    index_kb: rs.format_cell(r, 4).parse::<u64>().ok(),
                    total_kb: rs.format_cell(r, 5).parse::<u64>().ok(),
                });
            }
        }
    }

    Ok(DbaMonitorSnapshot {
        engine: "MySQL".into(),
        active_sessions,
        table_storage,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mysql_monitor_queries_inspect_processlist_and_tables() {
        assert!(MYSQL_ACTIVE_SESSIONS_SQL.contains("information_schema.processlist"));
        assert!(MYSQL_ACTIVE_SESSIONS_SQL.contains("CONNECTION_ID()"));
        assert!(MYSQL_TABLE_STORAGE_SQL.contains("information_schema.tables"));
        assert!(MYSQL_TABLE_STORAGE_SQL.contains("DATA_LENGTH"));
    }
}
