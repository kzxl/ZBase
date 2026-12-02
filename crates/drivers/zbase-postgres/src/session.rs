use crate::decode::{map_pg_err, ColumnarResultBuilder};
use crate::schema::{escape_pg_literal, inspect_postgres_table};
use futures_util::TryStreamExt;
use std::sync::Mutex;
use std::time::Instant;
use tokio_postgres::types::ToSql;
use tokio_postgres::{Client, Config, NoTls};
use zbase_core::{
    AuthMode, CatalogNode, CatalogNodeKind, ConnectionProfile, DbError, DbSession, EnvGuard,
    MessageSeverity, ObjectDependency, ProgrammableExt, ProgrammableKind, ProgrammableObject,
    QueryMessage, QueryOutput, ResultSet, RuntimeSecret, TableSchemaInfo,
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
    pub(crate) rt: tokio::runtime::Runtime,
    pub(crate) client: Mutex<Client>,
}

impl PostgresSession {
    pub fn connect(profile: &ConnectionProfile, secret: &RuntimeSecret) -> Result<Self, DbError> {
        let config = build_postgres_config(profile, secret)?;
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| DbError::Connection(e.to_string()))?;

        let client = rt.block_on(async move {
            let (client, connection) = config
                .connect(NoTls)
                .await
                .map_err(|e| DbError::Connection(e.to_string()))?;
            tokio::spawn(async move {
                let _ = connection.await;
            });
            Ok::<Client, DbError>(client)
        })?;

        Ok(Self {
            profile: profile.clone(),
            max_rows: DEFAULT_MAX_ROWS,
            rt,
            client: Mutex::new(client),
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
        let client = self.client.lock().unwrap_or_else(|e| e.into_inner());
        self.rt.block_on(async move {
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
        })
    }
}

impl DbSession for PostgresSession {
    fn profile(&self) -> &ConnectionProfile {
        &self.profile
    }

    fn execute(&self, sql: &str) -> Result<QueryOutput, DbError> {
        EnvGuard::check_sql(self.profile.env, self.profile.read_only, sql)?;
        let batches = split_batches(sql, SqlDialectKind::Postgres);
        if batches.is_empty() {
            return Err(DbError::InvalidArgument("no executable PostgreSQL statements".into()));
        }

        let started = Instant::now();
        let mut output = QueryOutput::default();
        for (idx, batch) in batches.iter().enumerate() {
            let sets = self.run_raw_query(batch, self.max_rows)?;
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

impl ProgrammableExt for PostgresSession {
    fn list_programmables(&self) -> Result<Vec<ProgrammableObject>, DbError> {
        let sql = "SELECT table_schema, table_name, 'VIEW' AS kind,
                          'CREATE OR REPLACE VIEW \"' || table_schema || '\".\"' || table_name || '\" AS\n' || COALESCE(view_definition, '') AS def
                   FROM information_schema.views
                   WHERE table_schema NOT IN ('pg_catalog', 'information_schema')
                   UNION ALL
                   SELECT n.nspname, p.proname, 'FUNCTION' AS kind,
                          COALESCE(pg_catalog.pg_get_functiondef(p.oid), '') AS def
                   FROM pg_catalog.pg_proc p
                   INNER JOIN pg_catalog.pg_namespace n ON n.oid = p.pronamespace
                   WHERE n.nspname NOT IN ('pg_catalog', 'information_schema')
                   ORDER BY 1, 2;";
        let sets = self.run_raw_query(sql, 0)?;
        let Some((rs, _)) = sets.first() else {
            return Ok(Vec::new());
        };
        let mut objs = Vec::with_capacity(rs.row_count());
        for r in 0..rs.row_count() {
            let kind_str = rs.format_cell(r, 2);
            let kind = if kind_str == "VIEW" {
                ProgrammableKind::View
            } else {
                ProgrammableKind::Function
            };
            objs.push(ProgrammableObject {
                schema: rs.format_cell(r, 0).into_owned(),
                name: rs.format_cell(r, 1).into_owned(),
                kind,
                definition: rs.format_cell(r, 3).into_owned(),
                parameters: Vec::new(),
            });
        }
        Ok(objs)
    }

    fn get_definition(&self, schema: &str, name: &str) -> Result<ProgrammableObject, DbError> {
        let sch = escape_pg_literal(schema);
        let nm = escape_pg_literal(name);
        self.list_programmables()?
            .into_iter()
            .find(|p| p.schema.eq_ignore_ascii_case(&sch) && p.name.eq_ignore_ascii_case(&nm))
            .ok_or_else(|| DbError::Query(format!("programmable '{schema}.{name}' not found")))
    }

    fn get_dependencies(&self) -> Result<Vec<ObjectDependency>, DbError> {
        Ok(Vec::new())
    }

    fn build_deploy_sql(&self, _kind: ProgrammableKind, definition: &str) -> String {
        definition.to_string()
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
