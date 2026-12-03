use crate::parser_lex::{
    match_call, parse_explain_arg, parse_i64_arg, parse_u64_arg, split_method_chain,
    split_top_level_args, strip_leading_comments, unquote_arg,
};
use crate::relax::{parse_bson_doc, parse_bson_doc_array};
use mongodb::bson::{Bson, Document};
use zbase_core::{DbError, EnvTier};
use zbase_dialect::{split_batches, SqlDialectKind};

#[derive(Debug, Clone, PartialEq)]
pub enum MongoCommand {
    ShowDatabases,
    ShowCollections,
    Find {
        collection: String,
        filter: Document,
        projection: Option<Document>,
        sort: Option<Document>,
        skip: Option<u64>,
        limit: Option<i64>,
        count_only: bool,
        explain_verbosity: Option<String>,
    },
    FindOne {
        collection: String,
        filter: Document,
        projection: Option<Document>,
    },
    Aggregate {
        collection: String,
        pipeline: Vec<Document>,
        explain_verbosity: Option<String>,
    },
    CountDocuments {
        collection: String,
        filter: Document,
    },
    EstimatedDocumentCount {
        collection: String,
    },
    Distinct {
        collection: String,
        field: String,
        filter: Document,
    },
    InsertOne {
        collection: String,
        doc: Document,
    },
    InsertMany {
        collection: String,
        docs: Vec<Document>,
    },
    UpdateOne {
        collection: String,
        filter: Document,
        update: Document,
    },
    UpdateMany {
        collection: String,
        filter: Document,
        update: Document,
    },
    ReplaceOne {
        collection: String,
        filter: Document,
        replacement: Document,
    },
    DeleteOne {
        collection: String,
        filter: Document,
    },
    DeleteMany {
        collection: String,
        filter: Document,
    },
    GetIndexes {
        collection: String,
    },
    CreateIndex {
        collection: String,
        keys: Document,
        options: Option<Document>,
    },
    DropIndex {
        collection: String,
        name: String,
    },
    DropIndexes {
        collection: String,
    },
    DropCollection {
        collection: String,
    },
    CollectionStats {
        collection: String,
    },
    RunCommand {
        command: Document,
    },
}

impl MongoCommand {
    pub fn is_mutating(&self) -> bool {
        match self {
            Self::ShowDatabases
            | Self::ShowCollections
            | Self::Find { .. }
            | Self::FindOne { .. }
            | Self::Aggregate { .. }
            | Self::CountDocuments { .. }
            | Self::EstimatedDocumentCount { .. }
            | Self::Distinct { .. }
            | Self::GetIndexes { .. }
            | Self::CollectionStats { .. } => false,
            Self::RunCommand { command } => is_mutating_raw_cmd(command),
            _ => true,
        }
    }

    pub fn check_safety(&self, env: EnvTier, read_only: bool) -> Result<(), DbError> {
        if read_only && self.is_mutating() {
            return Err(DbError::GuardBlocked(
                "read-only connection blocks mutating MongoDB command".into(),
            ));
        }
        if env == EnvTier::Prod {
            match self {
                Self::DropCollection { .. } | Self::DropIndexes { .. } => {
                    return Err(DbError::GuardBlocked(
                        "PROD guard blocks drop/dropIndexes without explicit override".into(),
                    ));
                }
                Self::DeleteMany { filter, .. } | Self::UpdateMany { filter, .. }
                    if filter.is_empty() =>
                {
                    return Err(DbError::GuardBlocked(
                        "PROD guard blocks updateMany/deleteMany with empty {} filter".into(),
                    ));
                }
                Self::RunCommand { command } if is_destructive_raw_cmd(command) => {
                    return Err(DbError::GuardBlocked(
                        "PROD guard blocks destructive MongoDB command".into(),
                    ));
                }
                _ => {}
            }
        }
        Ok(())
    }
}

