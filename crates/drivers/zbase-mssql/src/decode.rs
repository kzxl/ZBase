use tiberius::{Column, ColumnData, ColumnType as TibColType, Row};
use zbase_core::{ColumnData as CoreColData, ColumnSchema, ColumnType, DbError, ResultSet};

/// Converts a TDS metadata column list + buffered rows into columnar `zbase_core::ResultSet`.
pub fn rows_to_result_set(tib_cols: &[Column], rows: &[Row]) -> Result<ResultSet, DbError> {
    let mut columns = Vec::with_capacity(tib_cols.len());
    let mut data = Vec::with_capacity(tib_cols.len());

    for (col_idx, col) in tib_cols.iter().enumerate() {
        let core_type = map_column_type(col.column_type());
        columns.push(ColumnSchema {
            name: col.name().to_string(),
            col_type: core_type,
        });
        data.push(pack_column(rows, col_idx, core_type)?);
    }

    Ok(ResultSet { columns, data })
}

fn map_column_type(ct: TibColType) -> ColumnType {
    match ct {
        TibColType::Bit | TibColType::Bitn => ColumnType::Bool,
        TibColType::Int1 | TibColType::Int2 | TibColType::Int4 | TibColType::Int8 | TibColType::Intn => {
            ColumnType::Int64
        }
        TibColType::Float4 | TibColType::Float8 | TibColType::Floatn => ColumnType::Float64,
        TibColType::BigVarBin | TibColType::BigBinary | TibColType::Image => ColumnType::Bytes,
        TibColType::Null => ColumnType::Null,
        _ => ColumnType::Text,
    }
}

fn pack_column(rows: &[Row], col_idx: usize, core_type: ColumnType) -> Result<CoreColData, DbError> {
    match core_type {
        ColumnType::Bool => {
            let mut vec = Vec::with_capacity(rows.len());
            for row in rows {
                let val = match row.get_column_data(col_idx).map_err(map_tib_err)? {
                    ColumnData::Bit(b) => *b,
                    _ => None,
                };
                vec.push(val);
            }
            Ok(CoreColData::Bool(vec))
        }
        ColumnType::Int64 => {
            let mut vec = Vec::with_capacity(rows.len());
            for row in rows {
                let val = match row.get_column_data(col_idx).map_err(map_tib_err)? {
                    ColumnData::U8(v) => v.map(i64::from),
                    ColumnData::I16(v) => v.map(i64::from),
                    ColumnData::I32(v) => v.map(i64::from),
                    ColumnData::I64(v) => *v,
                    _ => None,
                };
                vec.push(val);
            }
            Ok(CoreColData::Int64(vec))
        }
        ColumnType::Float64 => {
            let mut vec = Vec::with_capacity(rows.len());
            for row in rows {
                let val = match row.get_column_data(col_idx).map_err(map_tib_err)? {
                    ColumnData::F32(v) => v.map(f64::from),
                    ColumnData::F64(v) => *v,
                    _ => None,
                };
                vec.push(val);
            }
            Ok(CoreColData::Float64(vec))
        }
        ColumnType::Bytes => {
            let mut vec = Vec::with_capacity(rows.len());
            for row in rows {
                let val = match row.get_column_data(col_idx).map_err(map_tib_err)? {
                    ColumnData::Binary(b) => b.as_ref().map(|bytes| bytes.to_vec()),
                    _ => None,
                };
                vec.push(val);
            }
            Ok(CoreColData::Bytes(vec))
        }
        ColumnType::Text | ColumnType::Null => {
            let mut vec = Vec::with_capacity(rows.len());
            for row in rows {
                vec.push(format_text_cell(row, col_idx)?);
            }
            Ok(CoreColData::Text(vec))
        }
    }
}

fn format_text_cell(row: &Row, col_idx: usize) -> Result<Option<String>, DbError> {
    let data = row.get_column_data(col_idx).map_err(map_tib_err)?;
    let text = match data {
        ColumnData::U8(v) => v.map(|n| n.to_string()),
        ColumnData::I16(v) => v.map(|n| n.to_string()),
        ColumnData::I32(v) => v.map(|n| n.to_string()),
        ColumnData::I64(v) => v.map(|n| n.to_string()),
        ColumnData::F32(v) => v.map(|f| f.to_string()),
        ColumnData::F64(v) => v.map(|f| f.to_string()),
        ColumnData::Bit(v) => v.map(|b| b.to_string()),
        ColumnData::String(s) => s.as_ref().map(|cow| cow.to_string()),
        ColumnData::Guid(g) => g.map(|u| u.to_string()),
        ColumnData::Binary(b) => b.as_ref().map(|bytes| format!("<{} bytes>", bytes.len())),
        ColumnData::Numeric(n) => n.map(|num| num.to_string()),
        ColumnData::Xml(x) => x.as_ref().map(|xml| xml.as_ref().to_string()),
        ColumnData::DateTime(_) | ColumnData::SmallDateTime(_) | ColumnData::DateTime2(_) => row
            .try_get::<chrono::NaiveDateTime, _>(col_idx)
            .map_err(map_tib_err)?
            .map(|dt| dt.format("%Y-%m-%d %H:%M:%S%.3f").to_string()),
        ColumnData::Date(_) => row
            .try_get::<chrono::NaiveDate, _>(col_idx)
            .map_err(map_tib_err)?
            .map(|d| d.format("%Y-%m-%d").to_string()),
        ColumnData::Time(_) => row
            .try_get::<chrono::NaiveTime, _>(col_idx)
            .map_err(map_tib_err)?
            .map(|t| t.format("%H:%M:%S%.3f").to_string()),
        ColumnData::DateTimeOffset(_) => row
            .try_get::<chrono::DateTime<chrono::FixedOffset>, _>(col_idx)
            .map_err(map_tib_err)?
            .map(|dto| dto.to_rfc3339()),
    };
    Ok(text)
}

pub(crate) fn map_tib_err(err: tiberius::error::Error) -> DbError {
    DbError::Query(err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_tiberius_rows_to_columnar_result_set() {
        let row1 = Row::builder()
            .column("Id", TibColType::Int4, ColumnData::I32(Some(10)))
            .column(
                "Code",
                TibColType::NVarchar,
                ColumnData::String(Some("INV-10".into())),
            )
            .column("Active", TibColType::Bit, ColumnData::Bit(Some(true)))
            .build();
        let row2 = Row::builder()
            .column("Id", TibColType::Int4, ColumnData::I32(None))
            .column("Code", TibColType::NVarchar, ColumnData::String(None))
            .column("Active", TibColType::Bit, ColumnData::Bit(Some(false)))
            .build();

        let cols = row1.columns().to_vec();
        let rs = rows_to_result_set(&cols, &[row1, row2]).expect("decode rows");
        assert_eq!(rs.column_count(), 3);
        assert_eq!(rs.row_count(), 2);
        assert_eq!(rs.format_cell(0, 0), "10");
        assert_eq!(rs.format_cell(0, 1), "INV-10");
        assert_eq!(rs.format_cell(0, 2), "true");
        assert_eq!(rs.format_cell(1, 0), "NULL");
        assert_eq!(rs.format_cell(1, 1), "NULL");
        assert_eq!(rs.format_cell(1, 2), "false");
    }
}
