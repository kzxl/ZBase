use crate::decode::map_mongo_err;
use crate::exec::{execute_command, execute_command_streaming, run_aggregate_explain, run_find_explain};
use crate::monitor::{collect_mongo_monitor, kill_mongo_op};
use crate::options::build_mongo_client_options_async;
use crate::parser::{parse_mongo_script, MongoCommand};
use crate::schema::inspect_mongo_collection;
use futures_util::TryStreamExt;
use mongodb::bson::doc;
use mongodb::results::CollectionType;
use mongodb::{Client, Database};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::Notify;
use zbase_core::{
    CatalogNode, CatalogNodeKind, ConnectionProfile, DbError, DbSession, DbaMonitorSnapshot,
    MessageSeverity, QueryCancelHandle, QueryMessage, QueryOutput, ResultSet, RuntimeSecret,
    TableSchemaInfo,
};

pub const DEFAULT_MAX_ROWS: usize = 50_000;

pub struct MongoSession {
    pub(crate) profile: ConnectionProfile,
    pub(crate) active_db: String,
    pub(crate) max_rows: usize,
    pub(crate) rt: Arc<tokio::runtime::Runtime>,
    pub(crate) client: Client,
    cancel_flag: Arc<AtomicBool>,
    cancel_notify: Arc<Notify>,
}

impl MongoSession {
    pub fn connect(profile: &ConnectionProfile, secret: &RuntimeSecret) -> Result<Self, DbError> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| DbError::Connection(e.to_string()))?;

        let (client, active_db) = rt.block_on(async {
            let (opts, db_name) = build_mongo_client_options_async(profile, secret).await?;
            let client = Client::with_options(opts)
                .map_err(|e| DbError::Connection(e.to_string()))?;
            client
                .database(&db_name)
                .run_command(doc! { "ping": 1_i32 })
                .await
                .map_err(|e| DbError::Connection(e.to_string()))?;
            Ok::<(Client, String), DbError>((client, db_name))
        })?;

        let mut resolved_profile = profile.clone();
        resolved_profile.database = active_db.clone();
        Ok(Self {
            profile: resolved_profile,
            active_db,
            max_rows: DEFAULT_MAX_ROWS,
            rt: Arc::new(rt),
            client,
            cancel_flag: Arc::new(AtomicBool::new(false)),
            cancel_notify: Arc::new(Notify::new()),
        })
    }

    pub fn active_database(&self) -> Database {
        self.client.database(&self.active_db)
    }

    pub fn active_db_name(&self) -> String {
        self.active_db.clone()
    }
}

impl DbSession for MongoSession {
    fn profile(&self) -> &ConnectionProfile {
        &self.profile
    }

    fn execute(&self, sql: &str) -> Result<QueryOutput, DbError> {
        self.execute_with_timeout(sql, None)
    }

    fn execute_with_timeout(
        &self,
        sql: &str,
        timeout_secs: Option<u64>,
    ) -> Result<QueryOutput, DbError> {
        let cmds = parse_mongo_script(sql)?;
        for cmd in &cmds {
            cmd.check_safety(self.profile.env, self.profile.read_only)?;
        }

        self.cancel_flag.store(false, Ordering::SeqCst);
        let started = Instant::now();
        let client = self.client.clone();
        let db = self.active_database();
        let max_rows = self.max_rows;
        let cancel_notify = Arc::clone(&self.cancel_notify);

        let mut output = self.rt.block_on(async move {
            let fut = async {
                let mut out = QueryOutput::default();
                for cmd in &cmds {
                    let remaining = timeout_secs
                        .filter(|&s| s > 0)
                        .map(|s| s.saturating_sub(started.elapsed().as_secs()).max(1));
                    let (set_opt, msg) =
                        execute_command(&client, &db, cmd, max_rows, remaining).await?;
                    if let Some((rs, truncated)) = set_opt {
                        out.result_sets.push(rs);
                        if truncated {
                            out.messages.push(QueryMessage {
                                severity: MessageSeverity::Warning,
                                line: None,
                                text: format!("Result set truncated at {max_rows} document(s)."),
                            });
                        }
                    }
                    out.messages.push(QueryMessage {
                        severity: MessageSeverity::Info,
                        line: None,
                        text: msg,
                    });
                }
                Ok::<QueryOutput, DbError>(out)
            };
            tokio::select! {
                res = fut => res,
                _ = cancel_notify.notified() => Err(DbError::Cancelled),
            }
        })?;
        output.elapsed_ms = started.elapsed().as_millis() as u64;
        Ok(output)
    }

