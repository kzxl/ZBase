use crate::ddl::quote_ident;
use crate::error::DbError;
use crate::export_extra::quote_qualified_table;
use crate::import_data::quote_sql_string;
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportFormat {
    Csv,
    JsonArray,
    JsonLines,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnMapping {
    pub source: String,
    pub target: String,
    pub include: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportPreview {
    pub format: ImportFormat,
    pub headers: Vec<String>,
    pub sample_rows: Vec<Vec<String>>,
    pub total_rows_hint: Option<usize>,
}

pub fn detect_import_format(path: &Path) -> ImportFormat {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "jsonl" | "ndjson" => ImportFormat::JsonLines,
        "json" => ImportFormat::JsonArray,
        _ => ImportFormat::Csv,
    }
}

pub fn preview_import_file(path: &Path, max_samples: usize) -> Result<ImportPreview, DbError> {
    let fmt = detect_import_format(path);
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let cap = max_samples.clamp(1, 20);

    match fmt {
        ImportFormat::Csv => {
            let Some(headers_raw) = read_csv_record(&mut reader)? else {
                return Err(DbError::InvalidArgument("CSV input is empty".into()));
            };
            let headers: Vec<String> = headers_raw.into_iter().map(|s| s.trim().to_string()).collect();
            if headers.is_empty() || headers.iter().all(String::is_empty) {
                return Err(DbError::InvalidArgument("CSV header row is empty".into()));
            }
            let mut sample_rows = Vec::with_capacity(cap);
            while sample_rows.len() < cap {
                let Some(row) = read_csv_record(&mut reader)? else {
                    break;
                };
                if row.len() == 1 && row[0].trim().is_empty() {
                    continue;
                }
                sample_rows.push(row);
            }
            Ok(ImportPreview {
                format: fmt,
                headers,
                sample_rows,
                total_rows_hint: None,
            })
        }
        ImportFormat::JsonLines => {
            let mut objs: Vec<Map<String, Value>> = Vec::with_capacity(cap);
            let mut key_set = BTreeSet::new();
            let mut line = String::new();
            while objs.len() < cap {
                line.clear();
                let n = reader.read_line(&mut line)?;
                if n == 0 {
                    break;
                }
                let t = line.trim();
                if t.is_empty() {
                    continue;
                }
                let val: Value = serde_json::from_str(t)
                    .map_err(|e| DbError::InvalidArgument(format!("invalid JSONL line: {e}")))?;
                let obj = val.as_object().ok_or_else(|| {
                    DbError::InvalidArgument("JSONL lines must be JSON objects".into())
                })?;
                for k in obj.keys() {
                    key_set.insert(k.clone());
                }
                objs.push(obj.clone());
            }
            let headers: Vec<String> = key_set.into_iter().collect();
            if headers.is_empty() {
                return Err(DbError::InvalidArgument("JSONL input has no keys".into()));
            }
            let sample_rows = objs
                .iter()
                .map(|o| {
                    headers
                        .iter()
                        .map(|k| json_preview_cell(o.get(k)))
                        .collect()
                })
                .collect();
            Ok(ImportPreview {
                format: fmt,
                headers,
                sample_rows,
                total_rows_hint: None,
            })
        }
        ImportFormat::JsonArray => {
            let val: Value = serde_json::from_reader(reader)
                .map_err(|e| DbError::InvalidArgument(format!("invalid JSON: {e}")))?;
            let arr = val.as_array().ok_or_else(|| {
                DbError::InvalidArgument("JSON import expects a top-level array".into())
            })?;
            let mut key_set = BTreeSet::new();
            for item in arr.iter().take(cap.max(50)) {
                let obj = item.as_object().ok_or_else(|| {
                    DbError::InvalidArgument("JSON elements must be objects".into())
                })?;
                for k in obj.keys() {
                    key_set.insert(k.clone());
                }
            }
            let headers: Vec<String> = key_set.into_iter().collect();
            if headers.is_empty() {
                return Err(DbError::InvalidArgument("JSON array has no object keys".into()));
            }
            let sample_rows = arr
                .iter()
                .take(cap)
                .filter_map(|v| v.as_object())
                .map(|o| headers.iter().map(|k| json_preview_cell(o.get(k))).collect())
                .collect();
            Ok(ImportPreview {
                format: fmt,
                headers,
                sample_rows,
                total_rows_hint: Some(arr.len()),
            })
        }
    }
}

pub fn stream_import_batches(
    path: &Path,
    table: &str,
    mappings: &[ColumnMapping],
    dialect_mssql: bool,
    batch_size: usize,
    cancel: &AtomicBool,
    on_batch: &mut dyn FnMut(&str, usize) -> Result<(), DbError>,
) -> Result<usize, DbError> {
    let quoted_table = quote_qualified_table(table.trim(), dialect_mssql)?;
    let active_maps: Vec<(usize, String)> = mappings
        .iter()
        .enumerate()
        .filter(|(_, m)| m.include && !m.target.trim().is_empty())
        .map(|(i, m)| (i, quote_ident(m.target.trim(), dialect_mssql)))
        .collect();
    if active_maps.is_empty() {
        return Err(DbError::InvalidArgument("Select at least one column to import".into()));
    }
    let cols_sql = active_maps
        .iter()
        .map(|(_, q)| q.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let step = batch_size.clamp(1, 500);
    let fmt = detect_import_format(path);
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let mut batch: Vec<Vec<String>> = Vec::with_capacity(step);
    let mut total_imported = 0usize;

    match fmt {
        ImportFormat::Csv => {
            let _headers = read_csv_record(&mut reader)?
                .ok_or_else(|| DbError::InvalidArgument("CSV input is empty".into()))?;
            while let Some(row) = read_csv_record(&mut reader)? {
                if cancel.load(Ordering::Relaxed) {
                    return Err(DbError::Cancelled);
                }
                if row.len() == 1 && row[0].trim().is_empty() {
                    continue;
                }
                let vals = active_maps
                    .iter()
                    .map(|(idx, _)| {
                        let raw = row.get(*idx).map(String::as_str).unwrap_or("");
                        scalar_str_to_sql(raw, dialect_mssql)
                    })
                    .collect();
                batch.push(vals);
                if batch.len() >= step {
                    total_imported += flush_batch(&quoted_table, &cols_sql, &mut batch, on_batch)?;
                }
            }
        }
        ImportFormat::JsonLines => {
            let mut line = String::new();
            loop {
                if cancel.load(Ordering::Relaxed) {
                    return Err(DbError::Cancelled);
                }
                line.clear();
                if reader.read_line(&mut line)? == 0 {
                    break;
                }
                let t = line.trim();
                if t.is_empty() {
                    continue;
                }
                let val: Value = serde_json::from_str(t)
                    .map_err(|e| DbError::InvalidArgument(format!("invalid JSONL line: {e}")))?;
                let obj = val.as_object().ok_or_else(|| {
                    DbError::InvalidArgument("JSONL lines must be objects".into())
                })?;
                let vals = active_maps
                    .iter()
                    .map(|(idx, _)| {
                        let key = mappings.get(*idx).map(|m| m.source.as_str()).unwrap_or("");
                        json_val_to_sql(obj.get(key), dialect_mssql)
                    })
                    .collect();
                batch.push(vals);
                if batch.len() >= step {
                    total_imported += flush_batch(&quoted_table, &cols_sql, &mut batch, on_batch)?;
                }
            }
        }
        ImportFormat::JsonArray => {
            let val: Value = serde_json::from_reader(reader)
                .map_err(|e| DbError::InvalidArgument(format!("invalid JSON: {e}")))?;
            let arr = val.as_array().ok_or_else(|| {
                DbError::InvalidArgument("JSON import expects a top-level array".into())
            })?;
            for item in arr {
                if cancel.load(Ordering::Relaxed) {
                    return Err(DbError::Cancelled);
                }
                let obj = item.as_object().ok_or_else(|| {
                    DbError::InvalidArgument("JSON elements must be objects".into())
                })?;
                let vals = active_maps
                    .iter()
                    .map(|(idx, _)| {
                        let key = mappings.get(*idx).map(|m| m.source.as_str()).unwrap_or("");
                        json_val_to_sql(obj.get(key), dialect_mssql)
                    })
                    .collect();
                batch.push(vals);
                if batch.len() >= step {
                    total_imported += flush_batch(&quoted_table, &cols_sql, &mut batch, on_batch)?;
                }
            }
        }
    }

    if !batch.is_empty() {
        total_imported += flush_batch(&quoted_table, &cols_sql, &mut batch, on_batch)?;
    }
    Ok(total_imported)
}

fn flush_batch(
    quoted_table: &str,
    cols_sql: &str,
    batch: &mut Vec<Vec<String>>,
    on_batch: &mut dyn FnMut(&str, usize) -> Result<(), DbError>,
) -> Result<usize, DbError> {
    let count = batch.len();
    let mut sql = format!("INSERT INTO {quoted_table} ({cols_sql}) VALUES\n");
    for (i, row) in batch.iter().enumerate() {
        let suffix = if i + 1 == count { ";" } else { "," };
        sql.push_str(&format!("    ({}){suffix}\n", row.join(", ")));
    }
    batch.clear();
    on_batch(&sql, count)?;
    Ok(count)
}

fn read_csv_record<R: BufRead>(reader: &mut R) -> Result<Option<Vec<String>>, DbError> {
    let mut row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut any_data = false;
    let mut line = String::new();

    loop {
        line.clear();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            if !any_data {
                return Ok(None);
            }
            row.push(field);
            return Ok(Some(row));
        }
        any_data = true;
        let mut s = line.as_str();
        if row.is_empty() && field.is_empty() {
            s = s.trim_start_matches('\u{feff}');
        }
        let bytes = s.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let b = bytes[i];
            if in_quotes {
                if b == b'"' {
                    if i + 1 < bytes.len() && bytes[i + 1] == b'"' {
                        field.push('"');
                        i += 2;
                        continue;
                    }
                    in_quotes = false;
                    i += 1;
                    continue;
                }
                let ch = s[i..].chars().next().unwrap_or('\0');
                field.push(ch);
                i += ch.len_utf8();
            } else {
                match b {
                    b'"' => {
                        in_quotes = true;
                        i += 1;
                    }
                    b',' => {
                        row.push(std::mem::take(&mut field));
                        i += 1;
                    }
                    b'\r' => i += 1,
                    b'\n' => {
                        row.push(field);
                        return Ok(Some(row));
                    }
                    _ => {
                        let ch = s[i..].chars().next().unwrap_or('\0');
                        field.push(ch);
                        i += ch.len_utf8();
                    }
                }
            }
        }
        if !in_quotes {
            row.push(field);
            return Ok(Some(row));
        }
    }
}