pub fn parse_mongo_script(script: &str) -> Result<Vec<MongoCommand>, DbError> {
    let batches = split_batches(script, SqlDialectKind::Mongo);
    if batches.is_empty() {
        return Err(DbError::InvalidArgument("empty MongoDB query script".into()));
    }
    let mut cmds = Vec::with_capacity(batches.len());
    for batch in batches {
        let trimmed = strip_leading_comments(&batch).trim();
        if trimmed.is_empty() {
            continue;
        }
        cmds.push(parse_single_command(trimmed)?);
    }
    if cmds.is_empty() {
        return Err(DbError::InvalidArgument("no executable MongoDB commands".into()));
    }
    Ok(cmds)
}

fn parse_single_command(raw: &str) -> Result<MongoCommand, DbError> {
    let lower = raw.to_ascii_lowercase();
    let norm: String = lower.split_whitespace().collect::<Vec<_>>().join(" ");
    if matches!(norm.as_str(), "show dbs" | "show databases") {
        return Ok(MongoCommand::ShowDatabases);
    }
    if matches!(norm.as_str(), "show collections" | "show tables") {
        return Ok(MongoCommand::ShowCollections);
    }
    if raw.starts_with('{') {
        return Ok(MongoCommand::RunCommand {
            command: parse_bson_doc(raw)?,
        });
    }
    let Some(after_db) = raw.strip_prefix("db") else {
        let preview = truncate_stmt_preview(raw, 48);
        return Err(DbError::InvalidArgument(format!(
            "unsupported MongoDB statement '{preview}'; expected db.<collection>.<method>(...) or JSON command"
        )));
    };
    let rest = after_db.trim_start();
    if let Some(after_dot) = rest.strip_prefix('.') {
        let t = after_dot.trim_start();
        if t.starts_with("getCollectionNames(") {
            return Ok(MongoCommand::ShowCollections);
        }
        if let Some((arg, _)) = match_call(t, "runCommand") {
            return Ok(MongoCommand::RunCommand {
                command: parse_bson_doc(&arg)?,
            });
        }
    }

    let (collection, chain) = parse_collection_target(rest)?;
    let calls = split_method_chain(chain)?;
    let Some((first_name, first_arg)) = calls.first() else {
        return Err(DbError::InvalidArgument("missing collection method".into()));
    };
    build_collection_command(collection, first_name, first_arg, &calls[1..])
}

