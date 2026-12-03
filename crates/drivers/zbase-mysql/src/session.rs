use crate::decode::{map_mysql_err, ColumnarResultBuilder};
use crate::schema::inspect_mysql_table;
use mysql_async::prelude::Queryable;
use mysql_async::{OptsBuilder, Pool, SslOpts};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Notify;
use zbase_core::{
    AuthMode, CatalogNode, CatalogNodeKind, ConnectionProfile, DbError, DbSession,
    DbaMonitorSnapshot, EnvGuard, MessageSeverity, ProgrammableExt, QueryCancelHandle,
    QueryMessage, QueryOutput, ResultSet, RuntimeSecret, SslMode, TableSchemaInfo,
};
use zbase_dialect::{split_batches, SqlDialectKind};

pub const DEFAULT_MAX_ROWS: usize = 50_000;

/// Builds `mysql_async::OptsBuilder` from `ConnectionProfile` and ephemeral `RuntimeSecret`.
pub fn build_mysql_opts(
    profile: &ConnectionProfile,
    secret: &RuntimeSecret,
) -> Result<OptsBuilder, DbError> {
    if profile.host.trim().is_empty() {
        return Err(DbError::InvalidArgument("MySQL host cannot be empty".into()));
    }
    let port = if profile.port == 0 { 3306 } else { profile.port };
    let mut opts = OptsBuilder::default()
        .ip_or_hostname(profile.host.trim())
        .tcp_port(port);

    if !profile.database.trim().is_empty() {
        opts = opts.db_name(Some(profile.database.trim()));
    }

    match &profile.auth {
        AuthMode::SqlPassword { username } => {
            if username.trim().is_empty() {
                return Err(DbError::InvalidArgument(
                    "MySQL username cannot be empty".into(),
                ));
            }
            opts = opts.user(Some(username.trim()));
            if let Some(pw) = secret.password.as_deref() {
                opts = opts.pass(Some(pw));
            }
        }
        AuthMode::None => {
            opts = opts.user(Some("root"));
        }
        AuthMode::WindowsIntegrated => {
            return Err(DbError::InvalidArgument(
                "MySQL does not support WindowsIntegrated SSPI auth; use SqlPassword".into(),
            ));
        }
    }

    let ssl_opts = match profile.ssl_mode {
        SslMode::Disable => None,
        SslMode::Prefer | SslMode::Require => {
            let mut s = SslOpts::default()
                .with_danger_accept_invalid_certs(true)
                .with_danger_skip_domain_validation(true);
            if let Some(ca) = profile.ca_cert_path.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
                s = s.with_root_certs(vec![PathBuf::from(ca).into()]);
            }
            Some(s)
        }
        SslMode::VerifyCa => {
            let mut s = SslOpts::default()
                .with_danger_accept_invalid_certs(profile.trust_cert)
                .with_danger_skip_domain_validation(true);
            if let Some(ca) = profile.ca_cert_path.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
                s = s.with_root_certs(vec![PathBuf::from(ca).into()]);
            }
            Some(s)
        }
        SslMode::VerifyFull => {
            let mut s = SslOpts::default()
                .with_danger_accept_invalid_certs(profile.trust_cert)
                .with_danger_skip_domain_validation(profile.trust_cert);
            if let Some(ca) = profile.ca_cert_path.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
                s = s.with_root_certs(vec![PathBuf::from(ca).into()]);
            }
            Some(s)
        }
    };
    if let Some(ssl) = ssl_opts {
        opts = opts.ssl_opts(Some(ssl));
    }

    Ok(opts)
}

pub struct MysqlSession {
    pub(crate) profile: ConnectionProfile,
    pub(crate) max_rows: usize,
    pub(crate) rt: Arc<tokio::runtime::Runtime>,
    pool: Pool,
    active_conn_id: Arc<AtomicU64>,
    cancel_flag: Arc<AtomicBool>,
    cancel_notify: Arc<Notify>,
}

impl MysqlSession {
    pub fn connect(profile: &ConnectionProfile, secret: &RuntimeSecret) -> Result<Self, DbError> {
        let opts = build_mysql_opts(profile, secret)?;
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| DbError::Connection(e.to_string()))?;

        let pool = Pool::new(opts);
        rt.block_on(async {
            let conn = pool
                .get_conn()
                .await
                .map_err(|e| DbError::Connection(e.to_string()))?;
            drop(conn);
            Ok::<(), DbError>(())
        })?;

