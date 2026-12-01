use rusqlite::types::ValueRef;
use zbase_core::{ColumnData, ColumnSchema, ColumnType, DbError, ResultSet};

/// Reads up to `max_rows` (unlimited if 0) from an executed SQLite statement and
/// move-packs cells into columnar buffers without cloning `Text` or `Bytes` allocations.
pub(crate) fn collect_result_set(
    stmt: &mut rusqlite::Statement<'_>,
    col_count: usize,
    max_rows: usize,
) -> Result<(ResultSet, bool), DbError> {
    let mut col_names = Vec::with_capacity(col_count);
    for idx in 0..col_count {
        let name = stmt
            .column_name(idx)
            .map_err(|e| DbError::Query(e.to_string()))?
            .to_string();
        col_names.push(name);
    }

    let mut raw_rows: Vec<Vec<OwnedCell>> = Vec::new();
    let mut truncated = false;
    let mut rows = stmt.query([]).map_err(|e| DbError::Query(e.to_string()))?;
    while let Some(row) = rows.next().map_err(|e| DbError::Query(e.to_string()))? {
        if max_rows > 0 && raw_rows.len() >= max_rows {
            truncated = true;
            break;
        }
        let mut cells = Vec::with_capacity(col_count);
        for idx in 0..col_count {
            let val = row.get_ref(idx).map_err(|e| DbError::Query(e.to_string()))?;
            cells.push(OwnedCell::from_ref(val));
        }
        raw_rows.push(cells);
    }

    let mut columns = Vec::with_capacity(col_count);
    let mut data = Vec::with_capacity(col_count);
    for (col_idx, name) in col_names.into_iter().enumerate() {
        let inferred = infer_col_type(&raw_rows, col_idx);
        columns.push(ColumnSchema {
            name,
            col_type: inferred,
        });
        data.push(pack_column(&mut raw_rows, col_idx, inferred));
    }

    Ok((ResultSet { columns, data }, truncated))
}

enum OwnedCell {
    Null,
    Int(i64),
    Float(f64),
    Text(String),
    Bytes(Vec<u8>),
}

impl OwnedCell {
    fn from_ref(v: ValueRef<'_>) -> Self {
        match v {
            ValueRef::Null => Self::Null,
            ValueRef::Integer(n) => Self::Int(n),
            ValueRef::Real(f) => Self::Float(f),
            ValueRef::Text(s) => Self::Text(String::from_utf8_lossy(s).into_owned()),
            ValueRef::Blob(b) => Self::Bytes(b.to_vec()),
        }
    }
}

fn infer_col_type(rows: &[Vec<OwnedCell>], col_idx: usize) -> ColumnType {
    let mut seen: Option<ColumnType> = None;
    for r in rows {
        let Some(cell) = r.get(col_idx) else {
            continue;
        };
        let t = match cell {
            OwnedCell::Null => continue,
            OwnedCell::Int(_) => ColumnType::Int64,
            OwnedCell::Float(_) => ColumnType::Float64,
            OwnedCell::Text(_) => ColumnType::Text,
            OwnedCell::Bytes(_) => ColumnType::Bytes,
        };
        match seen {
            None => seen = Some(t),
            Some(prev) if prev == t => {}
            Some(_) => return ColumnType::Text,
        }
    }
    seen.unwrap_or(ColumnType::Text)
}

fn take_cell(row: &mut [OwnedCell], col_idx: usize) -> OwnedCell {
    row.get_mut(col_idx)
        .map(|cell| std::mem::replace(cell, OwnedCell::Null))
        .unwrap_or(OwnedCell::Null)
}

fn pack_column(rows: &mut [Vec<OwnedCell>], col_idx: usize, col_type: ColumnType) -> ColumnData {
    match col_type {
        ColumnType::Int64 => ColumnData::Int64(
            rows.iter_mut()
                .map(|r| match take_cell(r, col_idx) {
                    OwnedCell::Int(n) => Some(n),
                    _ => None,
                })
                .collect(),
        ),
        ColumnType::Float64 => ColumnData::Float64(
            rows.iter_mut()
                .map(|r| match take_cell(r, col_idx) {
                    OwnedCell::Float(f) => Some(f),
                    _ => None,
                })
                .collect(),
        ),
        ColumnType::Bytes => ColumnData::Bytes(
            rows.iter_mut()
                .map(|r| match take_cell(r, col_idx) {
                    OwnedCell::Bytes(b) => Some(b),
                    _ => None,
                })
                .collect(),
        ),
        ColumnType::Bool | ColumnType::Text | ColumnType::Null => ColumnData::Text(
            rows.iter_mut()
                .map(|r| match take_cell(r, col_idx) {
                    OwnedCell::Null => None,
                    OwnedCell::Int(n) => Some(n.to_string()),
                    OwnedCell::Float(f) => Some(f.to_string()),
                    OwnedCell::Text(s) => Some(s),
                    OwnedCell::Bytes(b) => Some(format!("<{} bytes>", b.len())),
                })
                .collect(),
        ),
    }
}
