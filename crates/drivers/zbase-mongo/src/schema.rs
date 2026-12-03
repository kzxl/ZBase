use crate::decode::map_mongo_err;
use crate::session::MongoSession;
use futures_util::TryStreamExt;
use mongodb::bson::{Bson, Document};
use std::collections::{BTreeSet, HashMap};
use zbase_core::{DbError, TableColumnInfo, TableIndexInfo, TableSchemaInfo};

/// Infers collection field schema by sampling up to 100 documents and lists indexes.
pub fn inspect_mongo_collection(
    session: &MongoSession,
    collection: &str,
) -> Result<TableSchemaInfo, DbError> {
    if collection.trim().is_empty() {
        return Err(DbError::InvalidArgument("collection name cannot be empty".into()));
    }
    let db = session.active_database();
    let coll = db.collection::<Document>(collection);
    let db_name = session.active_db_name();

    session.rt.block_on(async move {
        let mut cursor = coll.find(Document::new()).limit(100).await.map_err(map_mongo_err)?;
        let mut docs = Vec::new();
        while let Some(doc) = cursor.try_next().await.map_err(map_mongo_err)? {
            docs.push(doc);
        }

        let columns = infer_table_columns(&docs);
        let mut indexes = Vec::new();
        if let Ok(mut ix_cur) = coll.list_indexes().await {
            while let Ok(Some(ix)) = ix_cur.try_next().await {
                let name = ix
                    .options
                    .as_ref()
                    .and_then(|o| o.name.clone())
                    .unwrap_or_else(|| "unnamed_index".into());
                let is_pk = name == "_id_";
                let is_unique = is_pk || ix.options.as_ref().and_then(|o| o.unique).unwrap_or(false);
                let cols: Vec<String> = ix
                    .keys
                    .iter()
                    .map(|(k, v)| match v.as_i32().or_else(|| v.as_i64().map(|n| n as i32)) {
                        Some(-1) => format!("{k} DESC"),
                        _ => k.clone(),
                    })
                    .collect();
                indexes.push(TableIndexInfo {
                    name,
                    is_unique,
                    is_primary_key: is_pk,
                    columns: cols,
                });
            }
        }

        Ok(TableSchemaInfo {
            schema: db_name,
            name: collection.to_string(),
            columns,
            indexes,
            foreign_keys: Vec::new(),
        })
    })
}

fn infer_table_columns(docs: &[Document]) -> Vec<TableColumnInfo> {
    let mut order: Vec<String> = Vec::new();
    let mut types_by_field: HashMap<String, BTreeSet<&'static str>> = HashMap::new();
    let mut presence_count: HashMap<String, usize> = HashMap::new();

    for doc in docs {
        for (k, v) in doc {
            *presence_count.entry(k.clone()).or_insert(0) += 1;
            types_by_field
                .entry(k.clone())
                .or_insert_with(|| {
                    if k != "_id" {
                        order.push(k.clone());
                    }
                    BTreeSet::new()
                })
                .insert(bson_type_name(v));
        }
    }

    let total = docs.len();
    let mut cols = Vec::with_capacity(order.len() + 1);
    if let Some(id_types) = types_by_field.get("_id") {
        cols.push(make_col_info("_id", id_types, presence_count.get("_id").copied().unwrap_or(0), total));
    } else if docs.is_empty() {
        cols.push(TableColumnInfo {
            name: "_id".into(),
            sql_type: "ObjectId".into(),
            nullable: false,
            is_primary_key: true,
            default_expr: None,
        });
    }
    for name in order {
        if let Some(tset) = types_by_field.get(&name) {
            let count = presence_count.get(&name).copied().unwrap_or(0);
            cols.push(make_col_info(&name, tset, count, total));
        }
    }
    cols
}

fn make_col_info(
    name: &str,
    types: &BTreeSet<&'static str>,
    present: usize,
    total: usize,
) -> TableColumnInfo {
    let has_null = types.contains("Null");
    let non_null: Vec<&str> = types.iter().copied().filter(|&t| t != "Null").collect();
    let sql_type = if non_null.is_empty() {
        "Null".to_string()
    } else if non_null.len() == 1 {
        non_null[0].to_string()
    } else {
        format!("Mixed({})", non_null.join("|"))
    };
    TableColumnInfo {
        name: name.to_string(),
        sql_type,
        nullable: has_null || present < total,
        is_primary_key: name == "_id",
        default_expr: None,
    }
}

fn bson_type_name(val: &Bson) -> &'static str {
    match val {
        Bson::Double(_) => "Double",
        Bson::String(_) => "String",
        Bson::Array(_) => "Array",
        Bson::Document(_) => "Object",
        Bson::Boolean(_) => "Boolean",
        Bson::Null | Bson::Undefined => "Null",
        Bson::Int32(_) => "Int32",
        Bson::Int64(_) => "Int64",
        Bson::ObjectId(_) => "ObjectId",
        Bson::DateTime(_) => "Date",
        Bson::Decimal128(_) => "Decimal128",
        Bson::Binary(_) => "Binary",
        Bson::RegularExpression(_) => "Regex",
        Bson::Timestamp(_) => "Timestamp",
        _ => "Bson",
    }
}