fn build_collection_command(
    collection: String,
    method: &str,
    arg_str: &str,
    chained: &[(String, String)],
) -> Result<MongoCommand, DbError> {
    let args = split_top_level_args(arg_str);
    match method {
        "find" => {
            let filter = args.first().map(|s| parse_bson_doc(s)).transpose()?.unwrap_or_default();
            let mut projection = args.get(1).map(|s| parse_bson_doc(s)).transpose()?;
            let mut sort = None;
            let mut skip = None;
            let mut limit = None;
            let mut count_only = false;
            let mut explain_verbosity = None;
            for (cname, carg) in chained {
                match cname.as_str() {
                    "sort" => sort = Some(parse_bson_doc(carg)?),
                    "projection" | "project" => projection = Some(parse_bson_doc(carg)?),
                    "skip" => skip = Some(parse_u64_arg(carg, "skip")?),
                    "limit" => limit = Some(parse_i64_arg(carg, "limit")?),
                    "count" | "size" => count_only = true,
                    "explain" => explain_verbosity = Some(parse_explain_arg(carg)),
                    other => return Err(DbError::InvalidArgument(format!("unsupported find modifier '.{other}()'"))),
                }
            }
            Ok(MongoCommand::Find {
                collection,
                filter,
                projection,
                sort,
                skip,
                limit,
                count_only,
                explain_verbosity,
            })
        }
        "findOne" => Ok(MongoCommand::FindOne {
            collection,
            filter: args.first().map(|s| parse_bson_doc(s)).transpose()?.unwrap_or_default(),
            projection: args.get(1).map(|s| parse_bson_doc(s)).transpose()?,
        }),
        "aggregate" => {
            let first = args.first().ok_or_else(|| DbError::InvalidArgument("aggregate() requires pipeline array".into()))?;
            let mut explain_verbosity = None;
            for (cname, carg) in chained {
                if cname == "explain" {
                    explain_verbosity = Some(parse_explain_arg(carg));
                } else {
                    return Err(DbError::InvalidArgument(format!("unsupported aggregate modifier '.{cname}()'")));
                }
            }
            Ok(MongoCommand::Aggregate {
                collection,
                pipeline: parse_bson_doc_array(first)?,
                explain_verbosity,
            })
        }
        "countDocuments" | "count" => Ok(MongoCommand::CountDocuments {
            collection,
            filter: args.first().map(|s| parse_bson_doc(s)).transpose()?.unwrap_or_default(),
        }),
        "estimatedDocumentCount" => Ok(MongoCommand::EstimatedDocumentCount { collection }),
        "distinct" => {
            let field = args.first().map(|s| unquote_arg(s)).filter(|s| !s.is_empty())
                .ok_or_else(|| DbError::InvalidArgument("distinct() requires field name".into()))?;
            let filter = args.get(1).map(|s| parse_bson_doc(s)).transpose()?.unwrap_or_default();
            Ok(MongoCommand::Distinct { collection, field, filter })
        }
        "insertOne" => Ok(MongoCommand::InsertOne {
            collection,
            doc: parse_bson_doc(args.first().ok_or_else(|| DbError::InvalidArgument("insertOne() requires document".into()))?)?,
        }),
        "insertMany" => Ok(MongoCommand::InsertMany {
            collection,
            docs: parse_bson_doc_array(args.first().ok_or_else(|| DbError::InvalidArgument("insertMany() requires array".into()))?)?,
        }),
        "updateOne" => Ok(MongoCommand::UpdateOne {
            collection,
            filter: parse_bson_doc(args.first().ok_or_else(|| DbError::InvalidArgument("updateOne() requires filter".into()))?)?,
            update: parse_bson_doc(args.get(1).ok_or_else(|| DbError::InvalidArgument("updateOne() requires update".into()))?)?,
        }),
        "updateMany" => Ok(MongoCommand::UpdateMany {
            collection,
            filter: parse_bson_doc(args.first().ok_or_else(|| DbError::InvalidArgument("updateMany() requires filter".into()))?)?,
            update: parse_bson_doc(args.get(1).ok_or_else(|| DbError::InvalidArgument("updateMany() requires update".into()))?)?,
        }),
        "replaceOne" => Ok(MongoCommand::ReplaceOne {
            collection,
            filter: parse_bson_doc(args.first().ok_or_else(|| DbError::InvalidArgument("replaceOne() requires filter".into()))?)?,
            replacement: parse_bson_doc(args.get(1).ok_or_else(|| DbError::InvalidArgument("replaceOne() requires replacement".into()))?)?,
        }),
        "deleteOne" => Ok(MongoCommand::DeleteOne {
            collection,
            filter: parse_bson_doc(args.first().ok_or_else(|| DbError::InvalidArgument("deleteOne() requires filter".into()))?)?,
        }),
        "deleteMany" => Ok(MongoCommand::DeleteMany {
            collection,
            filter: parse_bson_doc(args.first().ok_or_else(|| DbError::InvalidArgument("deleteMany() requires filter".into()))?)?,
        }),
        "getIndexes" => Ok(MongoCommand::GetIndexes { collection }),
        "createIndex" => Ok(MongoCommand::CreateIndex {
            collection,
            keys: parse_bson_doc(args.first().ok_or_else(|| DbError::InvalidArgument("createIndex() requires key spec".into()))?)?,
            options: args.get(1).map(|s| parse_bson_doc(s)).transpose()?,
        }),
        "dropIndex" => Ok(MongoCommand::DropIndex {
            collection,
            name: args.first().map(|s| unquote_arg(s)).filter(|s| !s.is_empty())
                .ok_or_else(|| DbError::InvalidArgument("dropIndex() requires index name".into()))?,
        }),
        "dropIndexes" => Ok(MongoCommand::DropIndexes { collection }),
        "drop" => Ok(MongoCommand::DropCollection { collection }),
        "stats" => Ok(MongoCommand::CollectionStats { collection }),
        other => Err(DbError::InvalidArgument(format!("unsupported MongoDB collection method '.{other}()'"))),
    }
}

