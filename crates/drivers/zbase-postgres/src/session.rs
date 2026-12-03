use crate::decode::{map_pg_err, ColumnarResultBuilder};
use crate::schema::inspect_postgres_table;
use crate::tls::{build_rustls_config, MakeRustlsConnect};
use futures_util::TryStreamExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Notify;
use tokio_postgres::types::ToSql;
use tokio_postgres::{CancelToken, Client, Config, NoTls};
use zbase_core::{
    AuthMode, CatalogNode, CatalogNodeKind, ConnectionProfile, DbError, DbSession,
    DbaMonitorSnapshot, EnvGuard, MessageSeverity, ProgrammableExt, QueryCancelHandle,
    QueryMessage, QueryOutput, ResultSet, RuntimeSecret, SslMode, TableSchemaInfo,
};
use zbase_dialect::{split_batches, SqlDialectKind};

pub const DEFAULT_MAX_ROWS: usize = 50_000;

/// Builds a `tokio_postgres::Config` from `ConnectionProfile` and ephemeral `RuntimeSecret`.
pub fn build_postgres_config(
    profile: &ConnectionProfile,
    secret: &RuntimeSecret,
) -> Result<Config, DbError> {
    if profile.host.trim().is_empty() {
        return Err(DbError::InvalidArgument("PostgreSQL host cannot be empty".into()));
    }
    let mut cfg = Config::new();
    cfg.host(profile.host.trim());
    cfg.port(if profile.port == 0 { 5432 } else { profile.port });
    if !profile.database.trim().is_empty() {
        cfg.dbname(profile.database.trim());
    }
    cfg.application_name("ZBase");

    match &profile.auth {
        AuthMode::SqlPassword { username } => {
            if username.trim().is_empty() {
                return Err(DbError::InvalidArgument(
                    "PostgreSQL username cannot be empty".into(),
                ));
            }
            cfg.user(username.trim());
            if let Some(pw) = secret.password.as_deref() {
                cfg.password(pw);
            }
        }
        AuthMode::None => {
            cfg.user("postgres");
        }
        AuthMode::WindowsIntegrated => {
            return Err(DbError::InvalidArgument(
                "PostgreSQL does not support WindowsIntegrated SSPI auth; use SqlPassword".into(),
            ));
        }
    }
    Ok(cfg)
}

pub struct PostgresSession {
    pub(crate) profile: ConnectionProfile,
    pub(crate) max_rows: usize,
    pub(crate) rt: Arc<tokio::runtime::Runtime>,
    pub(crate) client: Mutex<Client>,
    cancel_token: CancelToken,
    cancel_flag: Arc<AtomicBool>,
    cancel_notify: Arc<Notify>,
}

impl PostgresSession {
    pub fn connect(profile: &ConnectionProfile, secret: &RuntimeSecret) -> Result<Self, DbError> {
        let config = build_postgres_config(profile, secret)?;
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| DbError::Connection(e.to_string()))?;

        let ssl_mode = profile.ssl_mode;
        let trust_cert = profile.trust_cert;
        let ca_path = profile.ca_cert_path.clone();
        let client = rt.block_on(async move {
            let client = match ssl_mode {
                SslMode::Disable => {
                    let (c, conn) = config
                        .connect(NoTls)
                        .await
                        .map_err(|e| DbError::Connection(e.to_string()))?;
                    tokio::spawn(async move {
                        let _ = conn.await;
                    });
                    c
                }
                SslMode::Prefer => {
                    let tls_cfg =
                        build_rustls_config(ssl_mode, trust_cert, ca_path.as_deref())?;
                    match config.connect(MakeRustlsConnect::new(tls_cfg)).await {
                        Ok((c, conn)) => {
                            tokio::spawn(async move {
                                let _ = conn.await;
                            });
                            c
                        }
                        Err(_) => {
                            let (c, conn) = config
                                .connect(NoTls)
                                .await
                                .map_err(|e| DbError::Connection(e.to_string()))?;
                            tokio::spawn(async move {
                                let _ = conn.await;
                            });
                            c
                        }
                    }
                }
                SslMode::Require | SslMode::VerifyCa | SslMode::VerifyFull => {
                    let tls_cfg =
                        build_rustls_config(ssl_mode, trust_cert, ca_path.as_deref())?;
                    let (c, conn) = config
                        .connect(MakeRustlsConnect::new(tls_cfg))
                        .await
                        .map_err(|e| DbError::Connection(e.to_string()))?;
                    tokio::spawn(async move {
                        let _ = conn.await;
                    });
                    c
                }
            };
            Ok::<Client, DbError>(client)
        })?;
        let cancel_token = client.cancel_token();

