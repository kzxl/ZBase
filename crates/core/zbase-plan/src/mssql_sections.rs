use roxmltree::Node;

use crate::model::{MissingIndexAdvice, ParameterDiff, WaitStatEntry};

pub(crate) fn parse_missing_indexes(qp: Node<'_, '_>) -> Vec<MissingIndexAdvice> {
    let Some(groups) = direct_child(qp, "MissingIndexGroups") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for grp in groups.children().filter(|c| c.has_tag_name("MissingIndexGroup")) {
        let impact = attr_f64(grp, "Impact").unwrap_or(0.0);
        for mi in grp.children().filter(|c| c.has_tag_name("MissingIndex")) {
            let db = mi.attribute("Database").unwrap_or("").trim_matches(['[', ']']);
            let schema = mi.attribute("Schema").unwrap_or("dbo").trim_matches(['[', ']']);
            let table = mi.attribute("Table").unwrap_or("").trim_matches(['[', ']']);
            if table.is_empty() {
                continue;
            }
            let full_table = if db.is_empty() {
                format!("[{schema}].[{table}]")
            } else {
                format!("[{db}].[{schema}].[{table}]")
            };
            let mut eq = Vec::new();
            let mut ineq = Vec::new();
            let mut inc = Vec::new();
            for cg in mi.children().filter(|c| c.has_tag_name("ColumnGroup")) {
                let usage = cg.attribute("Usage").unwrap_or("");
                let cols: Vec<String> = cg
                    .children()
                    .filter(|c| c.has_tag_name("Column"))
                    .filter_map(|c| c.attribute("Name"))
                    .map(|n| n.trim_matches(['[', ']']).to_string())
                    .collect();
                match usage {
                    "EQUALITY" => eq.extend(cols),
                    "INEQUALITY" => ineq.extend(cols),
                    "INCLUDE" => inc.extend(cols),
                    _ => {}
                }
            }
            let key_cols: Vec<String> = eq
                .iter()
                .chain(ineq.iter())
                .map(|c| format!("[{c}]"))
                .collect();
            if key_cols.is_empty() {
                continue;
            }
            let idx_name = format!(
                "IX_{table}_{}",
                eq.first()
                    .or_else(|| ineq.first())
                    .map(|s| s.as_str())
                    .unwrap_or("Auto")
            );
            let include_clause = if inc.is_empty() {
                String::new()
            } else {
                let list = inc
                    .iter()
                    .map(|c| format!("[{c}]"))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("\nINCLUDE ({list})")
            };
            let ddl = format!(
                "CREATE NONCLUSTERED INDEX [{idx_name}]\nON {full_table} ({}){include_clause};",
                key_cols.join(", ")
            );
            out.push(MissingIndexAdvice {
                table: full_table,
                impact_pct: impact,
                equality_cols: eq,
                inequality_cols: ineq,
                include_cols: inc,
                create_ddl: ddl,
            });
        }
    }
    out
}

pub(crate) fn parse_wait_stats(qp: Node<'_, '_>) -> Vec<WaitStatEntry> {
    let Some(ws) = direct_child(qp, "WaitStats") else {
        return Vec::new();
    };
    ws.children()
        .filter(|c| c.has_tag_name("Wait"))
        .filter_map(|w| {
            let wait_type = w.attribute("WaitType")?.to_string();
            Some(WaitStatEntry {
                wait_type,
                wait_time_ms: attr_u64(w, "WaitTimeMs").unwrap_or(0),
                wait_count: attr_u64(w, "WaitCount").unwrap_or(0),
            })
        })
        .collect()
}

pub(crate) fn parse_parameter_list(qp: Node<'_, '_>) -> Vec<ParameterDiff> {
    let Some(pl) = direct_child(qp, "ParameterList") else {
        return Vec::new();
    };
    pl.children()
        .filter(|c| c.has_tag_name("ColumnReference"))
        .filter_map(|p| {
            let name = p.attribute("Column")?.to_string();
            Some(ParameterDiff {
                name,
                data_type: p.attribute("ParameterDataType").unwrap_or("").to_string(),
                compiled_value: p.attribute("ParameterCompiledValue").map(ToOwned::to_owned),
                runtime_value: p.attribute("ParameterRuntimeValue").map(ToOwned::to_owned),
            })
        })
        .collect()
}

pub(crate) fn find_first_descendant<'a, 'b>(root: Node<'a, 'b>, tag: &str) -> Option<Node<'a, 'b>> {
    root.descendants()
        .find(|n| n.is_element() && n.has_tag_name(tag))
}

pub(crate) fn direct_child<'a, 'b>(parent: Node<'a, 'b>, tag: &str) -> Option<Node<'a, 'b>> {
    parent
        .children()
        .find(|n| n.is_element() && n.has_tag_name(tag))
}

pub(crate) fn attr_f64(n: Node<'_, '_>, name: &str) -> Option<f64> {
    n.attribute(name)?.parse::<f64>().ok()
}
pub(crate) fn attr_u64(n: Node<'_, '_>, name: &str) -> Option<u64> {
    n.attribute(name)?.parse::<u64>().ok()
}
pub(crate) fn attr_u32(n: Node<'_, '_>, name: &str) -> Option<u32> {
    n.attribute(name)?.parse::<u32>().ok()
}
pub(crate) fn attr_usize(n: Node<'_, '_>, name: &str) -> Option<usize> {
    n.attribute(name)?.parse::<usize>().ok()
}