fn parse_collection_target(rest: &str) -> Result<(String, &str), DbError> {
    if let Some(after_dot) = rest.strip_prefix('.') {
        let t = after_dot.trim_start();
        if let Some((arg, rem)) = match_call(t, "getCollection") {
            let coll = unquote_arg(&arg);
            if coll.is_empty() {
                return Err(DbError::InvalidArgument("empty collection name in getCollection()".into()));
            }
            return Ok((coll, rem.trim_start()));
        }
        let end = t.find('.').ok_or_else(|| DbError::InvalidArgument("expected collection.<method>()".into()))?;
        let coll = t[..end].trim();
        if coll.is_empty() {
            return Err(DbError::InvalidArgument("empty collection name".into()));
        }
        return Ok((coll.to_string(), &t[end..]));
    }
    if let Some(after_br) = rest.strip_prefix('[') {
        let close = after_br.find(']').ok_or_else(|| DbError::InvalidArgument("unclosed db[...] bracket".into()))?;
        let coll = unquote_arg(&after_br[..close]);
        if coll.is_empty() {
            return Err(DbError::InvalidArgument("empty collection name in db[...]".into()));
        }
        return Ok((coll, after_br[close + 1..].trim_start()));
    }
    Err(DbError::InvalidArgument("expected db.<collection>.<method>()".into()))
}

fn is_mutating_raw_cmd(doc: &Document) -> bool {
    doc.keys().any(|k| {
        matches!(
            k.as_str(),
            "insert" | "update" | "delete" | "findAndModify" | "create" | "createIndexes" | "dropIndexes" | "drop" | "dropDatabase" | "renameCollection"
        )
    })
}

fn is_destructive_raw_cmd(doc: &Document) -> bool {
    doc.keys().any(|k| matches!(k.as_str(), "drop" | "dropDatabase" | "dropIndexes"))
}

fn truncate_stmt_preview(raw: &str, max_chars: usize) -> String {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= max_chars {
        collapsed
    } else {
        let keep = max_chars.saturating_sub(3);
        let head: String = collapsed.chars().take(keep).collect();
        format!("{head}...")
    }
}

pub fn doc_preview(doc: &Document) -> String {
    Bson::Document(doc.clone()).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mongosh_find_aggregate_crud_and_checks_safety() {
        let cmds = parse_mongo_script(
            r#"
            show collections;
            db.getCollection("erp.orders").find({ status: 'OPEN' }, { code: 1 }).sort({ _id: -1 }).skip(10).limit(25);
            db["audit-log"].aggregate([{ $match: { level: 'ERR' } }, { $limit: 5 }]).explain("executionStats");
            db.users.deleteMany({});
        "#,
        )
        .expect("parse");
        assert_eq!(cmds.len(), 4);
        assert!(matches!(cmds[0], MongoCommand::ShowCollections));
        match &cmds[1] {
            MongoCommand::Find { collection, sort, skip, limit, .. } => {
                assert_eq!(collection, "erp.orders");
                assert!(sort.is_some());
                assert_eq!(*skip, Some(10));
                assert_eq!(*limit, Some(25));
            }
            other => panic!("unexpected: {other:?}"),
        }
        assert!(matches!(&cmds[2], MongoCommand::Aggregate { collection, explain_verbosity: Some(v), .. } if collection == "audit-log" && v == "executionStats"));
        assert!(cmds[3].check_safety(EnvTier::Dev, true).is_err());
        assert!(cmds[3].check_safety(EnvTier::Prod, false).is_err());
        assert!(cmds[1].check_safety(EnvTier::Prod, true).is_ok());
    }
}
