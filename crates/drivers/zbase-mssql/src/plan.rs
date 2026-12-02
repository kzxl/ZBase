use crate::decode::{map_ms_err, ColumnarResultBuilder};
use crate::session::MssqlSession;
use futures_util::stream::TryStreamExt;
use mssql_rs::{Client, QueryItem};
use std::time::Instant;
use zbase_core::{DbError, EnvGuard, MessageSeverity, QueryMessage, QueryOutput, ResultSet};
use zbase_dialect::{split_batches, SqlDialectKind};

/// Captures MSSQL Estimated (`SET SHOWPLAN_XML`) or Actual (`SET STATISTICS XML`) plan.
pub(crate) fn run_explain_plan(
    session: &MssqlSession,
    sql: &str,
    actual: bool,
) -> Result<(QueryOutput, String), DbError> {
    let batches = split_batches(sql, SqlDialectKind::TSql);
    if batches.is_empty() {
        return Err(DbError::InvalidArgument(
            "no executable T-SQL batches".into(),
        ));
    }

    if actual {
        EnvGuard::check_sql(session.profile.env, session.profile.read_only, sql)?;
    }

    let on_stmt = if actual {
        "SET STATISTICS XML ON;"
    } else {
        "SET SHOWPLAN_XML ON;"
    };
    let off_stmt = if actual {
        "SET STATISTICS XML OFF;"
    } else {
        "SET SHOWPLAN_XML OFF;"
    };

    let started = Instant::now();
    let max_rows = session.max_rows;
    let mut client = session.client.lock().unwrap_or_else(|e| e.into_inner());

    session.rt.block_on(async move {
        let mut output = QueryOutput::default();
        let mut plan_xml = String::new();

        collect_batch(&mut client, on_stmt, 1).await?;

        let exec_res = run_plan_batches(&mut client, &batches, max_rows, &mut output, &mut plan_xml).await;
        // Always turn off SHOWPLAN/STATISTICS XML so the session stays clean for subsequent queries.
        let _ = collect_batch(&mut client, off_stmt, 1).await;

        exec_res?;
        if plan_xml.is_empty() {
            return Err(DbError::Query(
                "MSSQL returned no Showplan XML payload (verify SHOWPLAN permissions or non-trivial query)".into(),
            ));
        }

        if !actual && output.messages.is_empty() {
            output.messages.push(QueryMessage {
                severity: MessageSeverity::Info,
                line: None,
                text: "Estimated execution plan generated without executing query.".into(),
            });
        }
        output.elapsed_ms = started.elapsed().as_millis() as u64;
        Ok((output, plan_xml))
    })
}

async fn run_plan_batches(
    client: &mut Client,
    batches: &[String],
    max_rows: usize,
    output: &mut QueryOutput,
    plan_xml: &mut String,
) -> Result<(), DbError> {
    for batch in batches {
        let sets = collect_batch(client, batch, max_rows).await?;
        for (rs, truncated) in sets {
            if let Some(xml) = extract_showplan_xml(&rs) {
                if plan_xml.is_empty() || xml.contains("<RelOp") {
                    *plan_xml = xml;
                }
                continue;
            }
            let count = rs.row_count();
            output.result_sets.push(rs);
            output.messages.push(QueryMessage {
                severity: MessageSeverity::Info,
                line: None,
                text: format!("{count} row(s) returned."),
            });
            if truncated {
                output.messages.push(QueryMessage {
                    severity: MessageSeverity::Warning,
                    line: None,
                    text: format!("Result set truncated at {max_rows} row(s) to protect memory."),
                });
            }
        }
    }
    Ok(())
}

async fn collect_batch(
    client: &mut Client,
    sql: &str,
    max_rows: usize,
) -> Result<Vec<(ResultSet, bool)>, DbError> {
    let mut stream = client.simple_query_compat(sql);
    let mut builders: Vec<(ColumnarResultBuilder, bool)> = Vec::new();

    while let Some(item) = stream.try_next().await.map_err(map_ms_err)? {
        match item {
            QueryItem::Metadata(meta) => {
                builders.push((ColumnarResultBuilder::new(meta.columns()), false));
            }
            QueryItem::Row(row) => {
                if builders.is_empty() {
                    builders.push((ColumnarResultBuilder::new(row.columns()), false));
                }
                if let Some((builder, truncated)) = builders.last_mut() {
                    if max_rows > 0 && builder.row_count() >= max_rows {
                        *truncated = true;
                    } else {
                        builder.push_row(&row);
                    }
                }
            }
        }
    }

    Ok(builders
        .into_iter()
        .map(|(b, truncated)| (b.finish(), truncated))
        .collect())
}

fn extract_showplan_xml(rs: &ResultSet) -> Option<String> {
    if rs.column_count() != 1 || rs.row_count() == 0 {
        return None;
    }
    let cell = rs.format_cell(0, 0);
    if cell.trim_start().starts_with("<ShowPlanXML") {
        Some(cell.into_owned())
    } else {
        None
    }
}
