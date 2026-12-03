use crate::decode::map_mongo_err;
use crate::session::MongoSession;
use mongodb::bson::{doc, Bson};
use zbase_core::{ActiveSessionInfo, DbError, DbaMonitorSnapshot, TableStorageInfo};

pub fn collect_mongo_monitor(session: &MongoSession) -> Result<DbaMonitorSnapshot, DbError> {
    let client = session.client.clone();
    let db_name = session.active_db_name();

    session.rt.block_on(async move {
        let mut active_sessions = Vec::new();
        if let Ok(cur_op) = client
            .database("admin")
            .run_command(doc! { "currentOp": true, "active": true })
            .await
        {
            if let Some(inprog) = cur_op.get("inprog").and_then(Bson::as_array) {
                for item in inprog {
                    let Some(d) = item.as_document() else { continue };
                    let op_id = d
                        .get("opid")
                        .and_then(|v| v.as_i64().map(|n| n.to_string()).or_else(|| v.as_i32().map(|n| n.to_string())))
                        .unwrap_or_else(|| "-".into());
                    let op = d.get_str("op").unwrap_or("op").to_string();
                    let ns = d.get_str("ns").unwrap_or("").to_string();
                    let secs = d.get("microsecs_running").and_then(Bson::as_i64).unwrap_or(0) / 1000;
                    let waiting = d.get_bool("waitingForLock").unwrap_or(false);
                    let cmd_preview = d
                        .get_document("command")
                        .map(|c| c.to_string())
                        .unwrap_or_else(|_| op.clone());
                    active_sessions.push(ActiveSessionInfo {
                        session_id: op_id,
                        status: op,
                        database: ns.split('.').next().unwrap_or(&db_name).to_string(),
                        wait_type: waiting.then(|| "Lock".to_string()),
                        blocking_session_id: None,
                        elapsed_ms: secs.max(0) as u64,
                        sql_preview: cmd_preview,
                    });
                }
            }
        }

        let db = client.database(&db_name);
        let mut table_storage = Vec::new();
        if let Ok(names) = db.list_collection_names().await {
            for name in names.into_iter().take(64) {
                if let Ok(stats) = db.run_command(doc! { "collStats": &name, "scale": 1024 }).await {
                    let row_count = stats
                        .get("count")
                        .and_then(bson_u64)
                        .unwrap_or(0);
                    let data_kb = stats.get("size").and_then(bson_u64);
                    let index_kb = stats.get("totalIndexSize").and_then(bson_u64);
                    let total_kb = match (data_kb, index_kb) {
                        (Some(d), Some(i)) => Some(d.saturating_add(i)),
                        (Some(d), None) => Some(d),
                        _ => None,
                    };
                    table_storage.push(TableStorageInfo {
                        schema: db_name.clone(),
                        name,
                        row_count,
                        data_kb,
                        index_kb,
                        total_kb,
                    });
                }
            }
        }
        table_storage.sort_by_key(|a| std::cmp::Reverse(a.row_count));

        Ok(DbaMonitorSnapshot {
            engine: "MongoDB".into(),
            active_sessions,
            table_storage,
        })
    })
}

pub fn kill_mongo_op(session: &MongoSession, op_id: &str) -> Result<String, DbError> {
    let op = op_id
        .trim()
        .parse::<i64>()
        .map_err(|_| DbError::InvalidArgument(format!("invalid MongoDB opid '{op_id}'")))?;
    let client = session.client.clone();
    session.rt.block_on(async move {
        client
            .database("admin")
            .run_command(doc! { "killOp": 1_i32, "op": op })
            .await
            .map_err(map_mongo_err)?;
        Ok(format!("Requested killOp({op})."))
    })
}

fn bson_u64(v: &Bson) -> Option<u64> {
    match v {
        Bson::Int32(n) if *n >= 0 => Some(*n as u64),
        Bson::Int64(n) if *n >= 0 => Some(*n as u64),
        Bson::Double(f) if *f >= 0.0 => Some(*f as u64),
        _ => None,
    }
}
