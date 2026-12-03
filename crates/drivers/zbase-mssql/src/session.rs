use crate::decode::{map_ms_err, ColumnarResultBuilder};
use crate::metadata::{SYS_DATABASES_SQL, SYS_SERVER_VERSION_SQL, SYS_TABLES_SQL};
use futures_util::stream::TryStreamExt;
use mssql_rs::{AuthMethod, Client, Config, QueryItem};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Notify;
use zbase_core::{
    AuthMode, CatalogNode, CatalogNodeKind, ConnectionProfile, DbError, DbSession,
    DbaMonitorSnapshot, EnvGuard, MessageSeverity, ProgrammableExt, QueryCancelHandle,
    QueryMessage, QueryOutput, ResultSet, RuntimeSecret, TableSchemaInfo,
};
use zbase_dialect::{split_batches, SqlDialectKind};

pub const DEFAULT_MAX_ROWS: usize = 50_000;

/// Builds a Microsoft `mssql_rs::Config` from `ConnectionProfile` and ephemeral `RuntimeSecret`.
pub fn build_mssql_config(
    profile: &ConnectionProfile,
    secret: &RuntimeSecret,
) -> Result<Config, DbError> {
    if profile.host.trim().is_empty() {
        return Err(DbError::InvalidArgument("MSSQL host cannot be empty".into()));
    }

    let mut config = Config::new();
    config.host(&profile.host);
    if profile.port > 0 {
        config.port(profile.port);
    }
    if !profile.database.trim().is_empty() {
        config.database(&profile.database);
    }
    if let Some(ref inst) = profile.instance_name {
        if !inst.trim().is_empty() {
            config.instance_name(inst);
        }
    }
    if profile.trust_cert {
        config.trust_cert();
    }
    config.application_name("ZBase");
    config.readonly(profile.read_only);

    match &profile.auth {
        AuthMode::SqlPassword { username } => {
            let pass = secret.password.as_deref().ok_or_else(|| {
                DbError::InvalidArgument(format!(
                    "missing password in RuntimeSecret for SQL user '{username}'"
                ))
            })?;
            config.authentication(AuthMethod::sql_server(username, pass));
        }
        AuthMode::WindowsIntegrated => {
            config.authentication(AuthMethod::integrated());
        }
        AuthMode::None => {
            return Err(DbError::InvalidArgument(
                "MSSQL requires SqlPassword or WindowsIntegrated authentication".into(),
            ));
        }
    }

    Ok(config)
}

pub struct MssqlSession {
    pub(crate) profile: ConnectionProfile,
    server_version: String,
    pub(crate) max_rows: usize,
    pub(crate) rt: tokio::runtime::Runtime,
    pub(crate) client: Mutex<Client>,
    cancel_flag: Arc<AtomicBool>,
    cancel_notify: Arc<Notify>,
}

impl MssqlSession {
    pub fn connect(profile: &ConnectionProfile, secret: &RuntimeSecret) -> Result<Self, DbError> {
        let config = build_mssql_config(profile, secret)?;
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| DbError::Connection(e.to_string()))?;

        let client = rt
            .block_on(async { Client::connect(&config).await })
            .map_err(|e| DbError::Connection(e.to_string()))?;

