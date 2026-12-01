use crate::error::DbError;
use crate::value::{ColumnData, ResultSet};
use serde_json::{Map, Value};
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;

/// Streams a `ResultSet` to RFC 4180 CSV without buffering the full file string in memory.
pub fn export_csv(rs: &ResultSet, out: &mut impl Write) -> Result<usize, DbError> {
    for (idx, col) in rs.columns.iter().enumerate() {
        if idx > 0 {
            out.write_all(b",")?;
        }
        write_csv_field(out, &col.name)?;
    }
    out.write_all(b"\r\n")?;

    let rows = rs.row_count();
    let cols = rs.column_count();
    for r in 0..rows {
        for c in 0..cols {
            if c > 0 {
                out.write_all(b",")?;
            }
            let cell = rs.format_cell(r, c);
            write_csv_field(out, cell.as_ref())?;
        }
        out.write_all(b"\r\n")?;
    }
    out.flush()?;
    Ok(rows)
}

pub fn export_csv_file(rs: &ResultSet, path: &Path) -> Result<usize, DbError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file = File::create(path)?;
    let mut writer = BufWriter::new(file);
    export_csv(rs, &mut writer)
}

/// Serializes a `ResultSet` into a JSON array of typed objects.
pub fn export_json(rs: &ResultSet, out: &mut impl Write) -> Result<usize, DbError> {
    let rows = rs.row_count();
    let cols = rs.column_count();
    let mut arr = Vec::with_capacity(rows);

    for r in 0..rows {
        let mut obj = Map::with_capacity(cols);
        for (c, schema) in rs.columns.iter().enumerate() {
            let val = cell_to_json(rs.data.get(c), r);
            obj.insert(schema.name.clone(), val);
        }
        arr.push(Value::Object(obj));
    }

    serde_json::to_writer_pretty(&mut *out, &arr)
        .map_err(|e| DbError::InvalidArgument(e.to_string()))?;
    out.flush()?;
    Ok(rows)
}

pub fn export_json_file(rs: &ResultSet, path: &Path) -> Result<usize, DbError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file = File::create(path)?;
    let mut writer = BufWriter::new(file);
    export_json(rs, &mut writer)
}

fn cell_to_json(col: Option<&ColumnData>, row: usize) -> Value {
    let Some(col) = col else {
        return Value::Null;
    };
    match col {
        ColumnData::Int64(v) => v.get(row).and_then(|x| *x).map(Value::from).unwrap_or(Value::Null),
        ColumnData::Float64(v) => v
            .get(row)
            .and_then(|x| *x)
            .and_then(serde_json::Number::from_f64)
            .map(Value::Number)
            .unwrap_or(Value::Null),
        ColumnData::Bool(v) => v.get(row).and_then(|x| *x).map(Value::Bool).unwrap_or(Value::Null),
        ColumnData::Text(v) => v
            .get(row)
            .and_then(|x| x.as_deref())
            .map(|s| Value::String(s.to_string()))
            .unwrap_or(Value::Null),
        ColumnData::Bytes(v) => v
            .get(row)
            .and_then(|x| x.as_ref())
            .map(|b| Value::String(format!("<{} bytes>", b.len())))
            .unwrap_or(Value::Null),
    }
}

fn write_csv_field(out: &mut impl Write, field: &str) -> Result<(), DbError> {
    let needs_quotes = field.contains(',') || field.contains('"') || field.contains('\n') || field.contains('\r');
    if !needs_quotes {
        out.write_all(field.as_bytes())?;
        return Ok(());
    }
    out.write_all(b"\"")?;
    for byte in field.as_bytes() {
        if *byte == b'"' {
            out.write_all(b"\"\"")?;
        } else {
            out.write_all(&[*byte])?;
        }
    }
    out.write_all(b"\"")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{ColumnSchema, ColumnType};

    #[test]
    fn exports_rfc4180_csv_and_valid_json() {
        let rs = ResultSet {
            columns: vec![
                ColumnSchema {
                    name: "id".into(),
                    col_type: ColumnType::Int64,
                },
                ColumnSchema {
                    name: "note".into(),
                    col_type: ColumnType::Text,
                },
            ],
            data: vec![
                ColumnData::Int64(vec![Some(1), None]),
                ColumnData::Text(vec![Some("a, \"quoted\"\nb".into()), None]),
            ],
        };

        let mut csv_buf = Vec::new();
        let count = export_csv(&rs, &mut csv_buf).expect("csv");
        assert_eq!(count, 2);
        let csv_str = String::from_utf8(csv_buf).expect("utf8");
        assert_eq!(csv_str, "id,note\r\n1,\"a, \"\"quoted\"\"\nb\"\r\nNULL,NULL\r\n");

        let mut json_buf = Vec::new();
        assert_eq!(export_json(&rs, &mut json_buf).expect("json"), 2);
        let parsed: Value = serde_json::from_slice(&json_buf).expect("parse json");
        assert_eq!(parsed[0]["id"], 1);
        assert_eq!(parsed[1]["note"], Value::Null);
    }
}
