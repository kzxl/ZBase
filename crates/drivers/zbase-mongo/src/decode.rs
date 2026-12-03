use mongodb::bson::{Bson, Document};
use std::collections::HashMap;
use zbase_core::{
    BoolColumn, BytesColumn, ColumnData, ColumnSchema, ColumnType, DbError, Float64Column,
    Int64Column, ResultSet, TextColumn,
};

pub fn map_mongo_err(err: mongodb::error::Error) -> DbError {
    DbError::Query(err.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InferredType {
    Null,
    Int64,
    Float64,
    Bool,
    Bytes,
    Text,
}

impl InferredType {
    fn merge(self, other: Self) -> Self {
        match (self, other) {
            (Self::Null, x) | (x, Self::Null) => x,
            (a, b) if a == b => a,
            (Self::Int64, Self::Float64) | (Self::Float64, Self::Int64) => Self::Float64,
            _ => Self::Text,
        }
    }

    fn to_column_type(self) -> ColumnType {
        match self {
            Self::Null | Self::Text => ColumnType::Text,
            Self::Int64 => ColumnType::Int64,
            Self::Float64 => ColumnType::Float64,
            Self::Bool => ColumnType::Bool,
            Self::Bytes => ColumnType::Bytes,
        }
    }
}

fn bson_inferred_type(val: &Bson) -> InferredType {
    match val {
        Bson::Null | Bson::Undefined => InferredType::Null,
        Bson::Int32(_) | Bson::Int64(_) => InferredType::Int64,
        Bson::Double(_) => InferredType::Float64,
        Bson::Boolean(_) => InferredType::Bool,
        Bson::Binary(_) => InferredType::Bytes,
        _ => InferredType::Text,
    }
}

pub fn format_bson_scalar(val: &Bson) -> Option<String> {
    match val {
        Bson::Null | Bson::Undefined => None,
        Bson::String(s) => Some(s.clone()),
        Bson::Int32(n) => Some(n.to_string()),
        Bson::Int64(n) => Some(n.to_string()),
        Bson::Double(f) => Some(f.to_string()),
        Bson::Boolean(b) => Some(if *b { "true" } else { "false" }.to_string()),
        Bson::ObjectId(oid) => Some(oid.to_hex()),
        Bson::DateTime(dt) => Some(
            dt.try_to_rfc3339_string()
                .unwrap_or_else(|_| dt.timestamp_millis().to_string()),
        ),
        Bson::Decimal128(d) => Some(d.to_string()),
        Bson::Document(d) => Some(
            serde_json::to_string(d).unwrap_or_else(|_| format!("{d:?}")),
        ),
        Bson::Array(arr) => Some(
            serde_json::to_string(arr).unwrap_or_else(|_| format!("{arr:?}")),
        ),
        Bson::Binary(bin) => Some(format!("<{} bytes>", bin.bytes.len())),
        Bson::RegularExpression(re) => Some(format!("/{}/{}", re.pattern, re.options)),
        Bson::Timestamp(ts) => Some(format!("Timestamp({}, {})", ts.time, ts.increment)),
        other => Some(other.to_string()),
    }
}

pub fn infer_schema_from_docs(docs: &[Document]) -> Vec<ColumnSchema> {
    let mut order: Vec<String> = Vec::new();
    let mut types: HashMap<String, InferredType> = HashMap::new();
    let mut has_id = false;

    for doc in docs {
        for (k, v) in doc {
            if k == "_id" {
                has_id = true;
            }
            let inf = bson_inferred_type(v);
            types
                .entry(k.clone())
                .and_modify(|cur| *cur = cur.merge(inf))
                .or_insert_with(|| {
                    if k != "_id" {
                        order.push(k.clone());
                    }
                    inf
                });
        }
    }

    let mut cols = Vec::with_capacity(order.len() + usize::from(has_id));
    if has_id {
        let ct = types
            .get("_id")
            .copied()
            .unwrap_or(InferredType::Text)
            .to_column_type();
        cols.push(ColumnSchema {
            name: "_id".into(),
            col_type: ct,
        });
    }
    for name in order {
        let ct = types
            .get(&name)
            .copied()
            .unwrap_or(InferredType::Text)
            .to_column_type();
        cols.push(ColumnSchema { name, col_type: ct });
    }
    cols
}

pub fn documents_to_result_set(docs: &[Document]) -> ResultSet {
    if docs.is_empty() {
        return ResultSet::default();
    }
    let cols = infer_schema_from_docs(docs);
    build_result_set_with_schema(&cols, docs)
}

pub fn build_result_set_with_schema(cols: &[ColumnSchema], docs: &[Document]) -> ResultSet {
    let mut data = Vec::with_capacity(cols.len());
    for schema in cols {
        let col_data = match schema.col_type {
            ColumnType::Int64 => {
                let mut col = Int64Column::with_capacity(docs.len());
                for doc in docs {
                    col.push(doc.get(&schema.name).and_then(bson_as_i64));
                }
                ColumnData::Int64(col)
            }
            ColumnType::Float64 => {
                let mut col = Float64Column::with_capacity(docs.len());
                for doc in docs {
                    col.push(doc.get(&schema.name).and_then(bson_as_f64));
                }
                ColumnData::Float64(col)
            }
            ColumnType::Bool => {
                let mut col = BoolColumn::with_capacity(docs.len());
                for doc in docs {
                    col.push(doc.get(&schema.name).and_then(Bson::as_bool));
                }
                ColumnData::Bool(col)
            }
            ColumnType::Bytes => {
                let mut col = BytesColumn::with_capacity(docs.len(), 16);
                for doc in docs {
                    let bytes = match doc.get(&schema.name) {
                        Some(Bson::Binary(bin)) => Some(bin.bytes.as_slice()),
                        _ => None,
                    };
                    col.push_bytes(bytes);
                }
                ColumnData::Bytes(col)
            }
            ColumnType::Text | ColumnType::Null => {
                let mut col = TextColumn::with_capacity(docs.len(), 24);
                for doc in docs {
                    let s = doc.get(&schema.name).and_then(format_bson_scalar);
                    col.push_str(s.as_deref());
                }
                ColumnData::Text(col)
            }
        };
        data.push(col_data);
    }
    ResultSet {
        columns: cols.to_vec(),
        data,
    }
}

/// Locks column schema on chunk 0 so streaming chunks match `SpilledColumnStore` and `merge_result_chunks`.
pub struct FixedSchemaResultBuilder {
    schema: Option<Vec<ColumnSchema>>,
    pending: Vec<Document>,
}

impl FixedSchemaResultBuilder {
    pub fn new() -> Self {
        Self {
            schema: None,
            pending: Vec::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.pending.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    pub fn push(&mut self, doc: Document) {
        self.pending.push(doc);
    }

    pub fn take_chunk(&mut self) -> ResultSet {
        let docs = std::mem::take(&mut self.pending);
        if self.schema.is_none() && !docs.is_empty() {
            self.schema = Some(infer_schema_from_docs(&docs));
        }
        match &self.schema {
            Some(cols) => build_result_set_with_schema(cols, &docs),
            None => ResultSet::default(),
        }
    }

    pub fn finish(mut self) -> ResultSet {
        self.take_chunk()
    }
}

impl Default for FixedSchemaResultBuilder {
    fn default() -> Self {
        Self::new()
    }
}

pub fn single_i64_result_set(col_name: &str, value: i64) -> ResultSet {
    ResultSet {
        columns: vec![ColumnSchema {
            name: col_name.to_string(),
            col_type: ColumnType::Int64,
        }],
        data: vec![ColumnData::from_i64(vec![Some(value)])],
    }
}

pub fn write_ack_result_set(operation: &str, matched: u64, modified: u64) -> ResultSet {
    ResultSet {
        columns: vec![
            ColumnSchema { name: "operation".into(), col_type: ColumnType::Text },
            ColumnSchema { name: "matched".into(), col_type: ColumnType::Int64 },
            ColumnSchema { name: "affected".into(), col_type: ColumnType::Int64 },
        ],
        data: vec![
            ColumnData::from_text(vec![Some(operation.to_string())]),
            ColumnData::from_i64(vec![Some(matched as i64)]),
            ColumnData::from_i64(vec![Some(modified as i64)]),
        ],
    }
}

fn bson_as_i64(val: &Bson) -> Option<i64> {
    match val {
        Bson::Int32(n) => Some(i64::from(*n)),
        Bson::Int64(n) => Some(*n),
        _ => None,
    }
}

fn bson_as_f64(val: &Bson) -> Option<f64> {
    match val {
        Bson::Double(f) => Some(*f),
        Bson::Int32(n) => Some(f64::from(*n)),
        Bson::Int64(n) => Some(*n as f64),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mongodb::bson::{doc, oid::ObjectId};

    #[test]
    fn infers_schema_widens_numeric_and_streams_fixed_schema() {
        let oid = ObjectId::new();
        let d1 = doc! { "_id": oid, "qty": 2_i32, "meta": { "tag": "vip" } };
        let d2 = doc! { "_id": oid, "qty": 3.5_f64, "active": true };

        let rs = documents_to_result_set(&[d1.clone(), d2.clone()]);
        assert_eq!(rs.columns[0].name, "_id");
        assert_eq!(rs.columns[1].name, "qty");
        assert_eq!(rs.columns[1].col_type, ColumnType::Float64);
        assert_eq!(rs.row_count(), 2);
        assert!(rs.format_cell(0, 2).contains("vip"));
        assert_eq!(rs.format_cell(0, 3), "NULL");
        assert_eq!(rs.format_cell(1, 3), "true");

        let mut builder = FixedSchemaResultBuilder::new();
        builder.push(d1);
        let c1 = builder.take_chunk();
        builder.push(d2);
        let c2 = builder.finish();
        assert_eq!(c1.columns, c2.columns);
    }
}
