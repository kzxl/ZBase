use crate::decode;
use rusqlite::Connection;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use zbase_core::{
    ActiveSessionInfo, ConnectionProfile, DbError, DbaMonitorSnapshot, EnvGuard, MessageSeverity,
    QueryMessage, QueryOutput, ResultSet, TableStorageInfo,
};
use zbase_dialect::{split_batches, SqlDialectKind};

pub(crate) fn execute_sqlite_batches(
    conn: &Mutex<Connection>,
    profile: &ConnectionProfile,
    max_rows: usize,
    interrupt: &Arc<rusqlite::InterruptHandle>,
    cancelled: &Arc<AtomicBool>,
    sql: &str,
    timeout_secs: Option<u64>,
) -> Result<QueryOutput, DbError> {
    let mut dummy = |_rs: ResultSet, _last: bool| true;
    execute_sqlite_impl(
        conn,
        profile,
        max_rows,
        0,
        interrupt,
        cancelled,
        sql,
        timeout_secs,
        None,
        &mut dummy,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn execute_sqlite_streaming(
    conn: &Mutex<Connection>,
    profile: &ConnectionProfile,
    interrupt: &Arc<rusqlite::InterruptHandle>,
    cancelled: &Arc<AtomicBool>,
    sql: &str,
    timeout_secs: Option<u64>,
    chunk_rows: usize,
    on_chunk: &mut dyn FnMut(ResultSet, bool) -> bool,
) -> Result<QueryOutput, DbError> {
    let mut sink = |_rs: ResultSet, _last: bool| true;
    let _ = &mut sink;
    execute_sqlite_impl(
        conn,
        profile,
        0,
        chunk_rows.max(1),
        interrupt,
        cancelled,
        sql,
        timeout_secs,
        Some(on_chunk),
        &mut sink,
    )
}

#[allow(clippy::too_many_arguments)]
fn execute_sqlite_impl(
    conn: &Mutex<Connection>,
    profile: &ConnectionProfile,
    max_rows: usize,
    chunk_rows: usize,
    interrupt: &Arc<rusqlite::InterruptHandle>,
    cancelled: &Arc<AtomicBool>,
    sql: &str,
    timeout_secs: Option<u64>,
    stream_cb: Option<&mut dyn FnMut(ResultSet, bool) -> bool>,
    _unused: &mut dyn FnMut(ResultSet, bool) -> bool,
) -> Result<QueryOutput, DbError> {
    EnvGuard::check_sql(profile.env, profile.read_only, sql)?;
    let batches = split_batches(sql, SqlDialectKind::Sqlite);
    if batches.is_empty() {
        return Err(DbError::InvalidArgument("no executable SQL statements".into()));
    }

    cancelled.store(false, Ordering::SeqCst);
    let timed_out = Arc::new(AtomicBool::new(false));
    let done_pair = Arc::new((Mutex::new(false), Condvar::new()));

    let watchdog = timeout_secs.filter(|&s| s > 0).map(|secs| {
        let int_clone = Arc::clone(interrupt);
        let to_flag = Arc::clone(&timed_out);
        let pair = Arc::clone(&done_pair);
        std::thread::spawn(move || {
            let (lock, cv) = &*pair;
            let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            let wait_res = cv.wait_timeout_while(guard, Duration::from_secs(secs), |done| !*done);
            if let Ok((g, timeout_res)) = wait_res {
                guard = g;
                if timeout_res.timed_out() && !*guard {
                    to_flag.store(true, Ordering::SeqCst);
                    int_clone.interrupt();
                }
            }
        })
    });

    let started = Instant::now();
    let res = run_batches_inner(
        conn,
        max_rows,
        chunk_rows,
        &batches,
        cancelled,
        &timed_out,
        timeout_secs,
        stream_cb,
    );

    {
        let (lock, cv) = &*done_pair;
        let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        *guard = true;
        cv.notify_all();
    }
    if let Some(handle) = watchdog {
        let _ = handle.join();
    }

    res.map(|mut out| {
        out.elapsed_ms = started.elapsed().as_millis() as u64;
        out
    })
}

#[allow(clippy::too_many_arguments)]
fn run_batches_inner(
    conn_mutex: &Mutex<Connection>,
    max_rows: usize,
    chunk_rows: usize,
    batches: &[String],
    cancelled: &Arc<AtomicBool>,
    timed_out: &Arc<AtomicBool>,
    timeout_secs: Option<u64>,
    mut stream_cb: Option<&mut dyn FnMut(ResultSet, bool) -> bool>,
) -> Result<QueryOutput, DbError> {
    let conn = conn_mutex.lock().unwrap_or_else(|e| e.into_inner());
    let mut output = QueryOutput::default();
    let map_err_fn = |err: DbError| -> DbError {
        if timed_out.load(Ordering::SeqCst) {
            DbError::Timeout(timeout_secs.unwrap_or(0))
        } else if cancelled.load(Ordering::SeqCst) {
            DbError::Cancelled
        } else {
            err
        }
    };

    for stmt_sql in batches {
        if cancelled.load(Ordering::SeqCst) {
            return Err(DbError::Cancelled);
        }
        if timed_out.load(Ordering::SeqCst) {
            return Err(DbError::Timeout(timeout_secs.unwrap_or(0)));
        }
        let mut stmt = conn
            .prepare(stmt_sql)
            .map_err(|e| map_err_fn(DbError::Query(e.to_string())))?;
        let col_count = stmt.column_count();
        if col_count == 0 {
            let changed = stmt
                .execute([])
                .map_err(|e| map_err_fn(DbError::Query(e.to_string())))? as u64;
            output.affected_rows += changed;
            output.messages.push(QueryMessage {
                severity: MessageSeverity::Info,
                line: None,
                text: format!("{changed} row(s) affected."),
            });
        } else if let Some(ref mut cb) = stream_cb {
            let mut truncated = false;
            let rows = decode::stream_result_set(
                &mut stmt,
                col_count,
                0,
                chunk_rows,
                *cb,
                &mut truncated,
            )
            .map_err(map_err_fn)?;
            output.messages.push(QueryMessage {
                severity: MessageSeverity::Info,
                line: None,
                text: format!("{rows} row(s) returned."),
            });
        } else {
            let (rs, truncated) =
                decode::collect_result_set(&mut stmt, col_count, max_rows).map_err(map_err_fn)?;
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
                        max_rows
                    ),
                });
            }
        }
    }
    Ok(output)
}