        Ok(Self {
            profile: profile.clone(),
            max_rows: DEFAULT_MAX_ROWS,
            rt: Arc::new(rt),
            client: Mutex::new(client),
            cancel_token,
            cancel_flag: Arc::new(AtomicBool::new(false)),
            cancel_notify: Arc::new(Notify::new()),
        })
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
        let client = self.client.lock().unwrap_or_else(|e| e.into_inner());
        let cancel_notify = Arc::clone(&self.cancel_notify);
        let cancel_token = self.cancel_token.clone();
        self.rt.block_on(async move {
            let fut = async {
                let stmt = client.prepare(sql).await.map_err(map_pg_err)?;
                let cols = stmt.columns();
                if cols.is_empty() {
                    client.execute(&stmt, &[]).await.map_err(map_pg_err)?;
                    return Ok(Vec::new());
                }

                let mut builder = ColumnarResultBuilder::new(cols);
                let mut truncated = false;
                let empty_params: [&(dyn ToSql + Sync); 0] = [];
                let stream = client
                    .query_raw(&stmt, empty_params)
                    .await
                    .map_err(map_pg_err)?;
                tokio::pin!(stream);
                while let Some(row) = stream.try_next().await.map_err(map_pg_err)? {
                    if max_rows > 0 && builder.row_count() >= max_rows {
                        truncated = true;
                        break;
                    }
                    builder.push_row(&row);
                }
                Ok(vec![(builder.finish(), truncated)])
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
                    let _ = cancel_token.cancel_query(NoTls).await;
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
    ) -> Result<Option<usize>, DbError> {
        let client = self.client.lock().unwrap_or_else(|e| e.into_inner());
        let cancel_notify = Arc::clone(&self.cancel_notify);
        let cancel_token = self.cancel_token.clone();
        let first_limit = chunk_rows.clamp(1, zbase_core::DEFAULT_FIRST_STREAM_CHUNK);

        self.rt.block_on(async move {
            let fut = async {
                let stmt = client.prepare(sql).await.map_err(map_pg_err)?;
                let cols = stmt.columns();
                if cols.is_empty() {
                    client.execute(&stmt, &[]).await.map_err(map_pg_err)?;
                    return Ok(None);
                }

                let mut builder = ColumnarResultBuilder::new(cols);
                let mut total = 0usize;
                let mut emitted = 0usize;
                let mut stopped_early = false;
                let empty_params: [&(dyn ToSql + Sync); 0] = [];
                let stream = client
                    .query_raw(&stmt, empty_params)
                    .await
                    .map_err(map_pg_err)?;
                tokio::pin!(stream);
                while let Some(row) = stream.try_next().await.map_err(map_pg_err)? {
                    builder.push_row(&row);
                    total += 1;
                    let limit = if emitted == 0 { first_limit } else { chunk_rows };
                    if limit > 0 && builder.row_count() >= limit {
                        let rs = builder.take_chunk();
                        emitted += 1;
                        if !on_chunk(rs, false) {
                            stopped_early = true;
                            break;
                        }
                    }
                }
                if !stopped_early {
                    let _ = on_chunk(builder.finish(), true);
                }
                Ok(Some(total))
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
                    let _ = cancel_token.cancel_query(NoTls).await;
                    Err(DbError::Timeout(timeout_secs.unwrap_or(0)))
                }
            }
        })
    }
}

impl DbSession for PostgresSession {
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
        let batches = split_batches(sql, SqlDialectKind::Postgres);
        if batches.is_empty() {
            return Err(DbError::InvalidArgument("no executable PostgreSQL statements".into()));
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
                    text: format!("Statement {} completed.", idx + 1),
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
        let batches = split_batches(sql, SqlDialectKind::Postgres);
        if batches.is_empty() {
            return Err(DbError::InvalidArgument("no executable PostgreSQL statements".into()));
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
            match self.stream_raw_query_with_timeout(batch, chunk_rows.max(1), remaining, on_chunk)? {
                None => output.messages.push(QueryMessage {
                    severity: MessageSeverity::Info,
                    line: None,
                    text: format!("Statement {} completed.", idx + 1),
                }),
                Some(count) => output.messages.push(QueryMessage {
                    severity: MessageSeverity::Info,
                    line: None,
                    text: format!("{count} row(s) returned."),
                }),
            }
        }
        output.elapsed_ms = started.elapsed().as_millis() as u64;
        Ok(output)
    }

    fn cancel_handle(&self) -> Option<QueryCancelHandle> {
        let flag = Arc::clone(&self.cancel_flag);
        let notify = Arc::clone(&self.cancel_notify);
        let rt = Arc::clone(&self.rt);
        let token = self.cancel_token.clone();
        Some(QueryCancelHandle::new(move || {
            flag.store(true, Ordering::SeqCst);
            notify.notify_waiters();
            let tok = token.clone();
            rt.spawn(async move {
                let _ = tok.cancel_query(NoTls).await;
            });
        }))
    }

    fn monitor_snapshot(&self) -> Result<DbaMonitorSnapshot, DbError> {
        crate::monitor::collect_postgres_monitor(self)
    }

    fn kill_session(&self, session_id: &str) -> Result<String, DbError> {
        let pid = session_id
            .trim()
            .parse::<i32>()
            .map_err(|_| DbError::InvalidArgument(format!("invalid PostgreSQL PID '{session_id}'")))?;
        if pid <= 0 {
            return Err(DbError::InvalidArgument("PostgreSQL PID must be > 0".into()));
        }
        self.run_raw_query(&format!("SELECT pg_cancel_backend({pid});"), 1)?;
        Ok(format!("Requested pg_cancel_backend({pid})."))
    }

