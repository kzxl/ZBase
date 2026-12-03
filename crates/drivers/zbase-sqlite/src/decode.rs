use rusqlite::types::ValueRef;
use zbase_core::{
    BytesColumn, ColumnData, ColumnSchema, ColumnType, DbError, Float64Column, Int64Column,
    ResultSet, TextColumn,
};

enum DynamicColumnBuilder {
    Unknown(usize),
    Int64(Int64Column),
    Float64(Float64Column),
    Bytes(BytesColumn),
    Text(TextColumn),
}

impl DynamicColumnBuilder {
    fn push(&mut self, val: ValueRef<'_>) {
        match (self, val) {
            (Self::Unknown(nulls), ValueRef::Null) => {
                *nulls += 1;
            }
            (slot @ Self::Unknown(_), ValueRef::Integer(n)) => {
                let nulls = match slot {
                    Self::Unknown(k) => *k,
                    _ => 0,
                };
                let mut col = Int64Column::with_capacity(nulls + 1);
                for _ in 0..nulls {
                    col.push(None);
                }
                col.push(Some(n));
                *slot = Self::Int64(col);
            }
            (slot @ Self::Unknown(_), ValueRef::Real(f)) => {
                let nulls = match slot {
                    Self::Unknown(k) => *k,
                    _ => 0,
                };
                let mut col = Float64Column::with_capacity(nulls + 1);
                for _ in 0..nulls {
                    col.push(None);
                }
                col.push(Some(f));
                *slot = Self::Float64(col);
            }
            (slot @ Self::Unknown(_), ValueRef::Blob(b)) => {
                let nulls = match slot {
                    Self::Unknown(k) => *k,
                    _ => 0,
                };
                let mut col = BytesColumn::with_capacity(nulls + 1, b.len().max(8));
                for _ in 0..nulls {
                    col.push_bytes(None);
                }
                col.push_bytes(Some(b));
                *slot = Self::Bytes(col);
            }
            (slot @ Self::Unknown(_), ValueRef::Text(s)) => {
                let nulls = match slot {
                    Self::Unknown(k) => *k,
                    _ => 0,
                };
                let text = String::from_utf8_lossy(s);
                let mut col = TextColumn::with_capacity(nulls + 1, text.len().max(12));
                for _ in 0..nulls {
                    col.push_str(None);
                }
                col.push_str(Some(text.as_ref()));
                *slot = Self::Text(col);
            }
            (Self::Int64(col), ValueRef::Null) => col.push(None),
            (Self::Int64(col), ValueRef::Integer(n)) => col.push(Some(n)),
            (slot @ Self::Int64(_), other) => {
                let mut text_col = match slot {
                    Self::Int64(col) => {
                        let mut out = TextColumn::with_capacity(col.len() + 1, 12);
                        for i in 0..col.len() {
                            match col.get(i) {
                                Some(n) => out.push_str(Some(&n.to_string())),
                                None => out.push_str(None),
                            }
                        }
                        out
                    }
                    _ => TextColumn::new(),
                };
                push_value_as_text(&mut text_col, other);
                *slot = Self::Text(text_col);
            }
            (Self::Float64(col), ValueRef::Null) => col.push(None),
            (Self::Float64(col), ValueRef::Real(f)) => col.push(Some(f)),
            (slot @ Self::Float64(_), other) => {
                let mut text_col = match slot {
                    Self::Float64(col) => {
                        let mut out = TextColumn::with_capacity(col.len() + 1, 16);
                        for i in 0..col.len() {
                            match col.get(i) {
                                Some(f) => out.push_str(Some(&f.to_string())),
                                None => out.push_str(None),
                            }
                        }
                        out
                    }
                    _ => TextColumn::new(),
                };
                push_value_as_text(&mut text_col, other);
                *slot = Self::Text(text_col);
            }
            (Self::Bytes(col), ValueRef::Null) => col.push_bytes(None),
            (Self::Bytes(col), ValueRef::Blob(b)) => col.push_bytes(Some(b)),
            (slot @ Self::Bytes(_), other) => {
                let mut text_col = match slot {
                    Self::Bytes(col) => {
                        let mut out = TextColumn::with_capacity(col.len() + 1, 16);
                        for i in 0..col.len() {
                            match col.get(i) {
                                Some(b) => out.push_str(Some(&format!("<{} bytes>", b.len()))),
                                None => out.push_str(None),
                            }
                        }
                        out
                    }
                    _ => TextColumn::new(),
                };
                push_value_as_text(&mut text_col, other);
                *slot = Self::Text(text_col);
            }
            (Self::Text(col), other) => push_value_as_text(col, other),
        }
    }