pub(crate) fn collect_sqlite_monitor(
    conn: &Connection,
    profile: &ConnectionProfile,
) -> Result<DbaMonitorSnapshot, DbError> {
    let mut stmt = conn
        .prepare(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name",
        )
        .map_err(|e| DbError::Query(e.to_string()))?;
    let names = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| DbError::Query(e.to_string()))?;

    let mut table_storage = Vec::new();
    for name_res in names {
        let name = name_res.map_err(|e| DbError::Query(e.to_string()))?;
        let quoted = format!("\"{}\"", name.replace('"', "\"\""));
        let count_sql = format!("SELECT COUNT(*) FROM {quoted}");
        let row_count: u64 = conn
            .query_row(&count_sql, [], |r| r.get::<_, i64>(0))
            .map(|n| n.max(0) as u64)
            .unwrap_or(0);
        table_storage.push(TableStorageInfo {
            schema: "main".into(),
            name,
            row_count,
            data_kb: None,
            index_kb: None,
            total_kb: None,
        });
    }

    Ok(DbaMonitorSnapshot {
        engine: "SQLite".into(),
        active_sessions: vec![ActiveSessionInfo {
            session_id: "sqlite:1".into(),
            status: "ready".into(),
            database: profile.database.clone(),
            wait_type: None,
            blocking_session_id: None,
            elapsed_ms: 0,
            sql_preview: format!("Connected ({})", profile.host),
        }],
        table_storage,
    })
}