fn scalar_str_to_sql(raw: &str, dialect_mssql: bool) -> String {
    let t = raw.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("NULL") {
        return "NULL".into();
    }
    if t.parse::<i64>().is_ok() || t.parse::<f64>().is_ok_and(f64::is_finite) {
        return t.to_string();
    }
    quote_sql_string(raw, dialect_mssql)
}

fn json_val_to_sql(val: Option<&Value>, dialect_mssql: bool) -> String {
    match val {
        None | Some(Value::Null) => "NULL".into(),
        Some(Value::Bool(true)) => if dialect_mssql { "1".into() } else { "TRUE".into() },
        Some(Value::Bool(false)) => if dialect_mssql { "0".into() } else { "FALSE".into() },
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::String(s)) => quote_sql_string(s, dialect_mssql),
        Some(other) => quote_sql_string(&other.to_string(), dialect_mssql),
    }
}

fn json_preview_cell(val: Option<&Value>) -> String {
    match val {
        None | Some(Value::Null) => "NULL".into(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn previews_maps_and_streams_csv_and_jsonl_in_batches() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("zbase_bimp_{nanos}"));
        let _ = fs::create_dir_all(&dir);
        let csv_p = dir.join("orders.csv");
        fs::write(
            &csv_p,
            "id,skip_col,note\n1,x,\"hello\nworld\"\n2,y,ok\n3,z,three\n",
        )
        .expect("write csv");

        let prev = preview_import_file(&csv_p, 2).expect("preview");
        assert_eq!(prev.headers, vec!["id", "skip_col", "note"]);
        assert_eq!(prev.sample_rows.len(), 2);
        assert_eq!(prev.sample_rows[0][2], "hello\nworld");

        let maps = vec![
            ColumnMapping { source: "id".into(), target: "OrderId".into(), include: true },
            ColumnMapping { source: "skip_col".into(), target: "skip_col".into(), include: false },
            ColumnMapping { source: "note".into(), target: "Note".into(), include: true },
        ];
        let cancel = AtomicBool::new(false);
        let mut batches = Vec::new();
        let total = stream_import_batches(&csv_p, "dbo.Orders", &maps, true, 2, &cancel, &mut |sql, cnt| {
            batches.push((sql.to_string(), cnt));
            Ok(())
        })
        .expect("stream");
        assert_eq!(total, 3);
        assert_eq!(batches.len(), 2);
        assert_eq!(batches[0].1, 2);
        assert!(batches[0].0.contains("INSERT INTO [dbo].[Orders] ([OrderId], [Note])"));
        assert!(!batches[0].0.contains("skip_col"));

        let _ = fs::remove_dir_all(&dir);
    }
}
