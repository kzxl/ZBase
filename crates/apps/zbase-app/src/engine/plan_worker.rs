use super::worker::WorkerResponse;
use std::sync::{Arc, Mutex};
use zbase_core::{CatalogNode, DbError, DbSession, QueryCancelHandle, QueryOutput};
use zbase_plan::{
    parse_mssql_showplan, parse_mysql_explain_json, parse_postgres_explain_json,
    parse_sqlite_eqp_raw, ExecutionPlanReport, PlanMode,
};

/// Runs `session.explain_plan` and parses XML Showplan / PG JSON / MySQL JSON / SQLite EQP off the UI thread.
pub fn analyze_session_plan(
    sess: &dyn DbSession,
    sql: &str,
    actual: bool,
) -> Result<(QueryOutput, ExecutionPlanReport), DbError> {
    let (output, raw_plan) = sess.explain_plan(sql, actual)?;
    let mode = if actual {
        PlanMode::Actual
    } else {
        PlanMode::Estimated
    };
    let trimmed = raw_plan.trim_start();
    let report = if trimmed.starts_with('<') {
        parse_mssql_showplan(&raw_plan, mode)?
    } else if trimmed.starts_with('[') {
        parse_postgres_explain_json(sql, &raw_plan, mode)?
    } else if trimmed.starts_with('{') {
        parse_mysql_explain_json(sql, &raw_plan, mode)?
    } else {
        let elapsed = (actual && output.elapsed_ms > 0).then_some(output.elapsed_ms);
        parse_sqlite_eqp_raw(sql, &raw_plan, elapsed, mode)?
    };
    Ok((output, report))
}

pub(crate) fn handle_explain_plan(
    gen_token: u64,
    tab_idx: usize,
    sql: &str,
    actual: bool,
    session: Option<&dyn DbSession>,
) -> WorkerResponse {
    let result = match session {
        Some(sess) => analyze_session_plan(sess, sql, actual).map_err(|e| e.to_string()),
        None => Err("no active database session".into()),
    };
    WorkerResponse::PlanDone {
        gen_token,
        tab_idx,
        actual,
        result: Box::new(result),
    }
}

pub(crate) fn handle_execute_with_cancel(
    gen_token: u64,
    tab_idx: usize,
    sql: &str,
    timeout_secs: Option<u64>,
    session: Option<&dyn DbSession>,
    cancel_slot: &Arc<Mutex<Option<QueryCancelHandle>>>,
) -> WorkerResponse {
    let Some(sess) = session else {
        return WorkerResponse::QueryFailed {
            gen_token,
            tab_idx,
            error: "no active database session".into(),
        };
    };

    {
        let mut guard = cancel_slot.lock().unwrap_or_else(|e| e.into_inner());
        *guard = sess.cancel_handle();
    }
    let res = sess.execute_with_timeout(sql, timeout_secs);
    {
        let mut guard = cancel_slot.lock().unwrap_or_else(|e| e.into_inner());
        *guard = None;
    }

    match res {
        Ok(output) => WorkerResponse::QueryDone {
            gen_token,
            tab_idx,
            output,
        },
        Err(err) => WorkerResponse::QueryFailed {
            gen_token,
            tab_idx,
            error: err.to_string(),
        },
    }
}

pub(crate) fn handle_fetch_dba_monitor(
    gen_token: u64,
    session: Option<&dyn DbSession>,
) -> WorkerResponse {
    let result = match session {
        Some(sess) => sess.monitor_snapshot().map_err(|e| e.to_string()),
        None => Err("no active database session".into()),
    };
    WorkerResponse::DbaMonitorLoaded {
        gen_token,
        result: Box::new(result),
    }
}

pub(crate) fn handle_inspect_table(
    gen_token: u64,
    schema: &str,
    table: &str,
    session: Option<&dyn DbSession>,
) -> WorkerResponse {
    let Some(sess) = session else {
        return WorkerResponse::TableSchemaFailed {
            gen_token,
            error: "no active database session".into(),
        };
    };
    match sess.inspect_table(schema, table) {
        Ok(info) => WorkerResponse::TableSchemaLoaded {
            gen_token,
            schema: info,
        },
        Err(err) => WorkerResponse::TableSchemaFailed {
            gen_token,
            error: err.to_string(),
        },
    }
}

pub(crate) fn collect_catalog_nodes(sess: &dyn DbSession) -> Vec<CatalogNode> {
    let Ok(roots) = sess.list_nodes(None) else {
        return Vec::new();
    };
    let mut nodes = Vec::with_capacity(roots.len() * 4);
    for folder in roots {
        let folder_id = folder.id.clone();
        nodes.push(folder);
        if let Ok(children) = sess.list_nodes(Some(&folder_id)) {
            nodes.extend(children);
        }
    }
    nodes
}
