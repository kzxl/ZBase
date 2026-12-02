use serde_json::Value;
use zbase_core::DbError;

use crate::diagnostics::run_diagnostics;
use crate::model::{ExecutionPlanReport, PlanMode, PlanNode, PlanSummary};

/// Parses PostgreSQL `EXPLAIN (FORMAT JSON)` / `EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON)` output.
pub fn parse_postgres_explain_json(
    sql: &str,
    json_text: &str,
    mode: PlanMode,
) -> Result<ExecutionPlanReport, DbError> {
    let trimmed = json_text.trim();
    if trimmed.is_empty() {
        return Err(DbError::Query("empty PostgreSQL EXPLAIN JSON payload".into()));
    }
    let root: Value = serde_json::from_str(trimmed)
        .map_err(|e| DbError::Query(format!("invalid PostgreSQL EXPLAIN JSON: {e}")))?;

    let top = root
        .as_array()
        .and_then(|arr| arr.first())
        .unwrap_or(&root);
    let plan_obj = top
        .get("Plan")
        .ok_or_else(|| DbError::Query("PostgreSQL EXPLAIN JSON missing 'Plan' object".into()))?;

    let mut nodes = Vec::new();
    walk_plan_node(plan_obj, None, 0, &mut nodes);

    let total_est_cost = plan_obj
        .get("Total Cost")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);

    // Compute exclusive cost % from total subtree cost minus direct child subtree costs.
    let subtree_costs: Vec<f64> = nodes.iter().map(|n| n.est_subtree_cost).collect();
    let subtree_times: Vec<Option<f64>> = nodes.iter().map(|n| n.subtree_time_ms).collect();
    for idx in 0..nodes.len() {
        let id = nodes[idx].node_id;
        let child_cost: f64 = nodes
            .iter()
            .enumerate()
            .filter(|(_, c)| c.parent_id == Some(id))
            .map(|(ci, _)| subtree_costs[ci])
            .sum();
        let excl_cost = (subtree_costs[idx] - child_cost).max(0.0);
        nodes[idx].est_cost_pct = if total_est_cost > 0.0 {
            ((excl_cost / total_est_cost) * 100.0).clamp(0.0, 100.0)
        } else if idx == 0 {
            100.0
        } else {
            0.0
        };

        if let Some(sub_t) = subtree_times[idx] {
            let child_time: f64 = nodes
                .iter()
                .enumerate()
                .filter(|(_, c)| c.parent_id == Some(id))
                .filter_map(|(ci, _)| subtree_times[ci])
                .sum();
            nodes[idx].exclusive_time_ms = Some((sub_t - child_time).max(0.0));
        }
    }

    let exec_time = top.get("Execution Time").and_then(Value::as_f64);
    let root_reads = nodes.first().and_then(|n| n.logical_reads);
    let summary = PlanSummary {
        total_est_cost,
        total_elapsed_ms: exec_time.or_else(|| nodes.first().and_then(|n| n.subtree_time_ms)),
        total_logical_reads: root_reads,
        ..Default::default()
    };

    let mut report = ExecutionPlanReport {
        engine: "PostgreSQL".into(),
        mode,
        statement_text: sql.trim().to_string(),
        nodes,
        missing_indexes: Vec::new(),
        diagnostics: Vec::new(),
        wait_stats: Vec::new(),
        parameter_diffs: Vec::new(),
        summary,
        raw_plan: json_text.to_string(),
    };
    run_diagnostics(&mut report);
    Ok(report)
}

