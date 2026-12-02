use crate::model::{ExecutionPlanReport, PlanDiagnostic, PlanNode, PlanSeverity};

/// Runs DBA diagnostic rules ZBP001-ZBP010 against a parsed execution plan.
pub fn run_diagnostics(report: &mut ExecutionPlanReport) {
    let mut findings = Vec::new();
    for node in &report.nodes {
        check_node_rules(node, &mut findings);
    }
    check_report_rules(report, &mut findings);

    findings.sort_by(|a, b| {
        a.severity
            .rank()
            .cmp(&b.severity.rank())
            .then_with(|| a.rule_id.cmp(&b.rule_id))
            .then_with(|| a.node_id.cmp(&b.node_id))
    });
    report.diagnostics = findings;
    update_bottleneck(report);
}

fn check_node_rules(node: &PlanNode, out: &mut Vec<PlanDiagnostic>) {
    let op_lower = node.physical_op.to_ascii_lowercase();
    let target = node.target_object.as_deref().unwrap_or("(object)");

    // ZBP001: Key Lookup / RID Lookup
    if op_lower.contains("key lookup") || op_lower.contains("rid lookup") {
        let high = node.est_cost_pct >= 20.0
            || node.est_rows >= 500.0
            || node.act_executions.unwrap_or(0) >= 100;
        out.push(PlanDiagnostic {
            rule_id: "ZBP001".into(),
            severity: if high {
                PlanSeverity::Critical
            } else {
                PlanSeverity::Warning
            },
            node_id: Some(node.node_id),
            title: format!("Bookmark Lookup on {target}"),
            detail: format!(
                "{} costs {:.1}% (est {:.0} rows, execs {})",
                node.physical_op,
                node.est_cost_pct,
                node.est_rows,
                node.act_executions.unwrap_or(1)
            ),
            fix_hint: "Add selected columns via INCLUDE(...) on the seeking nonclustered index."
                .into(),
        });
    }

    // ZBP002: Full Table / Clustered Index Scan
    let is_scan = op_lower.contains("table scan")
        || op_lower.contains("clustered index scan")
        || op_lower.contains("seq scan")
        || op_lower.starts_with("scan");
    if is_scan && (node.est_cost_pct >= 15.0 || node.est_rows >= 100.0 || op_lower.starts_with("scan"))
    {
        out.push(PlanDiagnostic {
            rule_id: "ZBP002".into(),
            severity: if node.est_cost_pct >= 40.0 || node.logical_reads.unwrap_or(0) >= 5_000 {
                PlanSeverity::Critical
            } else {
                PlanSeverity::Warning
            },
            node_id: Some(node.node_id),
            title: format!("Full Scan on {target}"),
            detail: format!(
                "{} at {:.1}% cost (est {:.0} rows{})",
                node.physical_op,
                node.est_cost_pct,
                node.est_rows,
                node.act_rows
                    .map(|r| format!(", act {r}"))
                    .unwrap_or_default()
            ),
            fix_hint: "Ensure selective SARGable WHERE/JOIN predicates have a supporting index."
                .into(),
        });
    }

    // ZBP003: Implicit Conversion
    let pred_upper = node
        .predicate
        .as_deref()
        .unwrap_or("")
        .to_ascii_uppercase();
    let has_implicit_warn = node
        .warnings
        .iter()
        .any(|w| w.to_ascii_lowercase().contains("convert"));
    if pred_upper.contains("CONVERT_IMPLICIT") || has_implicit_warn {
        out.push(PlanDiagnostic {
            rule_id: "ZBP003".into(),
            severity: PlanSeverity::Critical,
            node_id: Some(node.node_id),
            title: format!("Implicit Type Conversion on {target}"),
            detail: "CONVERT_IMPLICIT in predicate prevents index seek and causes scan."
                .into(),
            fix_hint: "Match parameter/literal data types (e.g. VARCHAR vs NVARCHAR) to column type."
                .into(),
        });
    }

    // ZBP004: Cardinality Estimation Mismatch
    if let Some(factor) = ExecutionPlanReport::row_mismatch_factor(node) {
        let scale = node.act_rows.unwrap_or(0).max(node.est_rows as u64);
        if factor >= 10.0 && scale >= 50 {
            out.push(PlanDiagnostic {
                rule_id: "ZBP004".into(),
                severity: if factor >= 100.0 {
                    PlanSeverity::Critical
                } else {
                    PlanSeverity::Warning
                },
                node_id: Some(node.node_id),
                title: format!("Cardinality Mismatch ({factor:.0}x) on {}", node.physical_op),
                detail: format!(
                    "Estimated {:.0} rows vs Actual {} rows",
                    node.est_rows,
                    node.act_rows.unwrap_or(0)
                ),
                fix_hint: "Run UPDATE STATISTICS WITH FULLSCAN or inspect parameter sniffing / UDFs."
                    .into(),
            });
        }
    }

    // ZBP005: TempDB Spill / Operator Warnings
    let spill_warn = node.warnings.iter().find(|w| {
        let wl = w.to_ascii_lowercase();
        wl.contains("spill") || wl.contains("excessivegrant") || wl.contains("hash")
    });
    if let Some(warn) = spill_warn {
        out.push(PlanDiagnostic {
            rule_id: "ZBP005".into(),
            severity: PlanSeverity::Critical,
            node_id: Some(node.node_id),
            title: format!("TempDB Spill / Grant Warning at {}", node.physical_op),
            detail: warn.clone(),
            fix_hint: "Update statistics to fix row estimates and reduce Sort/Hash memory footprint."
                .into(),
        });
    }

    // ZBP007: Expensive Sort / Hash Match
    if (op_lower.contains("sort") || op_lower.contains("hash match")) && node.est_cost_pct >= 20.0
    {
        out.push(PlanDiagnostic {
            rule_id: "ZBP007".into(),
            severity: PlanSeverity::Warning,
            node_id: Some(node.node_id),
            title: format!("Expensive {} ({:.1}%)", node.physical_op, node.est_cost_pct),
            detail: format!(
                "{} consumes significant cost (est {:.0} rows)",
                node.physical_op, node.est_rows
            ),
            fix_hint: "Pre-order keys in an index or narrow projected columns before Sort/Hash."
                .into(),
        });
    }

    // ZBP008: Heavy Logical Reads
    if let Some(reads) = node.logical_reads {
        if reads >= 5_000 {
            out.push(PlanDiagnostic {
                rule_id: "ZBP008".into(),
                severity: if reads >= 50_000 {
                    PlanSeverity::Critical
                } else {
                    PlanSeverity::Warning
                },
                node_id: Some(node.node_id),
                title: format!("High Logical Reads ({reads}) on {target}"),
                detail: format!("{} performed {reads} logical page reads.", node.physical_op),
                fix_hint: "Create a narrower covering index or add selective filter predicates."
                    .into(),
            });
        }
    }

    // ZBP010: Temp B-Tree / Missing Stats / No Join Predicate
    let misc_warn = node.warnings.iter().find(|w| {
        let wl = w.to_ascii_lowercase();
        wl.contains("nojoinpredicate")
            || wl.contains("nostatistics")
            || wl.contains("temp b-tree")
    });
    if let Some(warn) = misc_warn {
        out.push(PlanDiagnostic {
            rule_id: "ZBP010".into(),
            severity: PlanSeverity::Warning,
            node_id: Some(node.node_id),
            title: format!("Optimizer / Temp Warning on {}", node.physical_op),
            detail: warn.clone(),
            fix_hint: "Verify JOIN ON clauses, statistics freshness, or ORDER/GROUP BY indexes."
                .into(),
        });
    }
}

