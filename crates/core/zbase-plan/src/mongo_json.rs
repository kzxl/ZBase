use crate::diagnostics::run_diagnostics;
use crate::model::{
    ExecutionPlanReport, MissingIndexAdvice, PlanDiagnostic, PlanMode, PlanNode, PlanSeverity,
    PlanSummary,
};
use serde_json::Value;
use zbase_core::DbError;

/// Parses MongoDB `explain` JSON (`find` queryPlanner/executionStats or `aggregate` stages).
pub fn parse_mongo_explain_json(
    query: &str,
    json_text: &str,
    mode: PlanMode,
) -> Result<ExecutionPlanReport, DbError> {
    let trimmed = json_text.trim();
    if trimmed.is_empty() {
        return Err(DbError::Query("empty MongoDB explain JSON payload".into()));
    }
    let root: Value = serde_json::from_str(trimmed)
        .map_err(|e| DbError::Query(format!("invalid MongoDB explain JSON: {e}")))?;

    let mut nodes = Vec::new();
    let ns = root
        .get("queryPlanner")
        .and_then(|q| q.get("namespace"))
        .and_then(Value::as_str)
        .map(ToString::to_string);

    if let Some(stages) = root.get("stages").and_then(Value::as_array) {
        walk_aggregate_stages(stages, ns.as_deref(), &mut nodes);
    } else if let Some(exec_stages) = root
        .get("executionStats")
        .and_then(|s| s.get("executionStages"))
    {
        walk_stage(exec_stages, None, 0, ns.as_deref(), &mut nodes);
    } else if let Some(win) = root
        .get("queryPlanner")
        .and_then(|q| q.get("winningPlan"))
    {
        let plan_root = win.get("queryPlan").unwrap_or(win);
        walk_stage(plan_root, None, 0, ns.as_deref(), &mut nodes);
    } else {
        return Err(DbError::Query(
            "MongoDB explain JSON missing 'queryPlanner', 'executionStats', or 'stages'".into(),
        ));
    }

    if nodes.is_empty() {
        return Err(DbError::Query("MongoDB explain JSON produced no plan stages".into()));
    }

    assign_cost_shares(&mut nodes);
    let total_elapsed_ms = root
        .get("executionStats")
        .and_then(|s| s.get("executionTimeMillis"))
        .and_then(Value::as_f64)
        .or_else(|| nodes.first().and_then(|n| n.subtree_time_ms));
    let total_reads = root
        .get("executionStats")
        .map(|s| {
            let docs = s.get("totalDocsExamined").and_then(Value::as_u64).unwrap_or(0);
            let keys = s.get("totalKeysExamined").and_then(Value::as_u64).unwrap_or(0);
            docs.saturating_add(keys)
        })
        .or_else(|| {
            let sum: u64 = nodes.iter().filter_map(|n| n.logical_reads).sum();
            (sum > 0).then_some(sum)
        });

    let mut report = ExecutionPlanReport {
        engine: "MongoDB".into(),
        mode,
        statement_text: query.trim().to_string(),
        nodes,
        missing_indexes: Vec::new(),
        diagnostics: Vec::new(),
        wait_stats: Vec::new(),
        parameter_diffs: Vec::new(),
        summary: PlanSummary {
            total_est_cost: 100.0,
            total_elapsed_ms,
            total_logical_reads: total_reads,
            ..Default::default()
        },
        raw_plan: json_text.to_string(),
    };
    run_diagnostics(&mut report);
    add_mongo_diagnostics(&mut report, &root);
    Ok(report)
}