        let mut sess = Self {
            profile: profile.clone(),
            server_version: String::new(),
            max_rows: DEFAULT_MAX_ROWS,
            rt,
            client: Mutex::new(client),
            cancel_flag: Arc::new(AtomicBool::new(false)),
            cancel_notify: Arc::new(Notify::new()),
        };
        if let Ok(sets) = sess.run_raw_query(SYS_SERVER_VERSION_SQL, 0) {
            if let Some((rs, _)) = sets.first() {
                if rs.row_count() > 0 {
                    sess.server_version = rs.format_cell(0, 0).into_owned();
                }
            }
        }
        Ok(sess)
    }

    pub fn server_version(&self) -> &str {
        &self.server_version
    }

    pub fn with_max_rows(mut self, max_rows: usize) -> Self {
        self.max_rows = max_rows;
        self
    }

    pub fn max_rows(&self) -> usize {
        self.max_rows
    }

    pub(crate) fn run_raw_query(
        &self,
        sql: &str,
        max_rows: usize,
    ) -> Result<Vec<(ResultSet, bool)>, DbError> {
        self.run_raw_query_with_timeout(sql, max_rows, None)
    }

    pub(crate) fn run_raw_query_with_timeout(
        &self,
        sql: &str,
        max_rows: usize,
        timeout_secs: Option<u64>,
    ) -> Result<Vec<(ResultSet, bool)>, DbError> {
        let mut client = self.client.lock().unwrap_or_else(|e| e.into_inner());
        let cancel_flag = Arc::clone(&self.cancel_flag);
        let cancel_notify = Arc::clone(&self.cancel_notify);
        self.rt.block_on(async move {
            let fut = async {
                let mut stream = client.simple_query_compat(sql);
                let mut builders: Vec<(ColumnarResultBuilder, bool)> = Vec::new();

                while let Some(item) = stream.try_next().await.map_err(map_ms_err)? {
                    match item {
                        QueryItem::Metadata(meta) => {
                            builders.push((ColumnarResultBuilder::new(meta.columns()), false));
                        }
                        QueryItem::Row(row) => {
                            if builders.is_empty() {
                                builders.push((ColumnarResultBuilder::new(row.columns()), false));
                            }
                            if let Some((builder, truncated)) = builders.last_mut() {
                                if max_rows > 0 && builder.row_count() >= max_rows {
                                    *truncated = true;
                                } else {
                                    builder.push_row(&row);
                                }
                            }
                        }
                    }
                }

                Ok(builders
                    .into_iter()
                    .map(|(b, truncated)| (b.finish(), truncated))
                    .collect())
            };

            let timeout_fut = async {
                match timeout_secs.filter(|&s| s > 0) {
                    Some(secs) => tokio::time::sleep(Duration::from_secs(secs)).await,
                    None => std::future::pending::<()>().await,
                }
            };

            tokio::select! {
                res = fut => res,
                _ = cancel_notify.notified() => Err(DbError::Cancelled),
                _ = timeout_fut => {
                    cancel_flag.store(false, Ordering::SeqCst);
                    Err(DbError::Timeout(timeout_secs.unwrap_or(0)))
                }
            }
        })
    }

    pub(crate) fn stream_raw_query_with_timeout(
        &self,
        sql: &str,
        chunk_rows: usize,
        timeout_secs: Option<u64>,
        on_chunk: &mut dyn FnMut(ResultSet, bool) -> bool,
    ) -> Result<Vec<usize>, DbError> {
        let mut client = self.client.lock().unwrap_or_else(|e| e.into_inner());
        let cancel_flag = Arc::clone(&self.cancel_flag);
        let cancel_notify = Arc::clone(&self.cancel_notify);
        let first_limit = chunk_rows.clamp(1, zbase_core::DEFAULT_FIRST_STREAM_CHUNK);

        self.rt.block_on(async move {
            let fut = async {
                let mut stream = client.simple_query_compat(sql);
                let mut current: Option<ColumnarResultBuilder> = None;
                let mut counts = Vec::new();
                let mut cur_total = 0usize;
                let mut cur_emitted = 0usize;
                let mut stopped_early = false;

                while let Some(item) = stream.try_next().await.map_err(map_ms_err)? {
                    match item {
                        QueryItem::Metadata(meta) => {
                            if let Some(prev) = current.take() {
                                if !stopped_early {
                                    let _ = on_chunk(prev.finish(), true);
                                }
                                counts.push(cur_total);
                            }
                            cur_total = 0;
                            cur_emitted = 0;
                            stopped_early = false;
                            current = Some(ColumnarResultBuilder::new(meta.columns()));
                        }
                        QueryItem::Row(row) => {
                            if stopped_early {
                                // Drain remaining TDS tokens so connection state stays clean.
                                continue;
                            }
                            if current.is_none() {
                                current = Some(ColumnarResultBuilder::new(row.columns()));
                            }
                            if let Some(ref mut builder) = current {
                                builder.push_row(&row);
                                cur_total += 1;
                                let limit = if cur_emitted == 0 {
                                    first_limit
                                } else {
                                    chunk_rows
                                };
                                if limit > 0 && builder.row_count() >= limit {
                                    let rs = builder.take_chunk();
                                    cur_emitted += 1;
                                    if !on_chunk(rs, false) {
                                        stopped_early = true;
                                    }
                                }
                            }
                        }
                    }
                }

                if let Some(last) = current.take() {
                    if !stopped_early {
                        let _ = on_chunk(last.finish(), true);
                    }
                    counts.push(cur_total);
                }
                Ok(counts)
            };

            let timeout_fut = async {
                match timeout_secs.filter(|&s| s > 0) {
                    Some(secs) => tokio::time::sleep(Duration::from_secs(secs)).await,
                    None => std::future::pending::<()>().await,
                }
            };

            tokio::select! {
                res = fut => res,
                _ = cancel_notify.notified() => Err(DbError::Cancelled),
                _ = timeout_fut => {
                    cancel_flag.store(false, Ordering::SeqCst);
                    Err(DbError::Timeout(timeout_secs.unwrap_or(0)))
                }
            }
        })
    }
}

