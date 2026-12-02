use crate::session::MssqlSession;
use zbase_core::{ActiveSessionInfo, DbError, DbaMonitorSnapshot, TableStorageInfo};

pub const SYS_ACTIVE_REQUESTS_SQL: &str = "SELECT
    CAST(r.session_id AS NVARCHAR(16)) AS session_id,
    r.status,
    COALESCE(DB_NAME(r.database_id), N'') AS database_name,
    r.wait_type,
    CASE WHEN r.blocking_session_id > 0 THEN CAST(r.blocking_session_id AS NVARCHAR(16)) ELSE NULL END AS blocking_session_id,
    CAST(r.total_elapsed_time AS BIGINT) AS elapsed_ms,
    COALESCE(LEFT(t.text, 200), N'') AS sql_preview
FROM sys.dm_exec_requests r
CROSS APPLY sys.dm_exec_sql_text(r.sql_handle) t
WHERE r.session_id <> @@SPID
ORDER BY r.total_elapsed_time DESC;";

pub const SYS_TABLE_STORAGE_SQL: &str = "SELECT TOP 100
    s.name AS schema_name,
    t.name AS table_name,
    SUM(CASE WHEN p.index_id IN (0, 1) THEN p.row_count ELSE 0 END) AS row_count,
    SUM(p.in_row_data_page_count) * 8 AS data_kb,
    SUM(CASE WHEN p.index_id > 1 THEN p.used_page_count ELSE 0 END) * 8 AS index_kb,
    SUM(p.used_page_count) * 8 AS total_kb
FROM sys.tables t
INNER JOIN sys.schemas s ON t.schema_id = s.schema_id
INNER JOIN sys.dm_db_partition_stats p ON t.object_id = p.object_id
WHERE t.is_ms_shipped = 0
GROUP BY s.name, t.name
ORDER BY SUM(p.used_page_count) DESC, s.name, t.name;";

pub(crate) fn collect_mssql_monitor(sess: &MssqlSession) -> Result<DbaMonitorSnapshot, DbError> {
    let mut active_sessions = Vec::new();
    if let Ok(sets) = sess.run_raw_query(SYS_ACTIVE_REQUESTS_SQL, 100) {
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
                    sql_preview: rs
                        .format_cell_single_line(r, 6, 160),
                });
            }
        }
    }

    let mut table_storage = Vec::new();
    if let Ok(sets) = sess.run_raw_query(SYS_TABLE_STORAGE_SQL, 100) {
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
        engine: "MSSQL".into(),
        active_sessions,
        table_storage,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dmv_monitor_queries_filter_self_spid_and_system_tables() {
        assert!(SYS_ACTIVE_REQUESTS_SQL.contains("sys.dm_exec_requests"));
        assert!(SYS_ACTIVE_REQUESTS_SQL.contains("r.session_id <> @@SPID"));
        assert!(SYS_TABLE_STORAGE_SQL.contains("sys.dm_db_partition_stats"));
        assert!(SYS_TABLE_STORAGE_SQL.contains("t.is_ms_shipped = 0"));
    }
}