fn walk_aggregate_stages(stages: &[Value], default_ns: Option<&str>, out: &mut Vec<PlanNode>) {
    let mut prev_parent: Option<usize> = None;
    for stage_obj in stages {
        if let Some(cursor) = stage_obj.get("$cursor") {
            let ns = cursor
                .get("queryPlanner")
                .and_then(|q| q.get("namespace"))
                .and_then(Value::as_str)
                .or(default_ns);
            if let Some(exec_stages) = cursor
                .get("executionStats")
                .and_then(|s| s.get("executionStages"))
            {
                let start = out.len();
                walk_stage(exec_stages, prev_parent, 0, ns, out);
                prev_parent = (out.len() > start).then_some(start);
            } else if let Some(win) = cursor.get("queryPlanner").and_then(|q| q.get("winningPlan"))
            {
                let plan_root = win.get("queryPlan").unwrap_or(win);
                let start = out.len();
                walk_stage(plan_root, prev_parent, 0, ns, out);
                prev_parent = (out.len() > start).then_some(start);
            }
            continue;
        }
        let Some(map) = stage_obj.as_object() else { continue };
        let Some((name, body)) = map.iter().find(|(k, _)| k.starts_with('$')) else { continue };
        let node_id = out.len();
        let act_rows = stage_obj.get("nReturned").and_then(Value::as_u64);
        let time_ms = stage_obj.get("executionTimeMillisEstimate").and_then(Value::as_f64);
        let target = body
            .get("from")
            .and_then(Value::as_str)
            .map(ToString::to_string)
            .or_else(|| default_ns.map(ToString::to_string));
        out.push(PlanNode {
            node_id,
            parent_id: prev_parent,
            depth: usize::from(prev_parent.is_some()),
            physical_op: name.clone(),
            logical_op: "Aggregate Stage".into(),
            target_object: target,
            est_rows: act_rows.unwrap_or(0) as f64,
            est_cost_pct: 0.0,
            est_subtree_cost: time_ms.unwrap_or(1.0),
            act_rows,
            act_executions: None,
            exclusive_time_ms: time_ms,
            subtree_time_ms: time_ms,
            exclusive_cpu_ms: None,
            logical_reads: None,
            physical_reads: None,
            parallel: false,
            predicate: Some(compact_json(body, 160)),
            warnings: Vec::new(),
        });
        prev_parent = Some(node_id);
    }
}

fn walk_stage(
    stage: &Value,
    parent_id: Option<usize>,
    depth: usize,
    default_ns: Option<&str>,
    out: &mut Vec<PlanNode>,
) {
    let stage_name = stage
        .get("stage")
        .and_then(Value::as_str)
        .unwrap_or("UNKNOWN")
        .to_string();
    let index_name = stage.get("indexName").and_then(Value::as_str);
    let target = match (default_ns, index_name) {
        (Some(ns), Some(ix)) => Some(format!("{ns} [{ix}]")),
        (None, Some(ix)) => Some(ix.to_string()),
        (Some(ns), None) => Some(ns.to_string()),
        (None, None) => None,
    };

    let n_returned = stage.get("nReturned").and_then(Value::as_u64);
    let docs_exam = stage.get("docsExamined").and_then(Value::as_u64);
    let keys_exam = stage.get("keysExamined").and_then(Value::as_u64);
    let reads = match (docs_exam, keys_exam) {
        (None, None) => None,
        (d, k) => Some(d.unwrap_or(0).saturating_add(k.unwrap_or(0))),
    };
    let time_ms = stage.get("executionTimeMillisEstimate").and_then(Value::as_f64);
    let predicate = stage
        .get("filter")
        .or_else(|| stage.get("keyPattern"))
        .or_else(|| stage.get("sortPattern"))
        .map(|v| compact_json(v, 160));

    let mut warnings = Vec::new();
    if stage_name == "COLLSCAN" {
        warnings.push("Full collection scan (COLLSCAN)".into());
    } else if stage_name == "SORT" {
        warnings.push("In-memory blocking SORT without supporting index".into());
    }
    if stage.get("usedDisk").and_then(Value::as_bool) == Some(true) {
        warnings.push("Spilled sort/stage to disk (usedDisk=true)".into());
    }

    let node_id = out.len();
    out.push(PlanNode {
        node_id,
        parent_id,
        depth,
        physical_op: stage_name.clone(),
        logical_op: stage_logical_label(&stage_name).into(),
        target_object: target,
        est_rows: n_returned.or(docs_exam).unwrap_or(0) as f64,
        est_cost_pct: 0.0,
        est_subtree_cost: reads.map(|r| r as f64).or(time_ms).unwrap_or(1.0),
        act_rows: n_returned,
        act_executions: stage.get("works").and_then(Value::as_u64),
        exclusive_time_ms: time_ms,
        subtree_time_ms: time_ms,
        exclusive_cpu_ms: None,
        logical_reads: reads,
        physical_reads: docs_exam,
        parallel: false,
        predicate,
        warnings,
    });

    if let Some(child) = stage.get("inputStage") {
        walk_stage(child, Some(node_id), depth + 1, default_ns, out);
    }
    if let Some(children) = stage.get("inputStages").and_then(Value::as_array) {
        for child in children {
            walk_stage(child, Some(node_id), depth + 1, default_ns, out);
        }
    }
    if let Some(shards) = stage.get("shards").and_then(Value::as_array) {
        for sh in shards {
            if let Some(sh_exec) = sh.get("executionStages") {
                walk_stage(sh_exec, Some(node_id), depth + 1, default_ns, out);
            }
        }
    }
}

