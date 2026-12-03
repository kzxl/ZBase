use tokio_postgres::types::Type;
use tokio_postgres::{Column, Row};
use zbase_core::{ColumnData, ColumnSchema, ColumnType, DbError, ResultSet};

pub(crate) fn map_pg_err(err: tokio_postgres::Error) -> DbError {
    DbError::Query(err.to_string())
}

pub(crate) fn map_pg_type(ty: &Type) -> ColumnType {
    match *ty {
        Type::INT2 | Type::INT4 | Type::INT8 | Type::OID => ColumnType::Int64,
        Type::FLOAT4 | Type::FLOAT8 => ColumnType::Float64,
        Type::BOOL => ColumnType::Bool,
        Type::BYTEA => ColumnType::Bytes,
        _ => ColumnType::Text,
    }
}

pub(crate) struct ColumnarResultBuilder {
    schemas: Vec<ColumnSchema>,
    data: Vec<ColumnData>,
    col_types: Vec<Type>,
    rows: usize,
}

impl ColumnarResultBuilder {
    pub(crate) fn new(cols: &[Column]) -> Self {
        let mut schemas = Vec::with_capacity(cols.len());
        let mut data = Vec::with_capacity(cols.len());
        let mut col_types = Vec::with_capacity(cols.len());
        for c in cols {
            let col_type = map_pg_type(c.type_());
            schemas.push(ColumnSchema {
                name: c.name().to_string(),
                col_type,
            });
            data.push(ColumnData::empty_for_type(col_type));
            col_types.push(c.type_().clone());
        }
        Self {
            schemas,
            data,
            col_types,
            rows: 0,
        }
    }

    pub(crate) fn row_count(&self) -> usize {
        self.rows
    }

    pub(crate) fn push_row(&mut self, row: &Row) {
        for (idx, col_buf) in self.data.iter_mut().enumerate() {
            let ty = &self.col_types[idx];
            match col_buf {
                ColumnData::Int64(v) => v.push(read_pg_int(row, idx, ty)),
                ColumnData::Float64(v) => v.push(read_pg_float(row, idx, ty)),
                ColumnData::Bool(v) => v.push(row.try_get::<_, Option<bool>>(idx).ok().flatten()),
                ColumnData::Bytes(v) => {
                    v.push(row.try_get::<_, Option<Vec<u8>>>(idx).ok().flatten())
                }
                ColumnData::Text(v) => v.push(read_pg_text(row, idx, ty)),
            }
        }
        self.rows += 1;
    }

    pub(crate) fn take_chunk(&mut self) -> ResultSet {
        let mut next_data = Vec::with_capacity(self.schemas.len());
        for s in &self.schemas {
            next_data.push(ColumnData::empty_for_type(s.col_type));
        }
        let chunk_data = std::mem::replace(&mut self.data, next_data);
        self.rows = 0;
        let mut rs = ResultSet {
            columns: self.schemas.clone(),
            data: chunk_data,
        };
        rs.shrink_to_fit();
        rs
    }

    pub(crate) fn finish(self) -> ResultSet {
        let mut rs = ResultSet {
            columns: self.schemas,
            data: self.data,
        };
        rs.shrink_to_fit();
        rs
    }
}

fn read_pg_int(row: &Row, idx: usize, ty: &Type) -> Option<i64> {
    match *ty {
        Type::INT2 => row.try_get::<_, Option<i16>>(idx).ok().flatten().map(i64::from),
        Type::INT4 => row.try_get::<_, Option<i32>>(idx).ok().flatten().map(i64::from),
        Type::INT8 => row.try_get::<_, Option<i64>>(idx).ok().flatten(),
        Type::OID => row.try_get::<_, Option<u32>>(idx).ok().flatten().map(i64::from),
        _ => None,
    }
}

fn read_pg_float(row: &Row, idx: usize, ty: &Type) -> Option<f64> {
    match *ty {
        Type::FLOAT4 => row.try_get::<_, Option<f32>>(idx).ok().flatten().map(f64::from),
        Type::FLOAT8 => row.try_get::<_, Option<f64>>(idx).ok().flatten(),
        _ => None,
    }
}

fn read_pg_text(row: &Row, idx: usize, _ty: &Type) -> Option<String> {
    if let Ok(opt) = row.try_get::<_, Option<String>>(idx) {
        return opt;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_postgres_types_to_column_types() {
        assert_eq!(map_pg_type(&Type::INT2), ColumnType::Int64);
        assert_eq!(map_pg_type(&Type::INT4), ColumnType::Int64);
        assert_eq!(map_pg_type(&Type::INT8), ColumnType::Int64);
        assert_eq!(map_pg_type(&Type::FLOAT4), ColumnType::Float64);
        assert_eq!(map_pg_type(&Type::FLOAT8), ColumnType::Float64);
        assert_eq!(map_pg_type(&Type::BOOL), ColumnType::Bool);
        assert_eq!(map_pg_type(&Type::BYTEA), ColumnType::Bytes);
        assert_eq!(map_pg_type(&Type::TEXT), ColumnType::Text);
        assert_eq!(map_pg_type(&Type::NUMERIC), ColumnType::Text);
    }
}