impl DbSession for MssqlSession {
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
        EnvGuard::check_sql(self.profile.env, self.profile.read_only, sql)?;
        let batches = split_batches(sql, SqlDialectKind::TSql);
        if batches.is_empty() {
            return Err(DbError::InvalidArgument("no executable T-SQL batches".into()));
        }

        self.cancel_flag.store(false, Ordering::SeqCst);
        let started = Instant::now();
        let mut output = QueryOutput::default();

        for (idx, batch) in batches.iter().enumerate() {
            if self.cancel_flag.load(Ordering::SeqCst) {
                return Err(DbError::Cancelled);
            }
            let remaining = timeout_secs
                .filter(|&s| s > 0)
                .map(|s| s.saturating_sub(started.elapsed().as_secs()).max(1));
            let sets = self.run_raw_query_with_timeout(batch, self.max_rows, remaining)?;
            if sets.is_empty() {
                output.messages.push(QueryMessage {
                    severity: MessageSeverity::Info,
                    line: None,
                    text: format!("Batch {} completed.", idx + 1),
                });
            } else {
                for (rs, truncated) in sets {
                    let count = rs.row_count();
                    output.result_sets.push(rs);
                    output.messages.push(QueryMessage {
                        severity: MessageSeverity::Info,
                        line: None,
                        text: format!("{count} row(s) returned."),
                    });
                    if truncated {
                        output.messages.push(QueryMessage {
                            severity: MessageSeverity::Warning,
                            line: None,
                            text: format!(
                                "Result set truncated at {} row(s) to protect memory.",
                                self.max_rows
                            ),
                        });
                    }
                }
            }
        }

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
        EnvGuard::check_sql(self.profile.env, self.profile.read_only, sql)?;
        let batches = split_batches(sql, SqlDialectKind::TSql);
        if batches.is_empty() {
            return Err(DbError::InvalidArgument("no executable T-SQL batches".into()));
        }

        self.cancel_flag.store(false, Ordering::SeqCst);
        let started = Instant::now();
        let mut output = QueryOutput::default();

        for (idx, batch) in batches.iter().enumerate() {
            if self.cancel_flag.load(Ordering::SeqCst) {
                return Err(DbError::Cancelled);
            }
            let remaining = timeout_secs
                .filter(|&s| s > 0)
                .map(|s| s.saturating_sub(started.elapsed().as_secs()).max(1));
            let counts = self.stream_raw_query_with_timeout(
                batch,
                chunk_rows.max(1),
                remaining,
                on_chunk,
            )?;
            if counts.is_empty() {
                output.messages.push(QueryMessage {
                    severity: MessageSeverity::Info,
                    line: None,
                    text: format!("Batch {} completed.", idx + 1),
                });
            } else {
                for count in counts {
                    output.messages.push(QueryMessage {
                        severity: MessageSeverity::Info,
                        line: None,
                        text: format!("{count} row(s) returned."),
                    });
                }
            }
        }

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

    fn monitor_snapshot(&self) -> Result<DbaMonitorSnapshot, DbError> {
        crate::monitor::collect_mssql_monitor(self)
    }

    fn kill_session(&self, session_id: &str) -> Result<String, DbError> {
        let spid = session_id
            .trim()
            .parse::<u16>()
            .map_err(|_| DbError::InvalidArgument(format!("invalid MSSQL SPID '{session_id}'")))?;
        if spid == 0 {
            return Err(DbError::InvalidArgument("cannot KILL SPID 0".into()));
        }
        self.run_raw_query(&format!("KILL {spid};"), 0)?;
        Ok(format!("Issued KILL {spid} on MSSQL."))
    }