fn walk_plan_node(node_val: &Value, parent_id: Option<usize>, depth: usize, out: &mut Vec<PlanNode>) {
    let node_id = out.len();
    let physical_op = node_val
        .get("Node Type")
        .and_then(Value::as_str)
        .unwrap_or("Unknown")
        .to_string();
    let logical_op = node_val
        .get("Join Type")
        .and_then(Value::as_str)
        .map(|j| format!("{j} Join"))
        .unwrap_or_else(|| physical_op.clone());

    let rel = node_val.get("Relation Name").and_then(Value::as_str);
    let idx_name = node_val.get("Index Name").and_then(Value::as_str);
    let target_object = match (rel, idx_name) {
        (Some(r), Some(ix)) => Some(format!("{r} ({ix})")),
        (Some(r), None) => Some(r.to_string()),
        (None, Some(ix)) => Some(ix.to_string()),
        (None, None) => None,
    };

    let est_rows = node_val
        .get("Plan Rows")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let total_cost = node_val
        .get("Total Cost")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);

    let act_loops = node_val.get("Actual Loops").and_then(Value::as_u64);
    let act_rows = node_val.get("Actual Rows").and_then(Value::as_f64).map(|r| {
        let loops = act_loops.unwrap_or(1).max(1) as f64;
        (r * loops).round().max(0.0) as u64
    });
    let subtree_time_ms = node_val
        .get("Actual Total Time")
        .and_then(Value::as_f64)
        .map(|t| t * act_loops.unwrap_or(1).max(1) as f64);

    let shared_hit = node_val.get("Shared Hit Blocks").and_then(Value::as_u64);
    let shared_read = node_val.get("Shared Read Blocks").and_then(Value::as_u64);
    let logical_reads = match (shared_hit, shared_read) {
        (Some(h), Some(r)) => Some(h + r),
        (Some(h), None) => Some(h),
        (None, Some(r)) => Some(r),
        (None, None) => None,
    };

    let predicate = node_val
        .get("Filter")
        .or_else(|| node_val.get("Index Cond"))
        .or_else(|| node_val.get("Hash Cond"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);

    let parallel = node_val
        .get("Parallel Aware")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    out.push(PlanNode {
        node_id,
        parent_id,
        depth,
        physical_op,
        logical_op,
        target_object,
        est_rows,
        est_cost_pct: 0.0,
        est_subtree_cost: total_cost,
        act_rows,
        act_executions: act_loops,
        exclusive_time_ms: None,
        subtree_time_ms,
        exclusive_cpu_ms: None,
        logical_reads,
        physical_reads: shared_read,
        parallel,
        predicate,
        warnings: Vec::new(),
    });

    if let Some(children) = node_val.get("Plans").and_then(Value::as_array) {
        for child in children {
            walk_plan_node(child, Some(node_id), depth + 1, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::PlanSeverity;

    #[test]
    fn parses_estimated_seq_scan_and_triggers_scan_warning() {
        let json = r#"[{
            "Plan": {
                "Node Type": "Seq Scan",
                "Relation Name": "orders",
                "Plan Rows": 1200,
                "Total Cost": 45.5,
                "Filter": "(status = 'PENDING')"
            }
        }]"#;
        let rep = parse_postgres_explain_json("SELECT * FROM orders", json, PlanMode::Estimated)
            .expect("parse estimated");
        assert_eq!(rep.engine, "PostgreSQL");
        assert_eq!(rep.nodes.len(), 1);
        assert_eq!(rep.nodes[0].physical_op, "Seq Scan");
        assert_eq!(rep.nodes[0].target_object.as_deref(), Some("orders"));
        assert!((rep.nodes[0].est_cost_pct - 100.0).abs() < 0.01);
        assert!(rep.diagnostics.iter().any(|d| d.rule_id == "ZBP002" && d.severity >= PlanSeverity::Warning));
    }

    #[test]
    fn parses_actual_nested_join_and_computes_exclusive_metrics() {
        let json = r#"[{
            "Plan": {
                "Node Type": "Hash Join",
                "Join Type": "Inner",
                "Plan Rows": 100,
                "Total Cost": 100.0,
                "Actual Rows": 95,
                "Actual Loops": 1,
                "Actual Total Time": 12.5,
                "Shared Hit Blocks": 40,
                "Shared Read Blocks": 5,
                "Hash Cond": "(o.customer_id = c.id)",
                "Plans": [
                    {
                        "Node Type": "Index Scan",
                        "Relation Name": "orders",
                        "Index Name": "idx_orders_status",
                        "Plan Rows": 100,
                        "Total Cost": 30.0,
                        "Actual Rows": 95,
                        "Actual Loops": 1,
                        "Actual Total Time": 4.0,
                        "Shared Hit Blocks": 25,
                        "Shared Read Blocks": 2
                    },
                    {
                        "Node Type": "Seq Scan",
                        "Relation Name": "customers",
                        "Plan Rows": 500,
                        "Total Cost": 50.0,
                        "Actual Rows": 500,
                        "Actual Loops": 1,
                        "Actual Total Time": 5.5,
                        "Shared Hit Blocks": 15,
                        "Shared Read Blocks": 3
                    }
                ]
            },
            "Execution Time": 13.1
        }]"#;
        let rep = parse_postgres_explain_json("SELECT * FROM orders JOIN customers", json, PlanMode::Actual)
            .expect("parse actual");
        assert_eq!(rep.nodes.len(), 3);
        assert_eq!(rep.summary.total_logical_reads, Some(45));
        assert_eq!(rep.summary.total_elapsed_ms, Some(13.1));
        assert!((rep.nodes[0].est_cost_pct - 20.0).abs() < 0.1);
        assert!((rep.nodes[0].exclusive_time_ms.unwrap_or(0.0) - 3.0).abs() < 0.1);
        assert_eq!(rep.nodes[1].target_object.as_deref(), Some("orders (idx_orders_status)"));
    }
}