fn assign_cost_shares(nodes: &mut [PlanNode]) {
    let total: f64 = nodes.iter().map(|n| n.est_subtree_cost.max(0.0)).sum();
    let count = nodes.len().max(1) as f64;
    for node in nodes {
        node.est_cost_pct = if total > 0.0 {
            ((node.est_subtree_cost / total) * 100.0).clamp(0.0, 100.0)
        } else {
            100.0 / count
        };
    }
}

fn add_mongo_diagnostics(report: &mut ExecutionPlanReport, root: &Value) {
    let parsed_filter = root
        .get("queryPlanner")
        .and_then(|q| q.get("parsedQuery"))
        .and_then(Value::as_object);
    let coll_name = root
        .get("queryPlanner")
        .and_then(|q| q.get("namespace"))
        .and_then(Value::as_str)
        .and_then(|ns| ns.split_once('.').map(|(_, c)| c))
        .unwrap_or("collection");

    for node in &report.nodes {
        if node.physical_op == "COLLSCAN" {
            let cols: Vec<String> = parsed_filter
                .map(|m| m.keys().filter(|k| !k.starts_with('$')).cloned().collect())
                .unwrap_or_default();
            let spec = if cols.is_empty() {
                "{ \"<field>\": 1 }".to_string()
            } else {
                let fields: Vec<String> = cols.iter().map(|c| format!("\"{c}\": 1")).collect();
                format!("{{ {} }}", fields.join(", "))
            };
            report.missing_indexes.push(MissingIndexAdvice {
                table: coll_name.to_string(),
                impact_pct: node.est_cost_pct.max(50.0),
                equality_cols: cols,
                inequality_cols: Vec::new(),
                include_cols: Vec::new(),
                create_ddl: format!("db.{coll_name}.createIndex({spec})"),
            });
            report.diagnostics.push(PlanDiagnostic {
                rule_id: "ZBM001".into(),
                severity: PlanSeverity::Warning,
                node_id: Some(node.node_id),
                title: format!("Collection Scan (COLLSCAN) on {coll_name}"),
                detail: "MongoDB scanned every document in the collection without using an index."
                    .into(),
                fix_hint: format!("Consider creating an index: db.{coll_name}.createIndex({spec})"),
            });
        } else if node.physical_op == "SORT" {
            report.diagnostics.push(PlanDiagnostic {
                rule_id: "ZBM002".into(),
                severity: PlanSeverity::Warning,
                node_id: Some(node.node_id),
                title: "In-Memory Blocking SORT".into(),
                detail: "Sort was performed in memory instead of streaming from an index.".into(),
                fix_hint: "Align an index prefix with equality filters followed by sort keys.".into(),
            });
        }
    }
}