    fn execute_streaming(
        &self,
        sql: &str,
        timeout_secs: Option<u64>,
        chunk_rows: usize,
        on_chunk: &mut dyn FnMut(ResultSet, bool) -> bool,
    ) -> Result<QueryOutput, DbError> {
        let cmds = parse_mongo_script(sql)?;
        for cmd in &cmds {
            cmd.check_safety(self.profile.env, self.profile.read_only)?;
        }

        self.cancel_flag.store(false, Ordering::SeqCst);
        let started = Instant::now();
        let client = self.client.clone();
        let db = self.active_database();
        let cancel_notify = Arc::clone(&self.cancel_notify);

        let mut output = self.rt.block_on(async move {
            let fut = async {
                let mut out = QueryOutput::default();
                for cmd in &cmds {
                    let remaining = timeout_secs
                        .filter(|&s| s > 0)
                        .map(|s| s.saturating_sub(started.elapsed().as_secs()).max(1));
                    let msg = execute_command_streaming(
                        &client,
                        &db,
                        cmd,
                        chunk_rows.max(1),
                        remaining,
                        on_chunk,
                    )
                    .await?;
                    out.messages.push(QueryMessage {
                        severity: MessageSeverity::Info,
                        line: None,
                        text: msg,
                    });
                }
                Ok::<QueryOutput, DbError>(out)
            };
            tokio::select! {
                res = fut => res,
                _ = cancel_notify.notified() => Err(DbError::Cancelled),
            }
        })?;
        output.elapsed_ms = started.elapsed().as_millis() as u64;
        Ok(output)
    }

    fn cancel_handle(&self) -> Option<QueryCancelHandle> {
        let flag = Arc::clone(&self.cancel_flag);
        let notify = Arc::clone(&self.cancel_notify);
        Some(QueryCancelHandle::new(move || {
            flag.store(true, Ordering::SeqCst);
            notify.notify_waiters();
        }))
    }

    fn list_databases(&self) -> Result<Vec<String>, DbError> {
        let client = self.client.clone();
        self.rt.block_on(async move {
            let mut names = client.list_database_names().await.map_err(map_mongo_err)?;
            names.sort();
            Ok(names)
        })
    }

    fn list_nodes(&self, parent: Option<&str>) -> Result<Vec<CatalogNode>, DbError> {
        if parent.is_none() {
            return Ok(vec![
                folder_node("folder:tables", "Collections"),
                folder_node("folder:views", "Views"),
            ]);
        }
        let want_views = match parent {
            Some("folder:tables") => false,
            Some("folder:views") => true,
            _ => return Ok(Vec::new()),
        };
        let db = self.active_database();
        let db_name = self.active_db.clone();
        self.rt.block_on(async move {
            let mut cursor = db.list_collections().await.map_err(map_mongo_err)?;
            let mut nodes = Vec::new();
            while let Some(spec) = cursor.try_next().await.map_err(map_mongo_err)? {
                let is_view = matches!(spec.collection_type, CollectionType::View);
                if is_view != want_views {
                    continue;
                }
                nodes.push(CatalogNode {
                    id: format!("{db_name}.{}", spec.name),
                    parent_id: parent.map(ToString::to_string),
                    label: spec.name,
                    kind: if is_view {
                        CatalogNodeKind::View
                    } else {
                        CatalogNodeKind::Table
                    },
                    has_children: false,
                    badge: Some(db_name.clone()),
                });
            }
            nodes.sort_by(|a, b| a.label.cmp(&b.label));
            Ok(nodes)
        })
    }

    fn inspect_table(&self, _schema: &str, table: &str) -> Result<TableSchemaInfo, DbError> {
        inspect_mongo_collection(self, table)
    }

    fn explain_plan(&self, sql: &str, actual: bool) -> Result<(QueryOutput, String), DbError> {
        let cmds = parse_mongo_script(sql)?;
        let Some(cmd) = cmds.into_iter().next() else {
            return Err(DbError::InvalidArgument("cannot explain empty MongoDB command".into()));
        };
        let verbosity = if actual { "executionStats" } else { "queryPlanner" };
        let db = self.active_database();
        let doc_out = self.rt.block_on(async move {
            match cmd {
                MongoCommand::Find {
                    collection,
                    filter,
                    projection,
                    sort,
                    skip,
                    limit,
                    ..
                } => {
                    run_find_explain(
                        &db,
                        &collection,
                        &filter,
                        projection.as_ref(),
                        sort.as_ref(),
                        skip,
                        limit,
                        verbosity,
                    )
                    .await
                }
                MongoCommand::Aggregate {
                    collection,
                    pipeline,
                    ..
                } => run_aggregate_explain(&db, &collection, &pipeline, verbosity).await,
                _ => Err(DbError::Unsupported(
                    "MongoDB explain supports find(...) and aggregate(...) queries".into(),
                )),
            }
        })?;
        let raw_json = serde_json::to_string(&doc_out)
            .map_err(|e| DbError::Query(format!("failed to serialize explain JSON: {e}")))?;
        let output = QueryOutput {
            messages: vec![QueryMessage {
                severity: MessageSeverity::Info,
                line: None,
                text: format!("MongoDB explain ({verbosity}) captured."),
            }],
            ..Default::default()
        };
        Ok((output, raw_json))
    }

    fn monitor_snapshot(&self) -> Result<DbaMonitorSnapshot, DbError> {
        collect_mongo_monitor(self)
    }

    fn kill_session(&self, session_id: &str) -> Result<String, DbError> {
        kill_mongo_op(self, session_id)
    }
}

fn folder_node(id: &str, label: &str) -> CatalogNode {
    CatalogNode {
        id: id.to_string(),
        parent_id: None,
        label: label.to_string(),
        kind: CatalogNodeKind::Folder,
        has_children: true,
        badge: None,
    }
}
