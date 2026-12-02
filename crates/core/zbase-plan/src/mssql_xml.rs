use roxmltree::{Document, Node};
use zbase_core::DbError;

use crate::diagnostics::run_diagnostics;
use crate::model::{ExecutionPlanReport, PlanMode, PlanNode, PlanSummary};
use crate::mssql_sections::{
    attr_f64, attr_u32, attr_u64, attr_usize, direct_child, find_first_descendant,
    parse_missing_indexes, parse_parameter_list, parse_wait_stats,
};

/// Parses MSSQL `<ShowPlanXML>` into a normalized execution plan report with exclusive metrics.
pub fn parse_mssql_showplan(xml: &str, mode: PlanMode) -> Result<ExecutionPlanReport, DbError> {
    let trimmed = xml.trim();
    if trimmed.is_empty() {
        return Err(DbError::Query("empty MSSQL Showplan XML payload".into()));
    }
    let doc = Document::parse(trimmed)
        .map_err(|e| DbError::Query(format!("invalid Showplan XML: {e}")))?;

    let stmt = find_first_descendant(doc.root(), "StmtSimple")
        .or_else(|| find_first_descendant(doc.root(), "StmtCond"));
    let stmt_text = stmt
        .and_then(|s| s.attribute("StatementText"))
        .unwrap_or("")
        .to_string();
    let total_cost = stmt
        .and_then(|s| attr_f64(s, "StatementSubTreeCost"))
        .unwrap_or(0.0);

    let query_plan = stmt.and_then(|s| find_first_descendant(s, "QueryPlan"));
    let non_trivial_reason = stmt.and_then(|s| s.attribute("StatementOptmEarlyAbortReason"))
        .or_else(|| stmt.and_then(|s| s.attribute("StatementOptmLevel")))
        .map(ToOwned::to_owned);

    let mut summary = PlanSummary {
        total_est_cost: total_cost,
        degree_of_parallelism: query_plan.and_then(|q| attr_u32(q, "DegreeOfParallelism")),
        non_trivial_reason,
        ..Default::default()
    };

    if let Some(mem) = query_plan.and_then(|q| find_first_descendant(q, "MemoryGrantInfo")) {
        summary.memory_grant_kb = attr_u64(mem, "GrantedMemory")
            .or_else(|| attr_u64(mem, "RequestedMemory"));
        summary.used_memory_kb = attr_u64(mem, "MaxUsedMemory");
    }
    if let Some(qt) = query_plan.and_then(|q| find_first_descendant(q, "QueryTimeStats")) {
        summary.total_elapsed_ms = attr_f64(qt, "ElapsedTime");
        summary.total_cpu_ms = attr_f64(qt, "CpuTime");
    }

    let mut nodes = Vec::new();
    let mut seq_id = 0usize;
    if let Some(qp) = query_plan {
        if let Some(root_rel) = direct_child(qp, "RelOp") {
            walk_relop(root_rel, None, 0, total_cost, &mut seq_id, &mut nodes);
        }
    }

    compute_exclusive_timings(&mut nodes, &mut summary);

    let missing_indexes = query_plan
        .map(parse_missing_indexes)
        .unwrap_or_default();
    let wait_stats = query_plan
        .map(parse_wait_stats)
        .unwrap_or_default();
    let parameter_diffs = query_plan
        .map(parse_parameter_list)
        .unwrap_or_default();

    let detected_mode = if nodes.iter().any(|n| n.act_rows.is_some()) {
        PlanMode::Actual
    } else {
        mode
    };

    let mut report = ExecutionPlanReport {
        engine: "MSSQL".into(),
        mode: detected_mode,
        statement_text: stmt_text,
        nodes,
        missing_indexes,
        diagnostics: Vec::new(),
        wait_stats,
        parameter_diffs,
        summary,
        raw_plan: trimmed.to_string(),
    };
    run_diagnostics(&mut report);
    Ok(report)
}