    fn finish(self) -> (ColumnType, ColumnData) {
        match self {
            Self::Unknown(nulls) => {
                let mut col = TextColumn::with_capacity(nulls, 0);
                for _ in 0..nulls {
                    col.push_str(None);
                }
                col.shrink_to_fit();
                (ColumnType::Text, ColumnData::Text(col))
            }
            Self::Int64(mut col) => {
                col.shrink_to_fit();
                (ColumnType::Int64, ColumnData::Int64(col))
            }
            Self::Float64(mut col) => {
                col.shrink_to_fit();
                (ColumnType::Float64, ColumnData::Float64(col))
            }
            Self::Bytes(mut col) => {
                col.shrink_to_fit();
                (ColumnType::Bytes, ColumnData::Bytes(col))
            }
            Self::Text(mut col) => {
                col.shrink_to_fit();
                (ColumnType::Text, ColumnData::Text(col))
            }
        }
    }
}

fn push_value_as_text(col: &mut TextColumn, val: ValueRef<'_>) {
    match val {
        ValueRef::Null => col.push_str(None),
        ValueRef::Integer(n) => col.push_str(Some(&n.to_string())),
        ValueRef::Real(f) => col.push_str(Some(&f.to_string())),
        ValueRef::Text(s) => col.push_str(Some(String::from_utf8_lossy(s).as_ref())),
        ValueRef::Blob(b) => col.push_str(Some(&format!("<{} bytes>", b.len()))),
    }
}

/// Streams up to `max_rows` (unlimited if 0) from an executed SQLite statement directly into
/// compact columnar buffers without intermediate row-matrix allocation.
pub(crate) fn collect_result_set(
    stmt: &mut rusqlite::Statement<'_>,
    col_count: usize,
    max_rows: usize,
) -> Result<(ResultSet, bool), DbError> {
    let mut col_names = Vec::with_capacity(col_count);
    let mut builders = Vec::with_capacity(col_count);
    for idx in 0..col_count {
        let name = stmt
            .column_name(idx)
            .map_err(|e| DbError::Query(e.to_string()))?
            .to_string();
        col_names.push(name);
        builders.push(DynamicColumnBuilder::Unknown(0));
    }

    let mut row_count = 0usize;
    let mut truncated = false;
    let mut rows = stmt.query([]).map_err(|e| DbError::Query(e.to_string()))?;
    while let Some(row) = rows.next().map_err(|e| DbError::Query(e.to_string()))? {
        if max_rows > 0 && row_count >= max_rows {
            truncated = true;
            break;
        }
        for (idx, builder) in builders.iter_mut().enumerate() {
            let val = row.get_ref(idx).map_err(|e| DbError::Query(e.to_string()))?;
            builder.push(val);
        }
        row_count += 1;
    }

    let mut columns = Vec::with_capacity(col_count);
    let mut data = Vec::with_capacity(col_count);
    for (name, builder) in col_names.into_iter().zip(builders) {
        let (col_type, col_data) = builder.finish();
        columns.push(ColumnSchema { name, col_type });
        data.push(col_data);
    }

    Ok((ResultSet { columns, data }, truncated))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streams_null_prefixes_typed_columns_and_mixed_promotion() {
        let mut int_b = DynamicColumnBuilder::Unknown(0);
        int_b.push(ValueRef::Null);
        int_b.push(ValueRef::Null);
        int_b.push(ValueRef::Integer(42));
        let (ct, cd) = int_b.finish();
        assert_eq!(ct, ColumnType::Int64);
        assert_eq!(cd.get_i64(0), None);
        assert_eq!(cd.get_i64(1), None);
        assert_eq!(cd.get_i64(2), Some(42));

        let mut mixed_b = DynamicColumnBuilder::Unknown(0);
        mixed_b.push(ValueRef::Integer(10));
        mixed_b.push(ValueRef::Text(b"ten"));
        let (ct2, cd2) = mixed_b.finish();
        assert_eq!(ct2, ColumnType::Text);
        assert_eq!(cd2.get_str(0), Some("10"));
        assert_eq!(cd2.get_str(1), Some("ten"));
    }
}
