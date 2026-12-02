use mysql_async::{Column, Row, Value};
use zbase_core::{ColumnData, ColumnSchema, ColumnType, DbError, ResultSet};

pub(crate) fn map_mysql_err(err: mysql_async::Error) -> DbError {
    DbError::Query(err.to_string())
}

pub(crate) struct ColumnarResultBuilder {
    columns: Vec<ColumnSchema>,
    data: Vec<ColumnData>,
    rows: usize,
}

impl ColumnarResultBuilder {
    pub(crate) fn new(cols: &[Column]) -> Self {
        let mut columns = Vec::with_capacity(cols.len());
        let mut data = Vec::with_capacity(cols.len());
        for col in cols {
            let ct = infer_column_type(col.column_type());
            columns.push(ColumnSchema {
                name: col.name_str().into_owned(),
                col_type: ct,
            });
            data.push(match ct {
                ColumnType::Int64 => ColumnData::Int64(Vec::new()),
                ColumnType::Float64 => ColumnData::Float64(Vec::new()),
                ColumnType::Bool => ColumnData::Bool(Vec::new()),
                ColumnType::Bytes => ColumnData::Bytes(Vec::new()),
                ColumnType::Text | ColumnType::Null => ColumnData::Text(Vec::new()),
            });
        }
        Self {
            columns,
            data,
            rows: 0,
        }
    }

    pub(crate) fn row_count(&self) -> usize {
        self.rows
    }

    pub(crate) fn push_row(&mut self, row: &Row) {
        let idx = self.rows;
        self.rows += 1;
        for (col_idx, slot) in self.data.iter_mut().enumerate() {
            let val = row.as_ref(col_idx).unwrap_or(&Value::NULL);
            push_mysql_value(slot, idx, val);
        }
    }

    pub(crate) fn finish(self) -> ResultSet {
        ResultSet {
            columns: self.columns,
            data: self.data,
        }
    }
}

fn infer_column_type(t: mysql_async::consts::ColumnType) -> ColumnType {
    use mysql_async::consts::ColumnType as CT;
    match t {
        CT::MYSQL_TYPE_TINY
        | CT::MYSQL_TYPE_SHORT
        | CT::MYSQL_TYPE_LONG
        | CT::MYSQL_TYPE_LONGLONG
        | CT::MYSQL_TYPE_INT24
        | CT::MYSQL_TYPE_YEAR
        | CT::MYSQL_TYPE_BIT => ColumnType::Int64,
        CT::MYSQL_TYPE_FLOAT | CT::MYSQL_TYPE_DOUBLE => ColumnType::Float64,
        CT::MYSQL_TYPE_TINY_BLOB
        | CT::MYSQL_TYPE_MEDIUM_BLOB
        | CT::MYSQL_TYPE_LONG_BLOB
        | CT::MYSQL_TYPE_BLOB => ColumnType::Text,
        _ => ColumnType::Text,
    }
}

fn push_mysql_value(slot: &mut ColumnData, row_idx: usize, val: &Value) {
    match slot {
        ColumnData::Int64(v) => {
            v.resize(row_idx + 1, None);
            v[row_idx] = match val {
                Value::NULL => None,
                Value::Int(n) => Some(*n),
                Value::UInt(u) => i64::try_from(*u).ok(),
                Value::Float(f) => Some(*f as i64),
                Value::Double(d) => Some(*d as i64),
                Value::Bytes(b) => std::str::from_utf8(b).ok().and_then(|s| s.trim().parse().ok()),
                _ => None,
            };
        }
        ColumnData::Float64(v) => {
            v.resize(row_idx + 1, None);
            v[row_idx] = match val {
                Value::NULL => None,
                Value::Float(f) => Some(f64::from(*f)),
                Value::Double(d) => Some(*d),
                Value::Int(n) => Some(*n as f64),
                Value::UInt(u) => Some(*u as f64),
                Value::Bytes(b) => std::str::from_utf8(b).ok().and_then(|s| s.trim().parse().ok()),
                _ => None,
            };
        }
        ColumnData::Bool(v) => {
            v.resize(row_idx + 1, None);
            v[row_idx] = match val {
                Value::NULL => None,
                Value::Int(n) => Some(*n != 0),
                Value::UInt(u) => Some(*u != 0),
                _ => None,
            };
        }
        ColumnData::Text(v) => {
            v.resize(row_idx + 1, None);
            v[row_idx] = format_mysql_value(val);
        }
        ColumnData::Bytes(v) => {
            v.resize(row_idx + 1, None);
            v[row_idx] = match val {
                Value::NULL => None,
                Value::Bytes(b) => Some(b.clone()),
                other => format_mysql_value(other).map(String::into_bytes),
            };
        }
    }
}

pub(crate) fn format_mysql_value(val: &Value) -> Option<String> {
    match val {
        Value::NULL => None,
        Value::Int(n) => Some(n.to_string()),
        Value::UInt(u) => Some(u.to_string()),
        Value::Float(f) => Some(f.to_string()),
        Value::Double(d) => Some(d.to_string()),
        Value::Bytes(b) => match String::from_utf8(b.clone()) {
            Ok(s) => Some(s),
            Err(_) => Some(format!("<{} bytes>", b.len())),
        },
        Value::Date(y, m, d, 0, 0, 0, 0) => Some(format!("{y:04}-{m:02}-{d:02}")),
        Value::Date(y, m, d, hh, mm, ss, us) => {
            if *us > 0 {
                Some(format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02}.{us:06}"))
            } else {
                Some(format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02}"))
            }
        }
        Value::Time(neg, d, h, m, s, us) => {
            let sign = if *neg { "-" } else { "" };
            let total_h = u32::from(*h) + (*d) * 24;
            if *us > 0 {
                Some(format!("{sign}{total_h:02}:{m:02}:{s:02}.{us:06}"))
            } else {
                Some(format!("{sign}{total_h:02}:{m:02}:{s:02}"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_mysql_values_including_dates_and_utf8() {
        assert_eq!(format_mysql_value(&Value::NULL), None);
        assert_eq!(format_mysql_value(&Value::Int(-42)).as_deref(), Some("-42"));
        assert_eq!(
            format_mysql_value(&Value::Date(2026, 12, 2, 0, 0, 0, 0)).as_deref(),
            Some("2026-12-02")
        );
        assert_eq!(
            format_mysql_value(&Value::Date(2026, 12, 2, 18, 5, 9, 0)).as_deref(),
            Some("2026-12-02 18:05:09")
        );
        assert_eq!(
            format_mysql_value(&Value::Time(false, 1, 2, 3, 4, 0)).as_deref(),
            Some("26:03:04")
        );
        assert_eq!(
            format_mysql_value(&Value::Bytes(b"hello".to_vec())).as_deref(),
            Some("hello")
        );
    }
}