    fn list_nodes(&self, parent: Option<&str>) -> Result<Vec<CatalogNode>, DbError> {
        if parent.is_none() {
            return Ok(vec![
                folder_node("folder:tables", "Tables"),
                folder_node("folder:views", "Views"),
                folder_node("folder:procedures", "Stored Procedures"),
                folder_node("folder:functions", "Functions"),
                folder_node("folder:triggers", "Triggers"),
            ]);
        }

        let (sql, kind) = match parent {
            Some("folder:tables") => (SYS_TABLES_SQL.to_string(), CatalogNodeKind::Table),
            Some("folder:views") => (sys_objects_by_types("'V'"), CatalogNodeKind::View),
            Some("folder:procedures") => (sys_objects_by_types("'P'"), CatalogNodeKind::Procedure),
            Some("folder:functions") => (
                sys_objects_by_types("'FN', 'IF', 'TF'"),
                CatalogNodeKind::Function,
            ),
            Some("folder:triggers") => (sys_objects_by_types("'TR'"), CatalogNodeKind::Trigger),
            _ => return Ok(Vec::new()),
        };

        let sets = self.run_raw_query(&sql, 0)?;
        let Some((rs, _)) = sets.first() else {
            return Ok(Vec::new());
        };
        let mut nodes = Vec::with_capacity(rs.row_count());
        for row_idx in 0..rs.row_count() {
            let schema = rs.format_cell(row_idx, 0).into_owned();
            let name = rs.format_cell(row_idx, 1).into_owned();
            nodes.push(CatalogNode {
                id: format!("{schema}.{name}"),
                parent_id: parent.map(ToString::to_string),
                label: name,
                kind,
                has_children: false,
                badge: Some(schema),
            });
        }
        Ok(nodes)
    }

    fn list_databases(&self) -> Result<Vec<String>, DbError> {
        let sets = self.run_raw_query(SYS_DATABASES_SQL, 0)?;
        let Some((rs, _)) = sets.first() else {
            return Ok(Vec::new());
        };
        let mut dbs = Vec::with_capacity(rs.row_count());
        for row_idx in 0..rs.row_count() {
            dbs.push(rs.format_cell(row_idx, 0).into_owned());
        }
        Ok(dbs)
    }

    fn inspect_table(&self, schema: &str, table: &str) -> Result<TableSchemaInfo, DbError> {
        crate::schema::inspect_mssql_table(self, schema, table)
    }

    fn explain_plan(&self, sql: &str, actual: bool) -> Result<(QueryOutput, String), DbError> {
        crate::plan::run_explain_plan(self, sql, actual)
    }

    fn programmable(&self) -> Option<&dyn ProgrammableExt> {
        Some(self)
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

fn sys_objects_by_types(type_list: &str) -> String {
    format!(
        "SELECT s.name AS schema_name, o.name AS object_name
         FROM sys.objects o
         INNER JOIN sys.schemas s ON o.schema_id = s.schema_id
         WHERE o.is_ms_shipped = 0 AND o.type IN ({type_list})
         ORDER BY s.name, o.name;"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbase_core::EnvTier;

    #[test]
    fn builds_sql_auth_config_with_port_and_named_instance() {
        let mut profile = ConnectionProfile::mssql(
            "ERP",
            "10.0.0.10",
            1433,
            "ERP_DB",
            EnvTier::Staging,
            AuthMode::SqlPassword {
                username: "sa".into(),
            },
            true,
        );
        let secret = RuntimeSecret::with_password("P@ssw0rd!");
        let cfg = build_mssql_config(&profile, &secret).expect("build config");
        assert_eq!(cfg.datasource_string(), "tcp:10.0.0.10,1433");

        profile.instance_name = Some("SQLEXPRESS".into());
        let cfg_inst = build_mssql_config(&profile, &secret).expect("build named config");
        assert_eq!(cfg_inst.datasource_string(), "tcp:10.0.0.10\\SQLEXPRESS");
    }

    #[test]
    fn rejects_sql_auth_without_password_in_secret() {
        let profile = ConnectionProfile::mssql(
            "ERP",
            "localhost",
            1433,
            "master",
            EnvTier::Dev,
            AuthMode::SqlPassword {
                username: "sa".into(),
            },
            false,
        );
        let err = build_mssql_config(&profile, &RuntimeSecret::empty())
            .expect_err("must require password");
        assert!(matches!(err, DbError::InvalidArgument(_)));
    }

    #[test]
    fn builds_windows_integrated_config_without_password() {
        let profile = ConnectionProfile::mssql(
            "LocalWin",
            "localhost",
            1433,
            "master",
            EnvTier::Dev,
            AuthMode::WindowsIntegrated,
            true,
        );
        assert!(build_mssql_config(&profile, &RuntimeSecret::empty()).is_ok());
    }

    #[test]
    fn metadata_queries_avoid_invalid_columns_and_preserve_param_lengths() {
        use crate::metadata::{SYS_DEPENDENCIES_SQL, SYS_PARAMETERS_SQL, SYS_SERVER_VERSION_SQL};
        assert!(!SYS_DEPENDENCIES_SQL.contains("is_updated"));
        assert!(SYS_DEPENDENCIES_SQL.contains("is_caller_dependent"));
        assert!(SYS_PARAMETERS_SQL.contains("(MAX)"));
        assert!(SYS_SERVER_VERSION_SQL.contains("ProductVersion"));
    }
}
