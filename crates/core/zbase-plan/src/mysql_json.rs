use crate::diagnostics::run_diagnostics;
use crate::model::{ExecutionPlanReport, PlanMode, PlanNode, PlanSummary};
use serde_json::Value;
use zbase_core::DbError;

/// Parses MySQL `EXPLAIN FORMAT=JSON` output into `ExecutionPlanReport`.
pub fn parse_mysql_explain_json(
    sql: &str,
    json_text: &str,
    mode: PlanMode,
) -> Result<ExecutionPlanReport, DbError> {
    let trimmed = json_text.trim();
    if trimmed.is_empty() {
        return Err(DbError::Query("empty MySQL EXPLAIN JSON payload".into()));
    }
    let root: Value = serde_json::from_str(trimmed)
        .map_err(|e| DbError::Query(format!("invalid MySQL EXPLAIN JSON: {e}")))?;

    let query_block = root
        .get("query_block")
        .ok_or_else(|| DbError::Query("MySQL EXPLAIN JSON missing 'query_block' object".into()))?;

    let mut nodes = Vec::new();
    walk_query_block(query_block, None, 0, &mut nodes);

    let total_est_cost = query_block
        .get("cost_info")
        .and_then(|c| c.get("query_cost"))
        .and_then(parse_cost_num)
        .unwrap_or_else(|| nodes.first().map(|n| n.est_subtree_cost).unwrap_or(0.0));

    for node in &mut nodes {
        node.est_cost_pct = if total_est_cost > 0.0 {
            ((node.est_subtree_cost / total_est_cost) * 100.0).clamp(0.0, 100.0)
        } else if node.node_id == 0 {
            100.0
        } else {
            0.0
        };
    }

    let summary = PlanSummary {
        total_est_cost,
        ..Default::default()
    };

    let mut report = ExecutionPlanReport {
        engine: "MySQL".into(),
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

fn walk_query_block(block: &Value, parent_id: Option<usize>, depth: usize, out: &mut Vec<PlanNode>) {
    let qb_cost = block
        .get("cost_info")
        .and_then(|c| c.get("query_cost"))
        .and_then(parse_cost_num)
        .unwrap_or(0.0);

    let select_id = block
        .get("select_id")
        .and_then(Value::as_u64)
        .unwrap_or(1);
    let qb_node_id = out.len();
    out.push(PlanNode {
        node_id: qb_node_id,
        parent_id,
        depth,
        physical_op: format!("Query Block #{select_id}"),
        logical_op: "Select".into(),
        target_object: None,
        est_cost_pct: 0.0,
        est_subtree_cost: qb_cost,
        est_rows: 0.0,
        act_rows: None,
        act_executions: None,
        exclusive_time_ms: None,
        subtree_time_ms: None,
        exclusive_cpu_ms: None,
        logical_reads: None,
        physical_reads: None,
        parallel: false,
        warnings: Vec::new(),
        predicate: None,
    });

    let mut cur_parent = Some(qb_node_id);
    let mut cur_depth = depth + 1;

    for (key, label) in [
        ("ordering_operation", "Sort (Ordering)"),
        ("grouping_operation", "Group Aggregate"),
        ("duplicates_removal", "Distinct"),
        ("buffer_result", "Temp Table Buffer"),
    ] {
        if let Some(op) = block.get(key) {
            let op_id = out.len();
            let using_filesort = op.get("using_filesort").and_then(Value::as_bool).unwrap_or(false);
            let using_temp = op
                .get("using_temporary_table")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let mut warnings = Vec::new();
            if using_filesort {
                warnings.push("using_filesort".into());
            }
            if using_temp {
                warnings.push("using_temporary_table".into());
            }
            out.push(PlanNode {
                node_id: op_id,
                parent_id: cur_parent,
                depth: cur_depth,
                physical_op: label.into(),
                logical_op: key.into(),
                target_object: None,
                est_cost_pct: 0.0,
                est_subtree_cost: qb_cost,
                est_rows: 0.0,
                act_rows: None,
                act_executions: None,
                exclusive_time_ms: None,
                subtree_time_ms: None,
                exclusive_cpu_ms: None,
                logical_reads: None,
                physical_reads: None,
                parallel: false,
                warnings,
                predicate: None,
            });
            cur_parent = Some(op_id);
            cur_depth += 1;
            if let Some(nested) = op.get("nested_loop").and_then(Value::as_array) {
                walk_nested_loop(nested, cur_parent, cur_depth, out);
            }
            if let Some(tbl) = op.get("table") {
                push_table_node(tbl, cur_parent, cur_depth, out);
            }
        }
    }

    if let Some(nested) = block.get("nested_loop").and_then(Value::as_array) {
        walk_nested_loop(nested, cur_parent, cur_depth, out);
    }
    if let Some(tbl) = block.get("table") {
        push_table_node(tbl, cur_parent, cur_depth, out);
    }
}

fn walk_nested_loop(items: &[Value], parent_id: Option<usize>, depth: usize, out: &mut Vec<PlanNode>) {
    for item in items {
        if let Some(tbl) = item.get("table") {
            push_table_node(tbl, parent_id, depth, out);
        }
        if let Some(mat) = item.get("materialized_from_subquery") {
            if let Some(qb) = mat.get("query_block") {
                walk_query_block(qb, parent_id, depth + 1, out);
            }
        }
    }
}

fn push_table_node(tbl: &Value, parent_id: Option<usize>, depth: usize, out: &mut Vec<PlanNode>) {
    let table_name = tbl
        .get("table_name")
        .and_then(Value::as_str)
        .unwrap_or("table");
    let access_type = tbl
        .get("access_type")
        .and_then(Value::as_str)
        .unwrap_or("UNKNOWN");
    let key_name = tbl.get("key").and_then(Value::as_str);

    // Map `ALL` to "Table Scan" so ZBP002 diagnostics trigger uniformly.
    let physical_op = if access_type.eq_ignore_ascii_case("ALL") {
        format!("Table Scan (ALL) on {table_name}")
    } else if access_type.eq_ignore_ascii_case("index") {
        format!("Index Scan ({access_type})")
    } else {
        format!("Index Lookup ({access_type})")
    };

    let target_object = match key_name {
        Some(k) => Some(format!("{table_name} ({k})")),
        None => Some(table_name.to_string()),
    };

    let est_rows = tbl
        .get("rows_examined_per_scan")
        .or_else(|| tbl.get("rows_produced_per_join"))
        .and_then(Value::as_f64)
        .unwrap_or(0.0);

    let cost_obj = tbl.get("cost_info");
    let est_subtree_cost = cost_obj
        .and_then(|c| c.get("prefix_cost").or_else(|| c.get("read_cost")))
        .and_then(parse_cost_num)
        .unwrap_or(0.0);

    let predicate = tbl
        .get("attached_condition")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);

    let id = out.len();
    out.push(PlanNode {
        node_id: id,
        parent_id,
        depth,
        physical_op,
        logical_op: format!("Access: {access_type}"),
        target_object,
        est_cost_pct: 0.0,
        est_subtree_cost,
        est_rows,
        act_rows: None,
        act_executions: None,
        exclusive_time_ms: None,
        subtree_time_ms: None,
        exclusive_cpu_ms: None,
        logical_reads: None,
        physical_reads: None,
        parallel: false,
        warnings: Vec::new(),
        predicate,
    });
}

fn parse_cost_num(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|s| s.parse::<f64>().ok()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mysql_explain_json_and_flags_full_table_scan() {
        let json = r#"{
          "query_block": {
            "select_id": 1,
            "cost_info": { "query_cost": "142.50" },
            "nested_loop": [
              {
                "table": {
                  "table_name": "invoices",
                  "access_type": "ALL",
                  "rows_examined_per_scan": 1200,
                  "cost_info": { "read_cost": "100.00", "prefix_cost": "120.00" },
                  "attached_condition": "(`erp`.`invoices`.`status` = 'OPEN')"
                }
              },
              {
                "table": {
                  "table_name": "customers",
                  "access_type": "eq_ref",
                  "key": "PRIMARY",
                  "rows_examined_per_scan": 1,
                  "cost_info": { "prefix_cost": "22.50" }
                }
              }
            ]
          }
        }"#;

        let report =
            parse_mysql_explain_json("SELECT * FROM invoices JOIN customers", json, PlanMode::Estimated)
                .expect("parse mysql plan");
        assert_eq!(report.engine, "MySQL");
        assert!(report.nodes.len() >= 3);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.rule_id == "ZBP002" && d.title.contains("invoices")),
            "expected ZBP002 warning on full table scan"
        );
    }
}