fn walk_relop(
    rel: Node<'_, '_>,
    parent_id: Option<usize>,
    depth: usize,
    root_cost: f64,
    seq_id: &mut usize,
    out: &mut Vec<PlanNode>,
) {
    let node_id = attr_usize(rel, "NodeId").unwrap_or_else(|| {
        let id = *seq_id;
        *seq_id += 1;
        id
    });
    let idx = out.len();

    let physical_op = rel.attribute("PhysicalOp").unwrap_or("RelOp").to_string();
    let logical_op = rel
        .attribute("LogicalOp")
        .unwrap_or(&physical_op)
        .to_string();
    let est_rows = attr_f64(rel, "EstimateRows").unwrap_or(0.0);
    let est_subtree = attr_f64(rel, "EstimatedTotalSubtreeCost").unwrap_or(0.0);
    let est_io = attr_f64(rel, "EstimateIO").unwrap_or(0.0);
    let est_cpu = attr_f64(rel, "EstimateCPU").unwrap_or(0.0);
    let est_self_cost = est_io + est_cpu;
    let est_cost_pct = if root_cost > 0.0 {
        ((est_self_cost / root_cost) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    let (act_rows, act_execs, subtree_time_ms, subtree_cpu_ms, logical_reads, physical_reads) =
        parse_runtime_counters(rel);
    let target_object = extract_target_object(rel);
    let predicate = extract_predicate(rel);
    let warnings = extract_warnings(rel);
    let parallel = attr_u32(rel, "Parallel").unwrap_or(0) > 0;

    out.push(PlanNode {
        node_id,
        parent_id,
        depth,
        physical_op,
        logical_op,
        target_object,
        est_rows,
        est_cost_pct,
        est_subtree_cost: est_subtree,
        act_rows,
        act_executions: act_execs,
        exclusive_time_ms: None,
        subtree_time_ms,
        exclusive_cpu_ms: subtree_cpu_ms,
        logical_reads,
        physical_reads,
        parallel,
        predicate,
        warnings,
    });

    // Recurse direct operator children inside immediate implementation wrapper (e.g. NestedLoops/Hash/IndexScan).
    for child in rel.children().filter(|c| c.is_element()) {
        if child.has_tag_name("RunTimeInformation")
            || child.has_tag_name("Warnings")
            || child.has_tag_name("OutputList")
        {
            continue;
        }
        for sub_rel in child.children().filter(|c| c.is_element() && c.has_tag_name("RelOp")) {
            walk_relop(sub_rel, Some(node_id), depth + 1, root_cost, seq_id, out);
        }
        // Handle RelOp directly nested under another RelOp if encountered.
        if child.has_tag_name("RelOp") {
            walk_relop(child, Some(node_id), depth + 1, root_cost, seq_id, out);
        }
    }

    // Reconcile missing self-cost if EstimateIO+EstimateCPU was omitted on older schemas.
    if est_self_cost == 0.0 && root_cost > 0.0 && est_subtree > 0.0 {
        let children_subtree: f64 = out[idx + 1..]
            .iter()
            .filter(|n| n.parent_id == Some(node_id))
            .map(|n| n.est_subtree_cost)
            .sum();
        let diff = (est_subtree - children_subtree).max(0.0);
        out[idx].est_cost_pct = ((diff / root_cost) * 100.0).clamp(0.0, 100.0);
    }
}

fn compute_exclusive_timings(nodes: &mut [PlanNode], summary: &mut PlanSummary) {
    let mut total_reads: u64 = 0;
    let mut any_reads = false;
    let mut sum_excl_cpu = 0.0_f64;
    let mut any_cpu = false;

    for i in 0..nodes.len() {
        if let Some(r) = nodes[i].logical_reads {
            total_reads = total_reads.saturating_add(r);
            any_reads = true;
        }
        let my_id = nodes[i].node_id;
        let child_time: f64 = nodes
            .iter()
            .filter(|c| c.parent_id == Some(my_id))
            .filter_map(|c| c.subtree_time_ms)
            .sum();
        let child_cpu: f64 = nodes
            .iter()
            .filter(|c| c.parent_id == Some(my_id))
            .filter_map(|c| c.exclusive_cpu_ms) // stored raw subtree CPU during walk
            .sum();

        if let Some(sub_t) = nodes[i].subtree_time_ms {
            nodes[i].exclusive_time_ms = Some((sub_t - child_time).max(0.0));
        }
        if let Some(sub_c) = nodes[i].exclusive_cpu_ms {
            let excl_c = (sub_c - child_cpu).max(0.0);
            nodes[i].exclusive_cpu_ms = Some(excl_c);
            sum_excl_cpu += excl_c;
            any_cpu = true;
        }
    }

    if any_reads {
        summary.total_logical_reads = Some(total_reads);
    }
    if summary.total_elapsed_ms.is_none() {
        summary.total_elapsed_ms = nodes.first().and_then(|n| n.subtree_time_ms);
    }
    if summary.total_cpu_ms.is_none() && any_cpu {
        summary.total_cpu_ms = Some(sum_excl_cpu);
    }
}

#[allow(clippy::type_complexity)]
fn parse_runtime_counters(
    rel: Node<'_, '_>,
) -> (Option<u64>, Option<u64>, Option<f64>, Option<f64>, Option<u64>, Option<u64>) {
    let Some(rti) = direct_child(rel, "RunTimeInformation") else {
        return (None, None, None, None, None, None);
    };
    let threads: Vec<_> = rti
        .children()
        .filter(|c| c.is_element() && c.has_tag_name("RunTimeCountersPerThread"))
        .collect();
    if threads.is_empty() {
        return (None, None, None, None, None, None);
    }

    let mut rows = 0u64;
    let mut execs = 0u64;
    let mut max_elapsed = 0.0_f64;
    let mut sum_cpu = 0.0_f64;
    let mut logical_reads = 0u64;
    let mut physical_reads = 0u64;
    let mut any_reads = false;
    let mut any_time = false;

    for t in threads {
        rows = rows.saturating_add(attr_u64(t, "ActualRows").unwrap_or(0));
        execs = execs.saturating_add(attr_u64(t, "ActualExecutions").unwrap_or(0));
        if let Some(ms) = attr_f64(t, "ActualElapsedms") {
            max_elapsed = max_elapsed.max(ms);
            any_time = true;
        }
        if let Some(cpu) = attr_f64(t, "ActualCPUms") {
            sum_cpu += cpu;
        }
        if let Some(lr) = attr_u64(t, "ActualLogicalReads") {
            logical_reads = logical_reads.saturating_add(lr);
            any_reads = true;
        }
        physical_reads = physical_reads.saturating_add(attr_u64(t, "ActualPhysicalReads").unwrap_or(0));
    }

    (
        Some(rows),
        Some(execs),
        any_time.then_some(max_elapsed),
        any_time.then_some(sum_cpu),
        any_reads.then_some(logical_reads),
        any_reads.then_some(physical_reads),
    )
}

fn extract_target_object(rel: Node<'_, '_>) -> Option<String> {
    let obj = rel
        .descendants()
        .find(|d| d.is_element() && d.has_tag_name("Object") && !in_sub_relop(d, rel))?;
    let schema = obj.attribute("Schema").unwrap_or("");
    let table = obj.attribute("Table").unwrap_or("");
    let index = obj.attribute("Index").unwrap_or("");
    let mut out = match (clean_bracket(schema), clean_bracket(table)) {
        ("", t) => t.to_string(),
        (s, t) => format!("{s}.{t}"),
    };
    if !index.is_empty() {
        out.push('.');
        out.push_str(clean_bracket(index));
    }
    (!out.is_empty()).then_some(out)
}

fn clean_bracket(s: &str) -> &str {
    s.trim_matches(['[', ']'])
}

fn extract_predicate(rel: Node<'_, '_>) -> Option<String> {
    let scalar = rel.descendants().find(|d| {
        d.is_element()
            && d.has_tag_name("ScalarOperator")
            && !in_sub_relop(d, rel)
            && d.parent()
                .is_some_and(|p| p.has_tag_name("Predicate") || p.has_tag_name("SeekPredicateNew"))
    });
    scalar
        .and_then(|s| s.attribute("ScalarString"))
        .map(ToOwned::to_owned)
        .or_else(|| {
            rel.descendants()
                .filter(|d| !in_sub_relop(d, rel))
                .find_map(|d| d.attribute("ScalarString"))
                .filter(|s| s.contains("CONVERT_IMPLICIT"))
                .map(ToOwned::to_owned)
        })
}

fn extract_warnings(rel: Node<'_, '_>) -> Vec<String> {
    let Some(w) = direct_child(rel, "Warnings") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for attr in w.attributes() {
        if attr.value().eq_ignore_ascii_case("true") || attr.value() == "1" {
            out.push(attr.name().to_string());
        }
    }
    for child in w.children().filter(|c| c.is_element()) {
        let mut msg = child.tag_name().name().to_string();
        if let Some(level) = child.attribute("SpillLevel") {
            msg.push_str(&format!(" (level {level})"));
        }
        if let Some(issue) = child.attribute("PlanAffectingConvert") {
            msg.push_str(&format!(": {issue}"));
        }
        if let Some(expr) = child.attribute("Expression") {
            msg.push_str(&format!(": {expr}"));
        }
        out.push(msg);
    }
    out
}

fn in_sub_relop(node: &Node<'_, '_>, owner_rel: Node<'_, '_>) -> bool {
    let mut cur = node.parent();
    while let Some(p) = cur {
        if p.id() == owner_rel.id() {
            return false;
        }
        if p.has_tag_name("RelOp") {
            return true;
        }
        cur = p.parent();
    }
    false
}
