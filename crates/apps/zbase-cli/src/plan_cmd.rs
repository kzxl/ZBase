use zbase_core::{DbError, DbSession};
use zbase_plan::{
    parse_mongo_explain_json, parse_mssql_showplan, parse_mysql_explain_json,
    parse_postgres_explain_json, parse_sqlite_eqp_raw, ExecutionPlanReport, PlanMode, PlanSeverity,
};

pub(crate) fn run_and_print_plan(
    session: &dyn DbSession,
    sql: &str,
    actual: bool,
) -> Result<(), DbError> {
    let (output, raw_plan) = session.explain_plan(sql, actual)?;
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
        if trimmed.contains("\"query_block\"") {
            parse_mysql_explain_json(sql, &raw_plan, mode)?
        } else {
            parse_mongo_explain_json(sql, &raw_plan, mode)?
        }
    } else {
        let elapsed = (actual && output.elapsed_ms > 0).then_some(output.elapsed_ms);
        parse_sqlite_eqp_raw(sql, &raw_plan, elapsed, mode)?
    };
    print!("{}", format_plan_report(&report));
    Ok(())
}

pub(crate) fn format_plan_report(report: &ExecutionPlanReport) -> String {
    let mut out = String::new();
    let mode_label = match report.mode {
        PlanMode::Estimated => "Estimated",
        PlanMode::Actual => "Actual",
    };
    out.push_str(&format!(
        "Execution Plan ({} · {})\nSummary: est_cost={:.4}",
        report.engine, mode_label, report.summary.total_est_cost
    ));
    if let Some(ms) = report.summary.total_elapsed_ms {
        out.push_str(&format!(", elapsed={ms:.2} ms"));
    }
    if let Some(reads) = report.summary.total_logical_reads {
        out.push_str(&format!(", reads={reads}"));
    }
    if let Some(ref b) = report.summary.bottleneck_op {
        out.push_str(&format!(", bottleneck={b}"));
    }
    out.push('\n');

    out.push_str("Operators:\n");
    for node in &report.nodes {
        let indent = "  ".repeat(node.depth);
        let obj = node.target_object.as_deref().unwrap_or("");
        let obj_part = if obj.is_empty() {
            String::new()
        } else {
            format!(" [{obj}]")
        };
        let act_part = node
            .act_rows
            .map(|r| format!(" act_rows={r}"))
            .unwrap_or_default();
        out.push_str(&format!(
            "  {indent}- {}{} (cost={:.1}%, est_rows={:.1}{})\n",
            node.physical_op, obj_part, node.est_cost_pct, node.est_rows, act_part
        ));
    }

    if !report.diagnostics.is_empty() {
        out.push_str("Diagnostics:\n");
        for d in &report.diagnostics {
            let sev = match d.severity {
                PlanSeverity::Critical => "CRITICAL",
                PlanSeverity::Warning => "WARNING",
                PlanSeverity::Info => "INFO",
            };
            out.push_str(&format!("  [{sev}] {} ({}): {}\n", d.title, d.rule_id, d.detail));
        }
    }

    if !report.missing_indexes.is_empty() {
        out.push_str("Missing Indexes:\n");
        for ix in &report.missing_indexes {
            out.push_str(&format!("  -- impact {:.1}% on {}\n  {}\n", ix.impact_pct, ix.table, ix.create_ddl));
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbase_core::{ConnectionProfile, DbDriver};
    use zbase_sqlite::SqliteDriver;

    #[test]
    fn analyzes_and_formats_sqlite_execution_plan() {
        let session = SqliteDriver
            .connect(&ConnectionProfile::sqlite_memory("plan_cli"))
            .expect("connect");
        session
            .execute("CREATE TABLE Users (Id INTEGER PRIMARY KEY, Name TEXT); INSERT INTO Users VALUES (1, 'Ada');")
            .expect("seed");
        run_and_print_plan(session.as_ref(), "SELECT Name FROM Users", false).expect("plan");
        let (out, raw) = session
            .explain_plan("SELECT Name FROM Users", true)
            .expect("explain");
        let rep = parse_sqlite_eqp_raw(
            "SELECT Name FROM Users",
            &raw,
            Some(out.elapsed_ms),
            PlanMode::Actual,
        )
        .expect("parse");
        let text = format_plan_report(&rep);
        assert!(text.contains("Execution Plan"));
        assert!(text.contains("Operators:"));
    }
}
