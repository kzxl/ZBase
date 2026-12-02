use std::collections::HashMap;
use zbase_core::{ColumnData, DbError, QueryOutput, ResultSet};

use crate::diagnostics::run_diagnostics;
use crate::model::{ExecutionPlanReport, PlanMode, PlanNode, PlanSummary};

/// Parses SQLite `EXPLAIN QUERY PLAN` TSV lines (`id\tparent\tnotused\tdetail`) emitted by `zbase-sqlite`.
pub fn parse_sqlite_eqp_raw(
    sql: &str,
    raw_tsv: &str,
    elapsed_ms: Option<u64>,
    mode: PlanMode,
) -> Result<ExecutionPlanReport, DbError> {
    let mut rows = Vec::new();
    for (idx, line) in raw_tsv.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.splitn(4, '\t');
        let id = parts.next().and_then(|s| s.parse::<i64>().ok()).unwrap_or(idx as i64);
        let parent = parts.next().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
        let _notused = parts.next();
        let detail = parts.next().unwrap_or(trimmed).to_string();
        rows.push((id, parent, detail));
    }
    if rows.is_empty() {
        return Err(DbError::Query("empty SQLite EXPLAIN QUERY PLAN output".into()));
    }
    Ok(build_eqp_report(sql, rows, elapsed_ms, mode))
}

/// Parses SQLite `EXPLAIN QUERY PLAN` `QueryOutput` result set (`id, parent, notused, detail`).
pub fn parse_sqlite_eqp(
    sql: &str,
    output: &QueryOutput,
    mode: PlanMode,
) -> Result<ExecutionPlanReport, DbError> {
    let rs = output
        .result_sets
        .first()
        .ok_or_else(|| DbError::Query("EXPLAIN QUERY PLAN returned no result set".into()))?;

    let row_count = rs.row_count();
    let mut rows = Vec::with_capacity(row_count);
    for row_idx in 0..row_count {
        let id = cell_i64(rs, row_idx, 0).unwrap_or(row_idx as i64);
        let parent = cell_i64(rs, row_idx, 1).unwrap_or(0);
        let detail = if rs.column_count() > 3 {
            rs.format_cell(row_idx, 3).into_owned()
        } else {
            String::new()
        };
        rows.push((id, parent, detail));
    }
    let elapsed = (mode == PlanMode::Actual && output.elapsed_ms > 0).then_some(output.elapsed_ms);
    Ok(build_eqp_report(sql, rows, elapsed, mode))
}

fn build_eqp_report(
    sql: &str,
    rows: Vec<(i64, i64, String)>,
    elapsed_ms: Option<u64>,
    mode: PlanMode,
) -> ExecutionPlanReport {
    let mut depth_by_id: HashMap<usize, usize> = HashMap::new();
    let mut raw_lines = Vec::with_capacity(rows.len());
    let mut nodes = Vec::with_capacity(rows.len());

    for (row_idx, (id, parent, detail)) in rows.into_iter().enumerate() {
        let node_id = usize::try_from(id.max(0)).unwrap_or(row_idx);
        let parent_id = (parent > 0).then(|| usize::try_from(parent).unwrap_or(0));
        let depth = parent_id
            .and_then(|pid| depth_by_id.get(&pid).copied())
            .map(|d| d + 1)
            .unwrap_or(0);
        depth_by_id.insert(node_id, depth);

        let (physical_op, target_object, warnings) = classify_eqp_detail(&detail);
        let logical_op = detail.clone();
        raw_lines.push(format!("{id}|{parent}|{detail}"));

        nodes.push(PlanNode {
            node_id,
            parent_id,
            depth,
            physical_op,
            logical_op,
            target_object,
            est_rows: 0.0,
            est_cost_pct: 0.0,
            est_subtree_cost: 0.0,
            act_rows: None,
            act_executions: None,
            exclusive_time_ms: None,
            subtree_time_ms: None,
            exclusive_cpu_ms: None,
            logical_reads: None,
            physical_reads: None,
            parallel: false,
            predicate: Some(detail),
            warnings,
        });
    }

    let n = nodes.len();
    if n > 0 {
        let pct = 100.0 / (n as f64);
        for node in &mut nodes {
            node.est_cost_pct = pct;
        }
    }

    let summary = PlanSummary {
        total_elapsed_ms: elapsed_ms.map(|ms| ms as f64),
        ..Default::default()
    };

    let mut report = ExecutionPlanReport {
        engine: "SQLite".into(),
        mode,
        statement_text: sql.trim().to_string(),
        nodes,
        missing_indexes: Vec::new(),
        diagnostics: Vec::new(),
        wait_stats: Vec::new(),
        parameter_diffs: Vec::new(),
        summary,
        raw_plan: raw_lines.join("\n"),
    };
    run_diagnostics(&mut report);
    report
}

fn cell_i64(rs: &ResultSet, row_idx: usize, col_idx: usize) -> Option<i64> {
    match rs.data.get(col_idx)? {
        ColumnData::Int64(v) => v.get(row_idx).copied().flatten(),
        ColumnData::Text(v) => v
            .get(row_idx)
            .and_then(|s| s.as_deref())
            .and_then(|s| s.parse::<i64>().ok()),
        _ => None,
    }
}

fn classify_eqp_detail(detail: &str) -> (String, Option<String>, Vec<String>) {
    let up = detail.to_ascii_uppercase();
    let mut warnings = Vec::new();
    if up.contains("USE TEMP B-TREE") {
        warnings.push("USE TEMP B-TREE for ORDER BY / GROUP BY".into());
    }

    let target = extract_sqlite_target(detail);
    let op = if up.starts_with("SCAN ") {
        "Scan".to_string()
    } else if up.starts_with("SEARCH ") {
        if up.contains("USING COVERING INDEX") {
            "Covering Index Search".to_string()
        } else if up.contains("USING INDEX") || up.contains("USING INTEGER PRIMARY KEY") {
            "Index Search".to_string()
        } else {
            "Search".to_string()
        }
    } else if up.starts_with("USE TEMP B-TREE") {
        "Temp B-Tree Sort".to_string()
    } else if up.starts_with("CO-ROUTINE") || up.contains("SUBQUERY") {
        "Subquery".to_string()
    } else {
        detail
            .split_whitespace()
            .take(3)
            .collect::<Vec<_>>()
            .join(" ")
    };

    (op, target, warnings)
}

fn extract_sqlite_target(detail: &str) -> Option<String> {
    let tokens: Vec<&str> = detail.split_whitespace().collect();
    for i in 0..tokens.len() {
        if matches!(tokens[i].to_ascii_uppercase().as_str(), "SCAN" | "SEARCH") {
            if let Some(&tbl) = tokens.get(i + 1) {
                return Some(tbl.trim_matches(['"', '\'', '`']).to_string());
            }
        }
    }
    None
}
