use crate::ddl::quote_ident;
use crate::error::DbError;
use crate::export_extra::quote_qualified_table;
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// Detects `.json` vs `.csv` by extension and emits batched `INSERT INTO ...` SQL.
pub fn import_file_to_insert_sql(
    path: &Path,
    table: &str,
    dialect_mssql: bool,
) -> Result<(String, usize), DbError> {
    let raw = fs::read_to_string(path)?;
    let is_json = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
    if is_json {
        import_json_to_insert_sql(&raw, table, dialect_mssql, 100)
    } else {
        import_csv_to_insert_sql(&raw, table, dialect_mssql, 100)
    }
}

/// Parses RFC 4180 CSV into batched multi-row `INSERT INTO` SQL statements.
pub fn import_csv_to_insert_sql(
    csv: &str,
    table: &str,
    dialect_mssql: bool,
    batch_size: usize,
) -> Result<(String, usize), DbError> {
    let records = parse_rfc4180_csv(csv.trim_start_matches('\u{feff}'));
    if records.is_empty() {
        return Err(DbError::InvalidArgument("CSV input is empty".into()));
    }
    let headers: Vec<String> = records[0].iter().map(|s| s.trim().to_string()).collect();
    if headers.is_empty() || headers.iter().all(String::is_empty) {
        return Err(DbError::InvalidArgument("CSV header row is empty".into()));
    }
    let rows: Vec<Vec<String>> = records
        .into_iter()
        .skip(1)
        .filter(|r| !(r.len() == 1 && r[0].trim().is_empty()))
        .map(|row| {
            headers
                .iter()
                .enumerate()
                .map(|(idx, _)| {
                    let raw = row.get(idx).map(String::as_str).unwrap_or("");
                    csv_scalar_to_sql_literal(raw, dialect_mssql)
                })
                .collect()
        })
        .collect();
    emit_batched_inserts(table, &headers, &rows, dialect_mssql, batch_size)
}

/// Parses a JSON array of objects into batched multi-row `INSERT INTO` SQL statements.
pub fn import_json_to_insert_sql(
    json: &str,
    table: &str,
    dialect_mssql: bool,
    batch_size: usize,
) -> Result<(String, usize), DbError> {
    let val: Value =
        serde_json::from_str(json).map_err(|e| DbError::InvalidArgument(format!("invalid JSON: {e}")))?;
    let arr = val
        .as_array()
        .ok_or_else(|| DbError::InvalidArgument("JSON import expects a top-level array".into()))?;
    if arr.is_empty() {
        return Err(DbError::InvalidArgument("JSON array is empty".into()));
    }

    let mut col_set = BTreeSet::new();
    for item in arr {
        let obj = item
            .as_object()
            .ok_or_else(|| DbError::InvalidArgument("JSON elements must be objects".into()))?;
        for k in obj.keys() {
            col_set.insert(k.clone());
        }
    }
    let headers: Vec<String> = col_set.into_iter().collect();
    if headers.is_empty() {
        return Err(DbError::InvalidArgument("JSON objects have no keys".into()));
    }

    let mut rows = Vec::with_capacity(arr.len());
    for item in arr {
        let Some(obj) = item.as_object() else { continue };
        let row = headers
            .iter()
            .map(|k| json_val_to_sql_literal(obj.get(k), dialect_mssql))
            .collect();
        rows.push(row);
    }
    emit_batched_inserts(table, &headers, &rows, dialect_mssql, batch_size)
}

fn emit_batched_inserts(
    table: &str,
    headers: &[String],
    rows: &[Vec<String>],
    dialect_mssql: bool,
    batch_size: usize,
) -> Result<(String, usize), DbError> {
    let quoted_table = quote_qualified_table(table.trim(), dialect_mssql)?;
    if rows.is_empty() {
        return Ok((format!("-- 0 data rows found for {quoted_table}"), 0));
    }
    let quoted_cols = headers
        .iter()
        .map(|h| quote_ident(h, dialect_mssql))
        .collect::<Vec<_>>()
        .join(", ");
    let step = batch_size.clamp(1, 500);
    let mut sql = String::new();
    for chunk in rows.chunks(step) {
        sql.push_str(&format!("INSERT INTO {quoted_table} ({quoted_cols}) VALUES\n"));
        for (i, row) in chunk.iter().enumerate() {
            let suffix = if i + 1 == chunk.len() { ";" } else { "," };
            sql.push_str(&format!("    ({}){suffix}\n", row.join(", ")));
        }
    }
    Ok((sql, rows.len()))
}

fn csv_scalar_to_sql_literal(raw: &str, dialect_mssql: bool) -> String {
    let t = raw.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("NULL") {
        return "NULL".into();
    }
    if t.parse::<i64>().is_ok() || t.parse::<f64>().is_ok_and(f64::is_finite) {
        return t.to_string();
    }
    quote_sql_string(raw, dialect_mssql)
}

fn json_val_to_sql_literal(val: Option<&Value>, dialect_mssql: bool) -> String {
    match val {
        None | Some(Value::Null) => "NULL".into(),
        Some(Value::Bool(true)) => if dialect_mssql { "1".into() } else { "TRUE".into() },
        Some(Value::Bool(false)) => if dialect_mssql { "0".into() } else { "FALSE".into() },
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::String(s)) => quote_sql_string(s, dialect_mssql),
        Some(other) => quote_sql_string(&other.to_string(), dialect_mssql),
    }
}

pub(crate) fn quote_sql_string(s: &str, dialect_mssql: bool) -> String {
    let prefix = if dialect_mssql { "N" } else { "" };
    format!("{prefix}'{}'", s.replace('\'', "''"))
}

fn parse_rfc4180_csv(input: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut chars = input.chars().peekable();
    let mut in_quotes = false;

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
            continue;
        }
        match ch {
            '"' if field.is_empty() => in_quotes = true,
            ',' => {
                row.push(std::mem::take(&mut field));
            }
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            '\n' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            c => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_csv_with_quotes_commas_and_nulls_and_json_arrays() {
        let csv = "Id,Name,Note\n1,\"Acme, Co\",\"Say \"\"Hi\"\"\"\n2,Beta,NULL\n";
        let (sql, n) = import_csv_to_insert_sql(csv, "dbo.Customers", true, 50).expect("csv");
        assert_eq!(n, 2);
        assert!(sql.contains("INSERT INTO [dbo].[Customers] ([Id], [Name], [Note]) VALUES"));
        assert!(sql.contains("(1, N'Acme, Co', N'Say \"Hi\"')"));
        assert!(sql.contains("(2, N'Beta', NULL)"));

        let json = r#"[{"id": 10, "ok": true, "tag": "O'Reilly"}, {"id": 11, "tag": null}]"#;
        let (jsql, jn) = import_json_to_insert_sql(json, "public.users", false, 50).expect("json");
        assert_eq!(jn, 2);
        assert!(jsql.contains("INSERT INTO \"public\".\"users\""));
        assert!(jsql.contains("'O''Reilly'"));
        assert!(jsql.contains("NULL"));
    }
}