        Ok(Self {
            profile: profile.clone(),
            max_rows: DEFAULT_MAX_ROWS,
            rt: Arc::new(rt),
            pool,
            active_conn_id: Arc::new(AtomicU64::new(0)),
            cancel_flag: Arc::new(AtomicBool::new(false)),
            cancel_notify: Arc::new(Notify::new()),
        })
    }

    pub fn with_max_rows(mut self, max_rows: usize) -> Self {
        self.max_rows = max_rows;
        self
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
        let pool = self.pool.clone();
        let active_conn_id = Arc::clone(&self.active_conn_id);
        let cancel_notify = Arc::clone(&self.cancel_notify);

        self.rt.block_on(async move {
            let mut conn = pool.get_conn().await.map_err(map_mysql_err)?;
            let conn_id = u64::from(conn.id());
            active_conn_id.store(conn_id, Ordering::SeqCst);

            let fut = async {
                let mut result = conn.query_iter(sql).await.map_err(map_mysql_err)?;
                let mut sets = Vec::new();
                while !result.is_empty() {
                    let cols = result.columns_ref().to_vec();
                    if cols.is_empty() {
                        result.for_each(|_| {}).await.map_err(map_mysql_err)?;
                        continue;
                    }
                    let mut builder = ColumnarResultBuilder::new(&cols);
                    let mut truncated = false;
                    result
                        .for_each(|row| {
                            if max_rows > 0 && builder.row_count() >= max_rows {
                                truncated = true;
                            } else {
                                builder.push_row(&row);
                            }
                        })
                        .await
                        .map_err(map_mysql_err)?;
                    sets.push((builder.finish(), truncated));
                }
                Ok(sets)
            };

            let timeout_fut = async {
                match timeout_secs.filter(|&s| s > 0) {
                    Some(secs) => tokio::time::sleep(Duration::from_secs(secs)).await,
                    None => std::future::pending::<()>().await,
                }
            };

            let out = tokio::select! {
                res = fut => res,
                _ = cancel_notify.notified() => {
                    issue_kill_query(&pool, conn_id).await;
                    Err(DbError::Cancelled)
                }
                _ = timeout_fut => {
                    issue_kill_query(&pool, conn_id).await;
                    Err(DbError::Timeout(timeout_secs.unwrap_or(0)))
                }
            };
            active_conn_id.store(0, Ordering::SeqCst);
            out
        })
    }

    pub(crate) fn stream_raw_query_with_timeout(
        &self,
        sql: &str,
        chunk_rows: usize,
        timeout_secs: Option<u64>,
        on_chunk: &mut dyn FnMut(ResultSet, bool) -> bool,
    ) -> Result<Vec<usize>, DbError> {
        let pool = self.pool.clone();
        let active_conn_id = Arc::clone(&self.active_conn_id);
        let cancel_notify = Arc::clone(&self.cancel_notify);
        let first_limit = chunk_rows.clamp(1, zbase_core::DEFAULT_FIRST_STREAM_CHUNK);

        self.rt.block_on(async move {
            let mut conn = pool.get_conn().await.map_err(map_mysql_err)?;
            let conn_id = u64::from(conn.id());
            active_conn_id.store(conn_id, Ordering::SeqCst);

            let fut = async {
                let mut result = conn.query_iter(sql).await.map_err(map_mysql_err)?;
                let mut counts = Vec::new();
                while !result.is_empty() {
                    let cols = result.columns_ref().to_vec();
                    if cols.is_empty() {
                        result.for_each(|_| {}).await.map_err(map_mysql_err)?;
                        continue;
                    }
                    let mut builder = ColumnarResultBuilder::new(&cols);
                    let mut total = 0usize;
                    let mut emitted = 0usize;
                    let mut stopped_early = false;
                    result
                        .for_each(|row| {
                            if stopped_early {
                                return;
                            }
                            builder.push_row(&row);
                            total += 1;
                            let limit = if emitted == 0 { first_limit } else { chunk_rows };
                            if limit > 0 && builder.row_count() >= limit {
                                let rs = builder.take_chunk();
                                emitted += 1;
                                if !on_chunk(rs, false) {
                                    stopped_early = true;
                                }
                            }
                        })
                        .await
                        .map_err(map_mysql_err)?;
                    if !stopped_early {
                        let _ = on_chunk(builder.finish(), true);
                    }
                    counts.push(total);
                }
                Ok(counts)
            };

            let timeout_fut = async {
                match timeout_secs.filter(|&s| s > 0) {
                    Some(secs) => tokio::time::sleep(Duration::from_secs(secs)).await,
                    None => std::future::pending::<()>().await,
                }
            };

            let out = tokio::select! {
                res = fut => res,
                _ = cancel_notify.notified() => {
                    issue_kill_query(&pool, conn_id).await;
                    Err(DbError::Cancelled)
                }
                _ = timeout_fut => {
                    issue_kill_query(&pool, conn_id).await;
                    Err(DbError::Timeout(timeout_secs.unwrap_or(0)))
                }
            };
            active_conn_id.store(0, Ordering::SeqCst);
            out
        })
    }
}

