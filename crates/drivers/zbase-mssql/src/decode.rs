use mssql_rs::{Column, ColumnType as MsColType, ColumnValues, Row};
use zbase_core::{
    BytesColumn, ColumnData as CoreColData, ColumnSchema, ColumnType, DbError, Float64Column,
    Int64Column, ResultSet, TextColumn,
};

/// Streaming columnar result builder avoiding intermediate `Vec<Row>` buffering.
pub struct ColumnarResultBuilder {
    columns: Vec<ColumnSchema>,
    data: Vec<CoreColData>,
}

impl ColumnarResultBuilder {
    pub fn new(ms_cols: &[Column]) -> Self {
        let mut columns = Vec::with_capacity(ms_cols.len());
        let mut data = Vec::with_capacity(ms_cols.len());
        for col in ms_cols {
            let core_type = map_column_type(col.column_type());
            columns.push(ColumnSchema {
                name: col.name().to_string(),
                col_type: core_type,
            });
            data.push(CoreColData::empty_for_type(core_type));
        }
        Self { columns, data }
    }

    pub fn push_row(&mut self, row: &Row) {
        for (col_idx, col_data) in self.data.iter_mut().enumerate() {
            match col_data {
                CoreColData::Bool(vec) => vec.push(match row.raw_value(col_idx) {
                    Some(ColumnValues::Bit(b)) => Some(*b),
                    _ => None,
                }),
                CoreColData::Int64(col) => col.push(match row.raw_value(col_idx) {
                    Some(ColumnValues::TinyInt(v)) => Some(i64::from(*v)),
                    Some(ColumnValues::SmallInt(v)) => Some(i64::from(*v)),
                    Some(ColumnValues::Int(v)) => Some(i64::from(*v)),
                    Some(ColumnValues::BigInt(v)) => Some(*v),
                    _ => None,
                }),
                CoreColData::Float64(col) => col.push(match row.raw_value(col_idx) {
                    Some(ColumnValues::Real(v)) => Some(f64::from(*v)),
                    Some(ColumnValues::Float(v)) => Some(*v),
                    _ => None,
                }),
                CoreColData::Bytes(col) => col.push_bytes(match row.raw_value(col_idx) {
                    Some(ColumnValues::Bytes(b)) => Some(b.as_slice()),
                    _ => None,
                }),
                CoreColData::Text(col) => col.push(format_row_cell(row, col_idx)),
            }
        }
    }

    pub fn row_count(&self) -> usize {
        self.data.first().map(CoreColData::len).unwrap_or(0)
    }

    pub fn take_chunk(&mut self) -> ResultSet {
        let mut next_data = Vec::with_capacity(self.columns.len());
        for s in &self.columns {
            next_data.push(CoreColData::empty_for_type(s.col_type));
        }
        let chunk_data = std::mem::replace(&mut self.data, next_data);
        let mut rs = ResultSet {
            columns: self.columns.clone(),
            data: chunk_data,
        };
        rs.shrink_to_fit();
        rs
    }

    pub fn finish(self) -> ResultSet {
        let _ = (
            Int64Column::new,
            Float64Column::new,
            TextColumn::new,
            BytesColumn::new,
        );
        let mut rs = ResultSet {
            columns: self.columns,
            data: self.data,
        };
        rs.shrink_to_fit();
        rs
    }
}

/// Converts `mssql-rs` metadata + buffered rows into columnar `zbase_core::ResultSet`.
pub fn rows_to_result_set(ms_cols: &[Column], rows: &[Row]) -> Result<ResultSet, DbError> {
    let mut builder = ColumnarResultBuilder::new(ms_cols);
    for row in rows {
        builder.push_row(row);
    }
    Ok(builder.finish())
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

    #[test]
    fn empty_columnar_builder_finishes_empty_result_set() {
        let rs = ColumnarResultBuilder::new(&[]).finish();
        assert_eq!(rs.column_count(), 0);
        assert_eq!(rs.row_count(), 0);
    }
}