fn stage_logical_label(stage: &str) -> &'static str {
    match stage {
        "COLLSCAN" => "Collection Scan",
        "IXSCAN" => "Index Scan",
        "FETCH" => "Document Fetch",
        "PROJECTION_SIMPLE" | "PROJECTION_DEFAULT" | "PROJECTION_COVERED" => "Projection",
        "SORT" | "SORT_KEY_GENERATOR" => "Sort",
        "LIMIT" | "SKIP" => "Cursor Slice",
        _ => "Stage",
    }
}

fn compact_json(val: &Value, max_len: usize) -> String {
    let raw = val.to_string();
    if raw.len() <= max_len {
        raw
    } else {
        let mut s: String = raw.chars().take(max_len.saturating_sub(3)).collect();
        s.push_str("...");
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mongo_collscan_and_ixscan_execution_stats() {
        let raw_collscan = r#"{
            "queryPlanner": {
                "namespace": "erp.orders",
                "parsedQuery": { "status": { "$eq": "OPEN" } },
                "winningPlan": {
                    "stage": "COLLSCAN",
                    "filter": { "status": { "$eq": "OPEN" } },
                    "direction": "forward"
                }
            }
        }"#;
        let rep = parse_mongo_explain_json("db.orders.find({status:'OPEN'})", raw_collscan, PlanMode::Estimated)
            .expect("collscan");
        assert_eq!(rep.engine, "MongoDB");
        assert_eq!(rep.nodes[0].physical_op, "COLLSCAN");
        assert!(rep.diagnostics.iter().any(|d| d.rule_id == "ZBM001"));
        assert!(rep.missing_indexes[0].create_ddl.contains("db.orders.createIndex"));

        let raw_exec = r#"{
            "queryPlanner": { "namespace": "erp.orders", "winningPlan": { "stage": "FETCH" } },
            "executionStats": {
                "nReturned": 12,
                "executionTimeMillis": 4,
                "totalKeysExamined": 12,
                "totalDocsExamined": 12,
                "executionStages": {
                    "stage": "FETCH",
                    "nReturned": 12,
                    "docsExamined": 12,
                    "executionTimeMillisEstimate": 3,
                    "inputStage": {
                        "stage": "IXSCAN",
                        "indexName": "idx_status",
                        "nReturned": 12,
                        "keysExamined": 12,
                        "keyPattern": { "status": 1 }
                    }
                }
            }
        }"#;
        let act = parse_mongo_explain_json("db.orders.find({status:'OPEN'})", raw_exec, PlanMode::Actual)
            .expect("actual");
        assert_eq!(act.nodes.len(), 2);
        assert_eq!(act.nodes[1].physical_op, "IXSCAN");
        assert_eq!(act.summary.total_elapsed_ms, Some(4.0));
        assert_eq!(act.summary.total_logical_reads, Some(24));
    }

    #[test]
    fn parses_mongo_aggregate_stages() {
        let agg = r#"{
            "stages": [
                {
                    "$cursor": {
                        "queryPlanner": {
                            "namespace": "erp.invoices",
                            "winningPlan": { "stage": "COLLSCAN" }
                        }
                    }
                },
                { "$group": { "_id": "$branch", "total": { "$sum": "$amount" } }, "nReturned": 5 }
            ]
        }"#;
        let rep = parse_mongo_explain_json("db.invoices.aggregate([...])", agg, PlanMode::Actual)
            .expect("agg");
        assert_eq!(rep.nodes.len(), 2);
        assert_eq!(rep.nodes[0].physical_op, "COLLSCAN");
        assert_eq!(rep.nodes[1].physical_op, "$group");
        assert_eq!(rep.nodes[1].act_rows, Some(5));
    }
}
