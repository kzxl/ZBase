use crate::decode::{
    documents_to_result_set, format_bson_scalar, map_mongo_err, single_i64_result_set,
    write_ack_result_set, FixedSchemaResultBuilder,
};
use crate::parser::MongoCommand;
use futures_util::TryStreamExt;
use mongodb::bson::{doc, Bson, Document};
use mongodb::options::IndexOptions;
use mongodb::{Client, Database, IndexModel};
use std::time::Duration;
use zbase_core::{ColumnData, ColumnSchema, ColumnType, DbError, ResultSet};

pub async fn execute_command(
    client: &Client,
    db: &Database,
    cmd: &MongoCommand,
    max_rows: usize,
    timeout_secs: Option<u64>,
) -> Result<(Option<(ResultSet, bool)>, String), DbError> {
    let max_time = timeout_secs.filter(|&s| s > 0).map(Duration::from_secs);
    match cmd {
        MongoCommand::ShowDatabases => {
            let names = client.list_database_names().await.map_err(map_mongo_err)?;
            let count = names.len();
            let rs = ResultSet {
                columns: vec![ColumnSchema { name: "database".into(), col_type: ColumnType::Text }],
                data: vec![ColumnData::from_text(names.into_iter().map(Some).collect())],
            };
            Ok((Some((rs, false)), format!("{count} database(s) returned.")))
        }
        MongoCommand::ShowCollections => {
            let mut names = db.list_collection_names().await.map_err(map_mongo_err)?;
            names.sort();
            let count = names.len();
            let rs = ResultSet {
                columns: vec![ColumnSchema { name: "collection".into(), col_type: ColumnType::Text }],
                data: vec![ColumnData::from_text(names.into_iter().map(Some).collect())],
            };
            Ok((Some((rs, false)), format!("{count} collection(s) returned.")))
        }
        MongoCommand::Find {
            collection,
            filter,
            projection,
            sort,
            skip,
            limit,
            count_only,
            explain_verbosity,
        } => {
            if let Some(verbosity) = explain_verbosity {
                let doc_out = run_find_explain(
                    db,
                    collection,
                    filter,
                    projection.as_ref(),
                    sort.as_ref(),
                    *skip,
                    *limit,
                    verbosity,
                )
                .await?;
                let rs = documents_to_result_set(&[doc_out]);
                return Ok((Some((rs, false)), "Explain plan returned.".into()));
            }
            if *count_only {
                let cnt = db
                    .collection::<Document>(collection)
                    .count_documents(filter.clone())
                    .await
                    .map_err(map_mongo_err)?;
                let rs = single_i64_result_set("count", cnt as i64);
                return Ok((Some((rs, false)), format!("Count: {cnt}")));
            }
            let eff_limit = match (*limit, max_rows) {
                (Some(l), _) => Some(l),
                (None, m) if m > 0 => Some((m + 1) as i64),
                _ => None,
            };
            let coll = db.collection::<Document>(collection);
            let mut find = coll.find(filter.clone());
            if let Some(p) = projection {
                find = find.projection(p.clone());
            }
            if let Some(s) = sort {
                find = find.sort(s.clone());
            }
            if let Some(sk) = skip {
                find = find.skip(*sk);
            }
            if let Some(l) = eff_limit {
                find = find.limit(l);
            }
            if let Some(mt) = max_time {
                find = find.max_time(mt);
            }
            let mut cursor = find.await.map_err(map_mongo_err)?;
            let mut docs = Vec::new();
            let mut truncated = false;
            while let Some(doc) = cursor.try_next().await.map_err(map_mongo_err)? {
                if limit.is_none() && max_rows > 0 && docs.len() >= max_rows {
                    truncated = true;
                    break;
                }
                docs.push(doc);
            }
            let count = docs.len();
            let rs = documents_to_result_set(&docs);
            Ok((Some((rs, truncated)), format!("{count} document(s) returned.")))
        }
        MongoCommand::FindOne {
            collection,
            filter,
            projection,
        } => {
            let coll = db.collection::<Document>(collection);
            let mut action = coll.find_one(filter.clone());
            if let Some(p) = projection {
                action = action.projection(p.clone());
            }
            let found = action.await.map_err(map_mongo_err)?;
            let docs: Vec<Document> = found.into_iter().collect();
            let count = docs.len();
            Ok((Some((documents_to_result_set(&docs), false)), format!("{count} document(s) returned.")))
        }
        MongoCommand::Aggregate {
            collection,
            pipeline,
            explain_verbosity,
        } => {
            if let Some(verbosity) = explain_verbosity {
                let doc_out = run_aggregate_explain(db, collection, pipeline, verbosity).await?;
                let rs = documents_to_result_set(&[doc_out]);
                return Ok((Some((rs, false)), "Aggregate explain plan returned.".into()));
            }
            let coll = db.collection::<Document>(collection);
            let mut agg = coll.aggregate(pipeline.clone());
            if let Some(mt) = max_time {
                agg = agg.max_time(mt);
            }
            let mut cursor = agg.await.map_err(map_mongo_err)?;
            let mut docs = Vec::new();
            let mut truncated = false;
            while let Some(doc) = cursor.try_next().await.map_err(map_mongo_err)? {
                if max_rows > 0 && docs.len() >= max_rows {
                    truncated = true;
                    break;
                }
                docs.push(doc);
            }
            let count = docs.len();
            Ok((Some((documents_to_result_set(&docs), truncated)), format!("{count} document(s) returned.")))
        }
        MongoCommand::CountDocuments { collection, filter } => {
            let cnt = db
                .collection::<Document>(collection)
                .count_documents(filter.clone())
                .await
                .map_err(map_mongo_err)?;
            Ok((Some((single_i64_result_set("count", cnt as i64), false)), format!("Count: {cnt}")))
        }
        MongoCommand::EstimatedDocumentCount { collection } => {
            let cnt = db
                .collection::<Document>(collection)
                .estimated_document_count()
                .await
                .map_err(map_mongo_err)?;
            Ok((Some((single_i64_result_set("estimated_count", cnt as i64), false)), format!("Estimated count: {cnt}")))
        }
        MongoCommand::Distinct {
            collection,
            field,
            filter,
        } => {
            let vals = db
                .collection::<Document>(collection)
                .distinct(field, filter.clone())
                .await
                .map_err(map_mongo_err)?;
            let count = vals.len();
            let texts: Vec<Option<String>> = vals.iter().map(format_bson_scalar).collect();
            let rs = ResultSet {
                columns: vec![ColumnSchema { name: field.clone(), col_type: ColumnType::Text }],
                data: vec![ColumnData::from_text(texts)],
            };
            Ok((Some((rs, false)), format!("{count} distinct value(s) returned.")))
        }
        _ => execute_write_or_admin(db, cmd).await,
    }
}

