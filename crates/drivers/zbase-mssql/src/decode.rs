use mssql_rs::{Column, ColumnType as MsColType, ColumnValues, Row};
use zbase_core::{ColumnData as CoreColData, ColumnSchema, ColumnType, DbError, ResultSet};

/// Converts `mssql-rs` metadata + buffered rows into columnar `zbase_core::ResultSet`.
pub fn rows_to_result_set(ms_cols: &[Column], rows: &[Row]) -> Result<ResultSet, DbError> {
    let mut columns = Vec::with_capacity(ms_cols.len());
    let mut data = Vec::with_capacity(ms_cols.len());

    for (col_idx, col) in ms_cols.iter().enumerate() {
        let core_type = map_column_type(col.column_type());
        columns.push(ColumnSchema {
            name: col.name().to_string(),
            col_type: core_type,
        });
        data.push(pack_column(rows, col_idx, core_type));
    }

    Ok(ResultSet { columns, data })
}

fn map_column_type(ct: MsColType) -> ColumnType {
    match ct {
        MsColType::Bit => ColumnType::Bool,
        MsColType::Int1 | MsColType::Int2 | MsColType::Int4 | MsColType::Int8 => ColumnType::Int64,
        MsColType::Float4 | MsColType::Float8 => ColumnType::Float64,
        MsColType::Binary
        | MsColType::VarBinary
        | MsColType::Image
        | MsColType::BigVarBin
        | MsColType::Geography
        | MsColType::Geometry
        | MsColType::Udt => ColumnType::Bytes,
        MsColType::Null => ColumnType::Null,
        _ => ColumnType::Text,
    }
}

fn pack_column(rows: &[Row], col_idx: usize, core_type: ColumnType) -> CoreColData {
    match core_type {
        ColumnType::Bool => CoreColData::Bool(
            rows.iter()
                .map(|r| match r.raw_value(col_idx) {
                    Some(ColumnValues::Bit(b)) => Some(*b),
                    _ => None,
                })
                .collect(),
        ),
        ColumnType::Int64 => CoreColData::Int64(
            rows.iter()
                .map(|r| match r.raw_value(col_idx) {
                    Some(ColumnValues::TinyInt(v)) => Some(i64::from(*v)),
                    Some(ColumnValues::SmallInt(v)) => Some(i64::from(*v)),
                    Some(ColumnValues::Int(v)) => Some(i64::from(*v)),
                    Some(ColumnValues::BigInt(v)) => Some(*v),
                    _ => None,
                })
                .collect(),
        ),
        ColumnType::Float64 => CoreColData::Float64(
            rows.iter()
                .map(|r| match r.raw_value(col_idx) {
                    Some(ColumnValues::Real(v)) => Some(f64::from(*v)),
                    Some(ColumnValues::Float(v)) => Some(*v),
                    _ => None,
                })
                .collect(),
        ),
        ColumnType::Bytes => CoreColData::Bytes(
            rows.iter()
                .map(|r| match r.raw_value(col_idx) {
                    Some(ColumnValues::Bytes(b)) => Some(b.clone()),
                    _ => None,
                })
                .collect(),
        ),
        ColumnType::Text | ColumnType::Null => CoreColData::Text(
            rows.iter()
                .map(|r| format_row_cell(r, col_idx))
                .collect(),
        ),
    }
}

fn format_row_cell(row: &Row, col_idx: usize) -> Option<String> {
    let val = row.raw_value(col_idx)?;
    match val {
        ColumnValues::Null => None,
        ColumnValues::Decimal(_)
        | ColumnValues::Numeric(_)
        | ColumnValues::Money(_)
        | ColumnValues::SmallMoney(_) => row
            .try_get::<rust_decimal::Decimal, _>(col_idx)
            .ok()
            .flatten()
            .map(|d| d.to_string()),
        ColumnValues::Date(_) => row
            .try_get::<chrono::NaiveDate, _>(col_idx)
            .ok()
            .flatten()
            .map(|d| d.format("%Y-%m-%d").to_string()),
        ColumnValues::Time(_) => row
            .try_get::<chrono::NaiveTime, _>(col_idx)
            .ok()
            .flatten()
            .map(|t| t.format("%H:%M:%S%.3f").to_string()),
        ColumnValues::DateTime(_)
        | ColumnValues::DateTime2(_)
        | ColumnValues::SmallDateTime(_) => row
            .try_get::<chrono::NaiveDateTime, _>(col_idx)
            .ok()
            .flatten()
            .map(|dt| dt.format("%Y-%m-%d %H:%M:%S%.3f").to_string()),
        ColumnValues::DateTimeOffset(_) => row
            .try_get::<chrono::DateTime<chrono::FixedOffset>, _>(col_idx)
            .ok()
            .flatten()
            .map(|dto| dto.to_rfc3339()),
        other => format_column_value(other),
    }
}

/// Formats standalone `mssql_rs::ColumnValues` variants into display strings (`None` for SQL `NULL`).
pub fn format_column_value(val: &ColumnValues) -> Option<String> {
    match val {
        ColumnValues::Null => None,
        ColumnValues::TinyInt(v) => Some(v.to_string()),
        ColumnValues::SmallInt(v) => Some(v.to_string()),
        ColumnValues::Int(v) => Some(v.to_string()),
        ColumnValues::BigInt(v) => Some(v.to_string()),
        ColumnValues::Real(v) => Some(v.to_string()),
        ColumnValues::Float(v) => Some(v.to_string()),
        ColumnValues::Bit(b) => Some(b.to_string()),
        ColumnValues::String(s) => Some(s.to_utf8_string()),
        ColumnValues::Xml(x) => Some(x.as_string()),
        ColumnValues::Json(j) => Some(j.as_string()),
        ColumnValues::Uuid(u) => Some(u.to_string()),
        ColumnValues::Bytes(b) => Some(format!("<{} bytes>", b.len())),
        ColumnValues::Vector(v) => Some(format!("<vector:{:?}>", v.base_type)),
        ColumnValues::Decimal(d) | ColumnValues::Numeric(d) => Some(format!(
            "{}{}e-{}",
            if d.is_positive { "" } else { "-" },
            d.magnitude(),
            d.scale
        )),
        ColumnValues::SmallMoney(m) => Some(rust_decimal::Decimal::new(m.int_val as i64, 4).to_string()),
        ColumnValues::Money(m) => {
            let low = u32::from_ne_bytes(m.lsb_part.to_ne_bytes());
            let raw = (i64::from(m.msb_part) << 32) | i64::from(low);
            Some(rust_decimal::Decimal::new(raw, 4).to_string())
        }
        ColumnValues::Date(_)
        | ColumnValues::Time(_)
        | ColumnValues::DateTime(_)
        | ColumnValues::DateTime2(_)
        | ColumnValues::SmallDateTime(_)
        | ColumnValues::DateTimeOffset(_) => Some("<datetime>".to_string()),
    }
}

pub(crate) fn map_ms_err(err: mssql_rs::Error) -> DbError {
    DbError::Query(err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_mssql_column_values_and_null() {
        assert_eq!(format_column_value(&ColumnValues::Null), None);
        assert_eq!(format_column_value(&ColumnValues::Int(42)), Some("42".into()));
        assert_eq!(format_column_value(&ColumnValues::Bit(true)), Some("true".into()));
        assert_eq!(
            format_column_value(&ColumnValues::Float(12.5)),
            Some("12.5".into())
        );
        assert_eq!(
            format_column_value(&ColumnValues::Bytes(vec![1, 2, 3])),
            Some("<3 bytes>".into())
        );
    }
}
