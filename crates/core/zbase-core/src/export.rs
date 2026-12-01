use crate::error::DbError;
use crate::value::{ColumnData, ResultSet};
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

/// Streams a `ResultSet` into a pretty-printed JSON array of typed objects without
/// buffering intermediate `serde_json::Value` trees in memory.
pub fn export_json(rs: &ResultSet, out: &mut impl Write) -> Result<usize, DbError> {
    let rows = rs.row_count();
    if rows == 0 {
        out.write_all(b"[]\n")?;
        out.flush()?;
        return Ok(0);
    }

    let encoded_keys: Vec<String> = rs
        .columns
        .iter()
        .map(|col| serde_json::to_string(&col.name).map_err(|e| DbError::InvalidArgument(e.to_string())))
        .collect::<Result<Vec<_>, _>>()?;

    out.write_all(b"[\n")?;
    for r in 0..rows {
        if r > 0 {
            out.write_all(b",\n")?;
        }
        if encoded_keys.is_empty() {
            out.write_all(b"  {}")?;
            continue;
        }
        out.write_all(b"  {\n")?;
        for (c, key) in encoded_keys.iter().enumerate() {
            if c > 0 {
                out.write_all(b",\n")?;
            }
            out.write_all(b"    ")?;
            out.write_all(key.as_bytes())?;
            out.write_all(b": ")?;
            write_json_cell(rs.data.get(c), r, out)?;
        }
        out.write_all(b"\n  }")?;
    }
    out.write_all(b"\n]\n")?;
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

fn write_json_cell(col: Option<&ColumnData>, row: usize, out: &mut impl Write) -> Result<(), DbError> {
    let Some(col) = col else {
        out.write_all(b"null")?;
        return Ok(());
    };
    match col {
        ColumnData::Int64(v) => match v.get(row).and_then(|x| *x) {
            Some(n) => write!(out, "{n}")?,
            None => out.write_all(b"null")?,
        },
        ColumnData::Float64(v) => match v.get(row).and_then(|x| *x) {
            Some(f) if f.is_finite() => {
                serde_json::to_writer(&mut *out, &f)
                    .map_err(|e| DbError::InvalidArgument(e.to_string()))?;
            }
            _ => out.write_all(b"null")?,
        },
        ColumnData::Bool(v) => match v.get(row).and_then(|x| *x) {
            Some(true) => out.write_all(b"true")?,
            Some(false) => out.write_all(b"false")?,
            None => out.write_all(b"null")?,
        },
        ColumnData::Text(v) => match v.get(row).and_then(|x| x.as_deref()) {
            Some(s) => {
                serde_json::to_writer(&mut *out, s)
                    .map_err(|e| DbError::InvalidArgument(e.to_string()))?;
            }
            None => out.write_all(b"null")?,
        },
        ColumnData::Bytes(v) => match v.get(row).and_then(|x| x.as_ref()) {
            Some(b) => write!(out, "\"<{} bytes>\"", b.len())?,
            None => out.write_all(b"null")?,
        },
    }
    Ok(())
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
    use serde_json::Value;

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
                ColumnSchema {
                    name: "ratio".into(),
                    col_type: ColumnType::Float64,
                },
                ColumnSchema {
                    name: "raw".into(),
                    col_type: ColumnType::Bytes,
                },
            ],
            data: vec![
                ColumnData::Int64(vec![Some(1), None]),
                ColumnData::Text(vec![Some("a, \"quoted\"\nb\\c".into()), None]),
                ColumnData::Float64(vec![Some(1.5), Some(f64::NAN)]),
                ColumnData::Bytes(vec![Some(vec![1, 2, 3]), None]),
            ],
        };

        let mut csv_buf = Vec::new();
        let count = export_csv(&rs, &mut csv_buf).expect("csv");
        assert_eq!(count, 2);
        let csv_str = String::from_utf8(csv_buf).expect("utf8");
        assert_eq!(
            csv_str,
            "id,note,ratio,raw\r\n1,\"a, \"\"quoted\"\"\nb\\c\",1.5000,<3 bytes>\r\nNULL,NULL,NaN,NULL\r\n"
        );

        let mut json_buf = Vec::new();
        assert_eq!(export_json(&rs, &mut json_buf).expect("json"), 2);
        let parsed: Value = serde_json::from_slice(&json_buf).expect("parse json");
        assert_eq!(parsed[0]["id"], 1);
        assert_eq!(parsed[0]["note"], "a, \"quoted\"\nb\\c");
        assert_eq!(parsed[0]["ratio"], 1.5);
        assert_eq!(parsed[0]["raw"], "<3 bytes>");
        assert_eq!(parsed[1]["note"], Value::Null);
        assert_eq!(parsed[1]["ratio"], Value::Null);
        assert_eq!(parsed[1]["raw"], Value::Null);
    }

    #[test]
    fn exports_empty_result_set_as_empty_json_array() {
        let rs = ResultSet {
            columns: vec![ColumnSchema {
                name: "id".into(),
                col_type: ColumnType::Int64,
            }],
            data: vec![ColumnData::Int64(Vec::new())],
        };
        let mut json_buf = Vec::new();
        assert_eq!(export_json(&rs, &mut json_buf).expect("json"), 0);
        let parsed: Value = serde_json::from_slice(&json_buf).expect("parse json");
        assert_eq!(parsed, Value::Array(Vec::new()));
    }
}