    fn list_nodes(&self, parent: Option<&str>) -> Result<Vec<CatalogNode>, DbError> {
        if parent.is_none() {
            return Ok(vec![
                folder_node("folder:tables", "Tables"),
                folder_node("folder:views", "Views"),
                folder_node("folder:functions", "Functions"),
                folder_node("folder:triggers", "Triggers"),
            ]);
        }

        let (sql, kind) = match parent {
            Some("folder:tables") => (
                "SELECT table_schema, table_name FROM information_schema.tables
                 WHERE table_type = 'BASE TABLE'
                   AND table_schema NOT IN ('pg_catalog', 'information_schema')
                 ORDER BY table_schema, table_name;",
                CatalogNodeKind::Table,
            ),
            Some("folder:views") => (
                "SELECT table_schema, table_name FROM information_schema.views
                 WHERE table_schema NOT IN ('pg_catalog', 'information_schema')
                 ORDER BY table_schema, table_name;",
                CatalogNodeKind::View,
            ),
            Some("folder:functions") => (
                "SELECT n.nspname, p.proname FROM pg_catalog.pg_proc p
                 INNER JOIN pg_catalog.pg_namespace n ON n.oid = p.pronamespace
                 WHERE n.nspname NOT IN ('pg_catalog', 'information_schema')
                 ORDER BY n.nspname, p.proname;",
                CatalogNodeKind::Function,
            ),
            Some("folder:triggers") => (
                "SELECT DISTINCT trigger_schema, trigger_name FROM information_schema.triggers
                 WHERE trigger_schema NOT IN ('pg_catalog', 'information_schema')
                 ORDER BY trigger_schema, trigger_name;",
                CatalogNodeKind::Trigger,
            ),
            _ => return Ok(Vec::new()),
        };

        let sets = self.run_raw_query(sql, 0)?;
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
        let sets = self.run_raw_query(
            "SELECT datname FROM pg_catalog.pg_database WHERE datistemplate = false ORDER BY datname;",
            0,
        )?;
        let Some((rs, _)) = sets.first() else {
            return Ok(Vec::new());
        };
        Ok((0..rs.row_count())
            .map(|r| rs.format_cell(r, 0).into_owned())
            .collect())
    }

    fn inspect_table(&self, schema: &str, table: &str) -> Result<TableSchemaInfo, DbError> {
        inspect_postgres_table(self, schema, table)
    }

    fn explain_plan(&self, sql: &str, actual: bool) -> Result<(QueryOutput, String), DbError> {
        let target = sql.trim().trim_end_matches(';');
        if target.is_empty() {
            return Err(DbError::InvalidArgument("cannot explain empty SQL".into()));
        }
        EnvGuard::check_sql(self.profile.env, true, target)?;
        let explain_sql = if actual {
            format!("EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON) {target}")
        } else {
            format!("EXPLAIN (FORMAT JSON) {target}")
        };
        let sets = self.run_raw_query(&explain_sql, 0)?;
        let raw_json = sets
            .first()
            .and_then(|(rs, _)| (0..rs.row_count()).next().map(|r| rs.format_cell(r, 0).into_owned()))
            .ok_or_else(|| DbError::Query("PostgreSQL EXPLAIN returned no JSON payload".into()))?;

        let output = QueryOutput {
            messages: vec![QueryMessage {
                severity: MessageSeverity::Info,
                line: None,
                text: if actual {
                    "PostgreSQL Actual EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON) captured.".into()
                } else {
                    "PostgreSQL Estimated EXPLAIN (FORMAT JSON) captured.".into()
                },
            }],
            ..Default::default()
        };
        Ok((output, raw_json))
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

#[cfg(test)]
mod tests {
    use super::*;
    use zbase_core::EnvTier;

    #[test]
    fn builds_postgres_config_and_rejects_invalid_inputs() {
        let mut prof = ConnectionProfile {
            id: "pg:local".into(),
            name: "Local PG".into(),
            kind: zbase_core::DbKind::Postgres,
            host: "127.0.0.1".into(),
            port: 0,
            database: "erp".into(),
            env: EnvTier::Dev,
            read_only: false,
            auth: AuthMode::SqlPassword {
                username: "postgres".into(),
            },
            trust_cert: false,
            instance_name: None,
            pinned: false,
            last_used_at: None,
            save_password: false,
            ssl_mode: SslMode::Prefer,
            ca_cert_path: None,
            ssh_tunnel: None,
        };
        let cfg = build_postgres_config(&prof, &RuntimeSecret::with_password("pw")).expect("cfg");
        assert_eq!(cfg.get_ports(), &[5432]);
        assert_eq!(cfg.get_user(), Some("postgres"));
        assert_eq!(cfg.get_dbname(), Some("erp"));

        prof.auth = AuthMode::WindowsIntegrated;
        assert!(build_postgres_config(&prof, &RuntimeSecret::empty()).is_err());

        prof.host = "  ".into();
        assert!(build_postgres_config(&prof, &RuntimeSecret::empty()).is_err());
    }
}
