use crate::splitter::SqlDialectKind;

/// Normalizes SQL formatting and header noise before SHA-256 hashing or Git diffing.
pub fn canonicalize_sql(sql: &str, dialect: SqlDialectKind) -> String {
    let lf = sql.replace("\r\n", "\n");
    let mut lines: Vec<String> = Vec::new();

    for raw in lf.lines() {
        let trimmed_end = raw.trim_end();
        if dialect == SqlDialectKind::TSql && is_tsql_header_noise(trimmed_end) {
            continue;
        }
        lines.push(trimmed_end.to_string());
    }

    while lines.first().is_some_and(|l| l.trim().is_empty()) {
        lines.remove(0);
    }
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }

    let mut joined = lines.join("\n");
    if dialect == SqlDialectKind::TSql {
        joined = normalize_tsql_create_or_alter(&joined);
    }
    if !joined.is_empty() {
        joined.push('\n');
    }
    joined
}

fn is_tsql_header_noise(line: &str) -> bool {
    let upper = line.trim().to_ascii_uppercase();
    upper == "SET ANSI_NULLS ON"
        || upper == "SET ANSI_NULLS OFF"
        || upper == "SET QUOTED_IDENTIFIER ON"
        || upper == "SET QUOTED_IDENTIFIER OFF"
        || upper == "GO"
}

fn normalize_tsql_create_or_alter(sql: &str) -> String {
    const OBJECTS: &[&str] = &["PROCEDURE", "PROC", "VIEW", "FUNCTION", "TRIGGER"];
    let mut out_lines = Vec::new();
    let mut replaced = false;

    for line in sql.lines() {
        if !replaced {
            let trimmed = line.trim_start();
            let upper = trimmed.to_ascii_uppercase();
            if let Some(new_line) = rewrite_header_verb(trimmed, &upper, OBJECTS) {
                let indent_len = line.len() - trimmed.len();
                let mut buf = String::from(&line[..indent_len]);
                buf.push_str(&new_line);
                out_lines.push(buf);
                replaced = true;
                continue;
            }
        }
        out_lines.push(line.to_string());
    }

    out_lines.join("\n")
}

fn rewrite_header_verb(trimmed: &str, upper: &str, objects: &[&str]) -> Option<String> {
    for &obj in objects {
        let canonical_obj = if obj == "PROC" { "PROCEDURE" } else { obj };
        for prefix in ["CREATE OR ALTER ", "CREATE ", "ALTER "] {
            let pat = format!("{prefix}{obj} ");
            if upper.starts_with(&pat) {
                let rest = &trimmed[pat.len()..];
                return Some(format!("CREATE OR ALTER {canonical_obj} {rest}"));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tsql_canonicalizer_normalizes_crlf_headers_and_alter_verb() {
        let from_ssms = "SET ANSI_NULLS ON\r\nGO\r\nSET QUOTED_IDENTIFIER ON\r\nGO\r\nALTER PROC dbo.usp_Test  \r\nAS\r\nSELECT 1;\r\n";
        let from_git = "CREATE PROCEDURE dbo.usp_Test\nAS\nSELECT 1;\n";
        assert_eq!(
            canonicalize_sql(from_ssms, SqlDialectKind::TSql),
            canonicalize_sql(from_git, SqlDialectKind::TSql)
        );
    }
}
