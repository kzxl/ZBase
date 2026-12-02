use crate::session::PostgresSession;
use zbase_core::{ActiveSessionInfo, DbError, DbaMonitorSnapshot, TableStorageInfo};

pub const PG_ACTIVE_SESSIONS_SQL: &str = "SELECT
    pid::text AS session_id,
    COALESCE(state, 'unknown') AS status,
    COALESCE(datname, '') AS database_name,
    wait_event_type || ':' || wait_event AS wait_type,
    (pg_blocking_pids(pid))[1]::text AS blocking_session_id,
    GREATEST(0, EXTRACT(EPOCH FROM (clock_timestamp() - query_start)) * 1000)::bigint AS elapsed_ms,
    COALESCE(LEFT(query, 200), '') AS sql_preview
FROM pg_stat_activity
WHERE pid <> pg_backend_pid()
  AND state <> 'idle'
ORDER BY query_start ASC NULLS LAST
LIMIT 100;";

pub const PG_TABLE_STORAGE_SQL: &str = "SELECT
    schemaname AS schema_name,
    relname AS table_name,
    n_live_tup::bigint AS row_count,
    (pg_relation_size(relid) / 1024)::bigint AS data_kb,
    (pg_indexes_size(relid) / 1024)::bigint AS index_kb,
    (pg_total_relation_size(relid) / 1024)::bigint AS total_kb
FROM pg_stat_user_tables
ORDER BY pg_total_relation_size(relid) DESC, schemaname, relname
LIMIT 100;";

pub(crate) fn collect_postgres_monitor(sess: &PostgresSession) -> Result<DbaMonitorSnapshot, DbError> {
    let mut active_sessions = Vec::new();
    if let Ok(sets) = sess.run_raw_query(PG_ACTIVE_SESSIONS_SQL, 100) {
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
    if let Ok(sets) = sess.run_raw_query(PG_TABLE_STORAGE_SQL, 100) {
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
        engine: "PostgreSQL".into(),
        active_sessions,
        table_storage,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pg_monitor_queries_filter_backend_pid_and_measure_sizes() {
        assert!(PG_ACTIVE_SESSIONS_SQL.contains("pg_stat_activity"));
        assert!(PG_ACTIVE_SESSIONS_SQL.contains("pg_backend_pid()"));
        assert!(PG_TABLE_STORAGE_SQL.contains("pg_stat_user_tables"));
        assert!(PG_TABLE_STORAGE_SQL.contains("pg_total_relation_size"));
    }
}