async fn execute_write_or_admin(
    db: &Database,
    cmd: &MongoCommand,
) -> Result<(Option<(ResultSet, bool)>, String), DbError> {
    match cmd {
        MongoCommand::InsertOne { collection, doc } => {
            db.collection::<Document>(collection).insert_one(doc.clone()).await.map_err(map_mongo_err)?;
            Ok((Some((write_ack_result_set("insertOne", 1, 1), false)), "Inserted 1 document.".into()))
        }
        MongoCommand::InsertMany { collection, docs } => {
            let res = db.collection::<Document>(collection).insert_many(docs.clone()).await.map_err(map_mongo_err)?;
            let n = res.inserted_ids.len() as u64;
            Ok((Some((write_ack_result_set("insertMany", n, n), false)), format!("Inserted {n} document(s).")))
        }
        MongoCommand::UpdateOne { collection, filter, update } => {
            let res = db.collection::<Document>(collection).update_one(filter.clone(), update.clone()).await.map_err(map_mongo_err)?;
            Ok((Some((write_ack_result_set("updateOne", res.matched_count, res.modified_count), false)), format!("Matched {}, modified {}.", res.matched_count, res.modified_count)))
        }
        MongoCommand::UpdateMany { collection, filter, update } => {
            let res = db.collection::<Document>(collection).update_many(filter.clone(), update.clone()).await.map_err(map_mongo_err)?;
            Ok((Some((write_ack_result_set("updateMany", res.matched_count, res.modified_count), false)), format!("Matched {}, modified {}.", res.matched_count, res.modified_count)))
        }
        MongoCommand::ReplaceOne { collection, filter, replacement } => {
            let res = db.collection::<Document>(collection).replace_one(filter.clone(), replacement.clone()).await.map_err(map_mongo_err)?;
            Ok((Some((write_ack_result_set("replaceOne", res.matched_count, res.modified_count), false)), format!("Matched {}, modified {}.", res.matched_count, res.modified_count)))
        }
        MongoCommand::DeleteOne { collection, filter } => {
            let res = db.collection::<Document>(collection).delete_one(filter.clone()).await.map_err(map_mongo_err)?;
            Ok((Some((write_ack_result_set("deleteOne", res.deleted_count, res.deleted_count), false)), format!("Deleted {} document(s).", res.deleted_count)))
        }
        MongoCommand::DeleteMany { collection, filter } => {
            let res = db.collection::<Document>(collection).delete_many(filter.clone()).await.map_err(map_mongo_err)?;
            Ok((Some((write_ack_result_set("deleteMany", res.deleted_count, res.deleted_count), false)), format!("Deleted {} document(s).", res.deleted_count)))
        }
        MongoCommand::GetIndexes { collection } => {
            let mut cur = db.collection::<Document>(collection).list_indexes().await.map_err(map_mongo_err)?;
            let mut docs = Vec::new();
            while let Some(ix) = cur.try_next().await.map_err(map_mongo_err)? {
                let name = ix.options.as_ref().and_then(|o| o.name.clone()).unwrap_or_default();
                let unique = ix.options.as_ref().and_then(|o| o.unique).unwrap_or(false);
                docs.push(doc! { "name": name, "unique": unique, "keys": ix.keys });
            }
            let count = docs.len();
            Ok((Some((documents_to_result_set(&docs), false)), format!("{count} index(es) returned.")))
        }
        MongoCommand::CreateIndex { collection, keys, options } => {
            let ix_opts = options.as_ref().and_then(|d| serde_json::from_value::<IndexOptions>(Bson::Document(d.clone()).into()).ok());
            let mut model = IndexModel::builder().keys(keys.clone()).build();
            model.options = ix_opts;
            let res = db.collection::<Document>(collection).create_index(model).await.map_err(map_mongo_err)?;
            Ok((None, format!("Created index '{}'.", res.index_name)))
        }
        MongoCommand::DropIndex { collection, name } => {
            db.collection::<Document>(collection).drop_index(name).await.map_err(map_mongo_err)?;
            Ok((None, format!("Dropped index '{name}'.")))
        }
        MongoCommand::DropIndexes { collection } => {
            db.collection::<Document>(collection).drop_indexes().await.map_err(map_mongo_err)?;
            Ok((None, format!("Dropped all indexes on '{collection}'.")))
        }
        MongoCommand::DropCollection { collection } => {
            db.collection::<Document>(collection).drop().await.map_err(map_mongo_err)?;
            Ok((None, format!("Dropped collection '{collection}'.")))
        }
        MongoCommand::CollectionStats { collection } => {
            let stats = db.run_command(doc! { "collStats": collection }).await.map_err(map_mongo_err)?;
            Ok((Some((documents_to_result_set(&[stats]), false)), format!("Collection stats for '{collection}'.")))
        }
        MongoCommand::RunCommand { command } => {
            let out = db.run_command(command.clone()).await.map_err(map_mongo_err)?;
            Ok((Some((documents_to_result_set(&[out]), false)), "Command completed.".into()))
        }
        _ => Err(DbError::Unsupported("unsupported MongoDB command".into())),
    }
}