async fn issue_kill_query(pool: &Pool, conn_id: u64) {
    if conn_id == 0 {
        return;
    }
    if let Ok(mut killer) = pool.get_conn().await {
        let _ = killer.query_drop(format!("KILL QUERY {conn_id}")).await;
    }
}

impl DbSession for MysqlSession {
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
        let batches = split_batches(sql, SqlDialectKind::Mysql);
        if batches.is_empty() {
            return Err(DbError::InvalidArgument("no executable MySQL statements".into()));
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
        let batches = split_batches(sql, SqlDialectKind::Mysql);
        if batches.is_empty() {
            return Err(DbError::InvalidArgument("no executable MySQL statements".into()));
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
                    text: format!("Statement {} completed.", idx + 1),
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
        let pool = self.pool.clone();
        let conn_id_ref = Arc::clone(&self.active_conn_id);
        let rt = Arc::clone(&self.rt);
        Some(QueryCancelHandle::new(move || {
            flag.store(true, Ordering::SeqCst);
            notify.notify_waiters();
            let cid = conn_id_ref.load(Ordering::SeqCst);
            let p = pool.clone();
            rt.spawn(async move {
                issue_kill_query(&p, cid).await;
            });
        }))
    }

    fn monitor_snapshot(&self) -> Result<DbaMonitorSnapshot, DbError> {
        crate::monitor::collect_mysql_monitor(self)
    }

    fn kill_session(&self, session_id: &str) -> Result<String, DbError> {
        let cid = session_id
            .trim()
            .parse::<u64>()
            .map_err(|_| DbError::InvalidArgument(format!("invalid MySQL process ID '{session_id}'")))?;
        if cid == 0 {
            return Err(DbError::InvalidArgument("MySQL process ID must be > 0".into()));
        }
        self.run_raw_query(&format!("KILL QUERY {cid};"), 0)?;
        Ok(format!("Issued KILL QUERY {cid} on MySQL."))
    }

    fn list_nodes(&self, parent: Option<&str>) -> Result<Vec<CatalogNode>, DbError> {
        if parent.is_none() {
            return Ok(vec![
                folder_node("folder:tables", "Tables"),
                folder_node("folder:views", "Views"),
                folder_node("folder:procedures", "Procedures"),
                folder_node("folder:functions", "Functions"),
            ]);
        }

        let (sql, kind) = match parent {
            Some("folder:tables") => (
                "SELECT TABLE_SCHEMA, TABLE_NAME FROM information_schema.tables
                 WHERE TABLE_TYPE = 'BASE TABLE'
                   AND TABLE_SCHEMA NOT IN ('mysql', 'information_schema', 'performance_schema', 'sys')
                 ORDER BY TABLE_SCHEMA, TABLE_NAME;",
                CatalogNodeKind::Table,
            ),
            Some("folder:views") => (
                "SELECT TABLE_SCHEMA, TABLE_NAME FROM information_schema.views
                 WHERE TABLE_SCHEMA NOT IN ('mysql', 'information_schema', 'performance_schema', 'sys')
                 ORDER BY TABLE_SCHEMA, TABLE_NAME;",
                CatalogNodeKind::View,
            ),
            Some("folder:procedures") => (
                "SELECT ROUTINE_SCHEMA, ROUTINE_NAME FROM information_schema.routines
                 WHERE ROUTINE_TYPE = 'PROCEDURE'
                   AND ROUTINE_SCHEMA NOT IN ('mysql', 'information_schema', 'performance_schema', 'sys')
                 ORDER BY ROUTINE_SCHEMA, ROUTINE_NAME;",
                CatalogNodeKind::Procedure,
            ),
            Some("folder:functions") => (
                "SELECT ROUTINE_SCHEMA, ROUTINE_NAME FROM information_schema.routines
                 WHERE ROUTINE_TYPE = 'FUNCTION'
                   AND ROUTINE_SCHEMA NOT IN ('mysql', 'information_schema', 'performance_schema', 'sys')
                 ORDER BY ROUTINE_SCHEMA, ROUTINE_NAME;",
                CatalogNodeKind::Function,
            ),
            _ => return Ok(Vec::new()),
        };

        let sets = self.run_raw_query(sql, 0)?;
        let Some((rs, _)) = sets.first() else {
            return Ok(Vec::new());
        };
        let mut nodes = Vec::with_capacity(rs.row_count());
        for r in 0..rs.row_count() {
            let schema = rs.format_cell(r, 0).into_owned();
            let name = rs.format_cell(r, 1).into_owned();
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
        let sets = self.run_raw_query("SHOW DATABASES;", 0)?;
        let Some((rs, _)) = sets.first() else {
            return Ok(Vec::new());
        };
        Ok((0..rs.row_count())
            .map(|r| rs.format_cell(r, 0).into_owned())
            .collect())
    }

    fn inspect_table(&self, schema: &str, table: &str) -> Result<TableSchemaInfo, DbError> {
        inspect_mysql_table(self, schema, table)
    }

    fn explain_plan(&self, sql: &str, actual: bool) -> Result<(QueryOutput, String), DbError> {
        let target = sql.trim().trim_end_matches(';');
        if target.is_empty() {
            return Err(DbError::InvalidArgument("cannot explain empty SQL".into()));
        }
        EnvGuard::check_sql(self.profile.env, true, target)?;
        let explain_sql = format!("EXPLAIN FORMAT=JSON {target}");
        let sets = self.run_raw_query(&explain_sql, 0)?;
        let raw_json = sets
            .first()
            .and_then(|(rs, _)| (0..rs.row_count()).next().map(|r| rs.format_cell(r, 0).into_owned()))
            .ok_or_else(|| DbError::Query("MySQL EXPLAIN returned no JSON payload".into()))?;
        let output = QueryOutput {
            messages: vec![QueryMessage {
                severity: MessageSeverity::Info,
                line: None,
                text: if actual {
                    "MySQL EXPLAIN FORMAT=JSON captured.".into()
                } else {
                    "MySQL Estimated EXPLAIN FORMAT=JSON captured.".into()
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
    fn builds_mysql_opts_and_rejects_invalid_inputs() {
        let mut prof = ConnectionProfile {
            id: "mysql:local".into(),
            name: "Local MySQL".into(),
            kind: zbase_core::DbKind::Mysql,
            host: "127.0.0.1".into(),
            port: 0,
            database: "erp".into(),
            env: EnvTier::Dev,
            read_only: false,
            auth: AuthMode::SqlPassword {
                username: "root".into(),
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
        assert!(build_mysql_opts(&prof, &RuntimeSecret::with_password("pw")).is_ok());

        prof.ssl_mode = SslMode::Disable;
        let opts_disabled = mysql_async::Opts::from(
            build_mysql_opts(&prof, &RuntimeSecret::with_password("pw")).expect("disabled ssl"),
        );
        assert!(opts_disabled.ssl_opts().is_none());

        prof.ssl_mode = SslMode::VerifyFull;
        prof.ca_cert_path = Some("/tmp/ca.pem".into());
        let opts_full = mysql_async::Opts::from(
            build_mysql_opts(&prof, &RuntimeSecret::with_password("pw")).expect("verify full ssl"),
        );
        let ssl = opts_full.ssl_opts().expect("ssl_opts present");
        assert!(!ssl.accept_invalid_certs());
        assert!(!ssl.skip_domain_validation());
        assert_eq!(ssl.root_certs().len(), 1);

        prof.auth = AuthMode::WindowsIntegrated;
        assert!(build_mysql_opts(&prof, &RuntimeSecret::empty()).is_err());

        prof.host = "   ".into();
        assert!(build_mysql_opts(&prof, &RuntimeSecret::empty()).is_err());
    }
}
