use std::collections::{BTreeSet, HashMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionKind {
    Keyword,
    Table,
    View,
    Procedure,
    Function,
    Column,
}

impl CompletionKind {
    pub fn badge(self) -> &'static str {
        match self {
            Self::Keyword => "KW",
            Self::Table => "TBL",
            Self::View => "VW",
            Self::Procedure => "SP",
            Self::Function => "FN",
            Self::Column => "COL",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionItem {
    pub label: String,
    pub insert_text: String,
    pub kind: CompletionKind,
    pub detail: String,
}

#[derive(Debug, Clone, Default)]
pub struct CompletionCatalog {
    pub tables: Vec<String>,
    pub views: Vec<String>,
    pub procedures: Vec<String>,
    pub functions: Vec<String>,
    pub columns_by_table: HashMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SqlContext {
    DotQualifier,
    FromOrJoin,
    ExecTarget,
    General,
}

/// Suggests context-aware SQL completions at `cursor_byte` without panicking on UTF-8 boundaries.
pub fn suggest_completions(
    sql: &str,
    cursor_byte: usize,
    catalog: &CompletionCatalog,
    limit: usize,
) -> Vec<CompletionItem> {
    let cap = limit.max(1);
    let safe_end = clamp_char_boundary(sql, cursor_byte);
    let before = &sql[..safe_end];
    let (qualifier, prefix) = extract_qualifier_and_prefix(before);
    let prefix_lower = prefix.to_ascii_lowercase();

    let ctx = if qualifier.is_some() {
        SqlContext::DotQualifier
    } else {
        detect_previous_context(before, prefix.len())
    };

    let mut out = Vec::new();
    let mut seen = BTreeSet::new();

    match ctx {
        SqlContext::DotQualifier => {
            let qual = qualifier.unwrap_or("");
            let resolved = resolve_alias(sql, qual).unwrap_or(qual);
            let qual_lower = resolved.to_ascii_lowercase();
            for (tbl_key, cols) in &catalog.columns_by_table {
                let short = tbl_key.rsplit('.').next().unwrap_or(tbl_key);
                if tbl_key.eq_ignore_ascii_case(resolved)
                    || short.eq_ignore_ascii_case(resolved)
                    || tbl_key.to_ascii_lowercase().ends_with(&format!(".{qual_lower}"))
                {
                    for col in cols {
                        push_if_matches(
                            &mut out,
                            &mut seen,
                            col,
                            CompletionKind::Column,
                            tbl_key,
                            &prefix_lower,
                            cap,
                        );
                    }
                }
            }
            if out.is_empty() {
                for (tbl_key, cols) in &catalog.columns_by_table {
                    if tbl_key.to_ascii_lowercase().starts_with(&qual_lower) {
                        for col in cols {
                            push_if_matches(
                                &mut out,
                                &mut seen,
                                col,
                                CompletionKind::Column,
                                tbl_key,
                                &prefix_lower,
                                cap,
                            );
                        }
                    }
                }
            }
        }
        SqlContext::FromOrJoin => {
            for t in &catalog.tables {
                push_if_matches(&mut out, &mut seen, t, CompletionKind::Table, "Table", &prefix_lower, cap);
            }
            for v in &catalog.views {
                push_if_matches(&mut out, &mut seen, v, CompletionKind::View, "View", &prefix_lower, cap);
            }
        }
        SqlContext::ExecTarget => {
            for p in &catalog.procedures {
                push_if_matches(&mut out, &mut seen, p, CompletionKind::Procedure, "Procedure", &prefix_lower, cap);
            }
            for f in &catalog.functions {
                push_if_matches(&mut out, &mut seen, f, CompletionKind::Function, "Function", &prefix_lower, cap);
            }
        }
        SqlContext::General => {
            for (tbl_key, cols) in &catalog.columns_by_table {
                for col in cols {
                    push_if_matches(&mut out, &mut seen, col, CompletionKind::Column, tbl_key, &prefix_lower, cap);
                }
            }
            for t in &catalog.tables {
                push_if_matches(&mut out, &mut seen, t, CompletionKind::Table, "Table", &prefix_lower, cap);
            }
            for v in &catalog.views {
                push_if_matches(&mut out, &mut seen, v, CompletionKind::View, "View", &prefix_lower, cap);
            }
            for p in &catalog.procedures {
                push_if_matches(&mut out, &mut seen, p, CompletionKind::Procedure, "Procedure", &prefix_lower, cap);
            }
            for kw in KEYWORDS {
                push_if_matches(&mut out, &mut seen, kw, CompletionKind::Keyword, "SQL", &prefix_lower, cap);
            }
        }
    }

    out
}

/// Returns the byte offset where the active identifier token before `cursor_byte` starts.
pub fn active_token_start(sql: &str, cursor_byte: usize) -> usize {
    let safe = clamp_char_boundary(sql, cursor_byte);
    let bytes = sql.as_bytes();
    let mut start = safe;
    while start > 0 && is_ident_byte(bytes[start - 1]) {
        start -= 1;
    }
    start
}

fn push_if_matches(
    out: &mut Vec<CompletionItem>,
    seen: &mut BTreeSet<String>,
    label: &str,
    kind: CompletionKind,
    detail: &str,
    prefix_lower: &str,
    cap: usize,
) {
    if out.len() >= cap {
        return;
    }
    let label_lower = label.to_ascii_lowercase();
    let short_lower = label_lower.rsplit('.').next().unwrap_or(&label_lower);
    let matches = prefix_lower.is_empty()
        || label_lower.starts_with(prefix_lower)
        || short_lower.starts_with(prefix_lower)
        || label_lower.contains(prefix_lower);
    if !matches {
        return;
    }
    let key = format!("{}:{label_lower}", kind.badge());
    if seen.insert(key) {
        out.push(CompletionItem {
            label: label.to_string(),
            insert_text: label.to_string(),
            kind,
            detail: detail.to_string(),
        });
    }
}

fn clamp_char_boundary(s: &str, idx: usize) -> usize {
    let mut i = idx.min(s.len());
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn extract_qualifier_and_prefix(before: &str) -> (Option<&str>, &str) {
    let start = active_token_start(before, before.len());
    let prefix = &before[start..];
    if start > 0 && before.as_bytes()[start - 1] == b'.' {
        let q_end = start - 1;
        let q_start = active_token_start(before, q_end);
        let qual = before[q_start..q_end].trim_matches(|c| c == '[' || c == ']' || c == '"');
        if !qual.is_empty() {
            return (Some(qual), prefix);
        }
    }
    (None, prefix)
}

fn detect_previous_context(before: &str, prefix_len: usize) -> SqlContext {
    let head = before[..before.len().saturating_sub(prefix_len)].trim_end();
    let last_word = head
        .rsplit(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .find(|w| !w.is_empty())
        .unwrap_or("");
    let upper = last_word.to_ascii_uppercase();
    if matches!(upper.as_str(), "FROM" | "JOIN" | "INTO" | "UPDATE") {
        SqlContext::FromOrJoin
    } else if matches!(upper.as_str(), "EXEC" | "EXECUTE") {
        SqlContext::ExecTarget
    } else {
        SqlContext::General
    }
}

fn resolve_alias<'a>(sql: &'a str, alias: &str) -> Option<&'a str> {
    let words: Vec<&str> = sql
        .split(|c: char| c.is_ascii_whitespace() || matches!(c, ',' | ';' | '(' | ')'))
        .filter(|w| !w.is_empty())
        .collect();
    for i in 0..words.len() {
        let w = words[i].to_ascii_uppercase();
        if matches!(w.as_str(), "FROM" | "JOIN") {
            let Some(tbl) = words.get(i + 1) else {
                continue;
            };
            let cand = match words.get(i + 2) {
                Some(next) if next.eq_ignore_ascii_case("AS") => words.get(i + 3).copied(),
                Some(next) => Some(*next),
                None => None,
            };
            if let Some(a) = cand {
                if a.eq_ignore_ascii_case(alias) {
                    return Some(tbl.trim_matches(|c| c == '[' || c == ']' || c == '"'));
                }
            }
        }
    }
    None
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'@' | b'#')
}

const KEYWORDS: &[&str] = &[
    "SELECT", "FROM", "WHERE", "INNER JOIN", "LEFT JOIN", "GROUP BY", "HAVING", "ORDER BY",
    "INSERT INTO", "VALUES", "UPDATE", "SET", "DELETE FROM", "CREATE OR ALTER", "BEGIN TRAN",
    "ROLLBACK TRAN", "COMMIT TRAN", "TOP 100", "COALESCE", "COUNT(*)", "DISTINCT",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_catalog() -> CompletionCatalog {
        let mut cols = HashMap::new();
        cols.insert(
            "dbo.Orders".into(),
            vec!["Id".into(), "OrderCode".into(), "CustomerId".into()],
        );
        cols.insert("dbo.Customers".into(), vec!["Id".into(), "FullName".into()]);
        CompletionCatalog {
            tables: vec!["dbo.Orders".into(), "dbo.Customers".into()],
            views: vec!["dbo.vw_PendingOrders".into()],
            procedures: vec!["dbo.usp_PostInvoice".into()],
            functions: vec!["dbo.fn_CalcTax".into()],
            columns_by_table: cols,
        }
    }

    #[test]
    fn suggests_tables_after_from_procs_after_exec_and_columns_for_alias_dot() {
        let cat = sample_catalog();

        let from_hits = suggest_completions("SELECT * FROM ord", 17, &cat, 10);
        assert_eq!(from_hits[0].label, "dbo.Orders");
        assert_eq!(from_hits[0].kind, CompletionKind::Table);

        let exec_hits = suggest_completions("EXEC usp_", 9, &cat, 10);
        assert_eq!(exec_hits[0].label, "dbo.usp_PostInvoice");
        assert_eq!(exec_hits[0].kind, CompletionKind::Procedure);

        let sql = "SELECT o.Ord FROM dbo.Orders AS o";
        let col_hits = suggest_completions(sql, 12, &cat, 10);
        assert_eq!(col_hits.len(), 1);
        assert_eq!(col_hits[0].label, "OrderCode");
        assert_eq!(col_hits[0].kind, CompletionKind::Column);
    }

    #[test]
    fn handles_utf8_cursor_boundaries_safely() {
        let cat = sample_catalog();
        let sql = "SELECT 'tiếng' FROM ";
        let items = suggest_completions(sql, 10, &cat, 5);
        assert!(!items.is_empty());
        assert_eq!(active_token_start("SELECT o.Ord", 12), 9);
    }
}