pub async fn execute_command_streaming(
    client: &Client,
    db: &Database,
    cmd: &MongoCommand,
    chunk_rows: usize,
    timeout_secs: Option<u64>,
    on_chunk: &mut dyn FnMut(ResultSet, bool) -> bool,
) -> Result<String, DbError> {
    let first_limit = chunk_rows.clamp(1, zbase_core::DEFAULT_FIRST_STREAM_CHUNK);
    let max_time = timeout_secs.filter(|&s| s > 0).map(Duration::from_secs);

    match cmd {
        MongoCommand::Find {
            collection,
            filter,
            projection,
            sort,
            skip,
            limit,
            count_only: false,
            explain_verbosity: None,
        } => {
            let coll = db.collection::<Document>(collection);
            let mut find = coll.find(filter.clone());
            if let Some(p) = projection {
                find = find.projection(p.clone());
            }
            if let Some(s) = sort {
                find = find.sort(s.clone());
            }
            if let Some(sk) = skip {
                find = find.skip(*sk);
            }
            if let Some(l) = limit {
                find = find.limit(*l);
            }
            if let Some(mt) = max_time {
                find = find.max_time(mt);
            }
            let cursor = find.await.map_err(map_mongo_err)?;
            let total = stream_cursor_chunks(cursor, first_limit, chunk_rows, on_chunk).await?;
            Ok(format!("{total} document(s) returned."))
        }
        MongoCommand::Aggregate {
            collection,
            pipeline,
            explain_verbosity: None,
        } => {
            let coll = db.collection::<Document>(collection);
            let mut agg = coll.aggregate(pipeline.clone());
            if let Some(mt) = max_time {
                agg = agg.max_time(mt);
            }
            let cursor = agg.await.map_err(map_mongo_err)?;
            let total = stream_cursor_chunks(cursor, first_limit, chunk_rows, on_chunk).await?;
            Ok(format!("{total} document(s) returned."))
        }
        other => {
            let (set_opt, msg) = execute_command(client, db, other, 0, timeout_secs).await?;
            if let Some((rs, _)) = set_opt {
                let _ = on_chunk(rs, true);
            }
            Ok(msg)
        }
    }
}