fn check_report_rules(report: &ExecutionPlanReport, out: &mut Vec<PlanDiagnostic>) {
    // ZBP006: Optimizer Missing Index Suggestions
    if let Some(top) = report.missing_indexes.first() {
        out.push(PlanDiagnostic {
            rule_id: "ZBP006".into(),
            severity: if top.impact_pct >= 50.0 {
                PlanSeverity::Critical
            } else {
                PlanSeverity::Warning
            },
            node_id: None,
            title: format!(
                "{} Missing Index Recommendation(s) (top {:.1}%)",
                report.missing_indexes.len(),
                top.impact_pct
            ),
            detail: format!("Top target: {}", top.table),
            fix_hint: "Review equality/inequality/include columns before applying CREATE INDEX DDL."
                .into(),
        });
    }

    // ZBP005 (statement level): Over-allocated memory grant
    if let (Some(grant), Some(used)) = (report.summary.memory_grant_kb, report.summary.used_memory_kb)
    {
        if grant >= 65_536 && used.saturating_mul(4) < grant {
            out.push(PlanDiagnostic {
                rule_id: "ZBP005".into(),
                severity: PlanSeverity::Warning,
                node_id: None,
                title: format!("Excessive Memory Grant ({grant} KB granted, {used} KB used)"),
                detail: "Large unused memory grant can throttle concurrent queries (RESOURCE_SEMAPHORE)."
                    .into(),
                fix_hint: "Refresh statistics or reduce oversized VARCHAR(MAX) projections.".into(),
            });
        }
    }

    // ZBP009: Parameter Sniffing (compiled != runtime value)
    for p in &report.parameter_diffs {
        if let (Some(comp), Some(run)) = (&p.compiled_value, &p.runtime_value) {
            if comp != run {
                out.push(PlanDiagnostic {
                    rule_id: "ZBP009".into(),
                    severity: PlanSeverity::Warning,
                    node_id: None,
                    title: format!("Parameter Sniffing Candidate ({})", p.name),
                    detail: format!("Compiled for {comp} but executed with {run}."),
                    fix_hint: "Consider OPTION (RECOMPILE) for skewed parameters or OPTIMIZE FOR UNKNOWN."
                        .into(),
                });
            }
        }
    }
}

fn update_bottleneck(report: &mut ExecutionPlanReport) {
    let best = report.nodes.iter().max_by(|a, b| {
        let ta = a.exclusive_time_ms.unwrap_or(-1.0);
        let tb = b.exclusive_time_ms.unwrap_or(-1.0);
        ta.partial_cmp(&tb)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                a.est_cost_pct
                    .partial_cmp(&b.est_cost_pct)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });
    if let Some(node) = best {
        report.summary.bottleneck_node_id = Some(node.node_id);
        report.summary.bottleneck_op = Some(node.physical_op.clone());
    }
}