async fn stream_cursor_chunks(
    mut cursor: mongodb::Cursor<Document>,
    first_limit: usize,
    chunk_rows: usize,
    on_chunk: &mut dyn FnMut(ResultSet, bool) -> bool,
) -> Result<usize, DbError> {
    let mut builder = FixedSchemaResultBuilder::new();
    let mut total = 0usize;
    let mut emitted = 0usize;
    let mut stopped_early = false;

    while let Some(doc) = cursor.try_next().await.map_err(map_mongo_err)? {
        builder.push(doc);
        total += 1;
        let limit = if emitted == 0 { first_limit } else { chunk_rows };
        if limit > 0 && builder.len() >= limit {
            let chunk = builder.take_chunk();
            emitted += 1;
            if !on_chunk(chunk, false) {
                stopped_early = true;
                break;
            }
        }
    }
    if !stopped_early {
        let _ = on_chunk(builder.finish(), true);
    }
    Ok(total)
}

#[allow(clippy::too_many_arguments)]
pub async fn run_find_explain(
    db: &Database,
    collection: &str,
    filter: &Document,
    projection: Option<&Document>,
    sort: Option<&Document>,
    skip: Option<u64>,
    limit: Option<i64>,
    verbosity: &str,
) -> Result<Document, DbError> {
    let mut find_cmd = doc! { "find": collection, "filter": filter.clone() };
    if let Some(p) = projection {
        find_cmd.insert("projection", p.clone());
    }
    if let Some(s) = sort {
        find_cmd.insert("sort", s.clone());
    }
    if let Some(sk) = skip {
        find_cmd.insert("skip", sk as i64);
    }
    if let Some(l) = limit {
        find_cmd.insert("limit", l);
    }
    db.run_command(doc! { "explain": find_cmd, "verbosity": verbosity })
        .await
        .map_err(map_mongo_err)
}

pub async fn run_aggregate_explain(
    db: &Database,
    collection: &str,
    pipeline: &[Document],
    verbosity: &str,
) -> Result<Document, DbError> {
    let pipe_bson: Vec<Bson> = pipeline.iter().cloned().map(Bson::Document).collect();
    let agg_cmd = doc! { "aggregate": collection, "pipeline": pipe_bson, "cursor": {} };
    db.run_command(doc! { "explain": agg_cmd, "verbosity": verbosity })
        .await
        .map_err(map_mongo_err)
}
