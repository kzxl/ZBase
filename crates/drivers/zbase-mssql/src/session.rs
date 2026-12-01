use crate::decode::{map_ms_err, rows_to_result_set};
use crate::metadata::{
    SYS_DATABASES_SQL, SYS_DEPENDENCIES_SQL, SYS_PARAMETERS_SQL, SYS_PROGRAMMABLES_SQL,
    SYS_SERVER_VERSION_SQL, SYS_TABLES_SQL,
};
use crate::sp_runner::{build_deploy_script, supports_create_or_alter};
use futures_util::stream::TryStreamExt;
use mssql_rs::{AuthMethod, Client, Column, Config, QueryItem, Row};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;
use zbase_core::{
    AuthMode, CatalogNode, CatalogNodeKind, ConnectionProfile, DbError, DbSession, EnvGuard,
    MessageSeverity, ObjectDependency, ParameterDef, ParameterDirection, ProgrammableExt,
    ProgrammableKind, ProgrammableObject, QueryMessage, QueryOutput, ResultSet, RuntimeSecret,
};
use zbase_dialect::{split_batches, SqlDialectKind};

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
    profile: ConnectionProfile,
    server_version: String,
    rt: tokio::runtime::Runtime,
    client: Mutex<Client>,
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
            rt,
            client: Mutex::new(client),
        };
        if let Ok(sets) = sess.run_raw_query(SYS_SERVER_VERSION_SQL) {
            if let Some(rs) = sets.first() {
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

    fn run_raw_query(&self, sql: &str) -> Result<Vec<ResultSet>, DbError> {
        let mut client = self.client.lock().unwrap_or_else(|e| e.into_inner());
        self.rt.block_on(async move {
            let mut stream = client.simple_query_compat(sql);
            let mut sets: Vec<(Vec<Column>, Vec<Row>)> = Vec::new();

            while let Some(item) = stream.try_next().await.map_err(map_ms_err)? {
                match item {
                    QueryItem::Metadata(meta) => {
                        sets.push((meta.columns().to_vec(), Vec::new()));
                    }
                    QueryItem::Row(row) => {
                        if sets.is_empty() {
                            sets.push((row.columns().to_vec(), Vec::new()));
                        }
                        if let Some((_, rows)) = sets.last_mut() {
                            rows.push(row);
                        }
                    }
                }
            }

            let mut out = Vec::with_capacity(sets.len());
            for (cols, rows) in sets {
                out.push(rows_to_result_set(&cols, &rows)?);
            }
            Ok(out)
        })
    }
}

impl DbSession for MssqlSession {
    fn profile(&self) -> &ConnectionProfile {
        &self.profile
    }

    fn execute(&self, sql: &str) -> Result<QueryOutput, DbError> {
        EnvGuard::check_sql(self.profile.env, self.profile.read_only, sql)?;
        let batches = split_batches(sql, SqlDialectKind::TSql);
        if batches.is_empty() {
            return Err(DbError::InvalidArgument("no executable T-SQL batches".into()));
        }

        let started = Instant::now();
        let mut output = QueryOutput::default();

        for (idx, batch) in batches.iter().enumerate() {
            let sets = self.run_raw_query(batch)?;
            if sets.is_empty() {
                output.messages.push(QueryMessage {
                    severity: MessageSeverity::Info,
                    line: None,
                    text: format!("Batch {} completed.", idx + 1),
                });
            } else {
                for rs in sets {
                    let count = rs.row_count();
                    output.result_sets.push(rs);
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

        let sets = self.run_raw_query(&sql)?;
        let Some(rs) = sets.first() else {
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
        let sets = self.run_raw_query(SYS_DATABASES_SQL)?;
        let Some(rs) = sets.first() else {
            return Ok(Vec::new());
        };
        let mut dbs = Vec::with_capacity(rs.row_count());
        for row_idx in 0..rs.row_count() {
            dbs.push(rs.format_cell(row_idx, 0).into_owned());
        }
        Ok(dbs)
    }

    fn programmable(&self) -> Option<&dyn ProgrammableExt> {
        Some(self)
    }
}

impl ProgrammableExt for MssqlSession {
    fn list_programmables(&self) -> Result<Vec<ProgrammableObject>, DbError> {
        let mut param_map: HashMap<String, Vec<ParameterDef>> = HashMap::new();
        if let Some(param_rs) = self.run_raw_query(SYS_PARAMETERS_SQL)?.first() {
            for r in 0..param_rs.row_count() {
                let schema = param_rs.format_cell(r, 0).into_owned();
                let obj_name = param_rs.format_cell(r, 1).into_owned();
                let p_name = param_rs.format_cell(r, 3).into_owned();
                let sql_type = param_rs.format_cell(r, 4).into_owned();
                let is_output = param_rs.format_cell(r, 5) == "true";
                let has_default = param_rs.format_cell(r, 6) == "true";
                param_map
                    .entry(format!("{schema}.{obj_name}"))
                    .or_default()
                    .push(ParameterDef {
                        name: p_name,
                        sql_type,
                        direction: if is_output {
                            ParameterDirection::InOut
                        } else {
                            ParameterDirection::In
                        },
                        has_default,
                        default_expr: None,
                    });
            }
        }

        let sets = self.run_raw_query(SYS_PROGRAMMABLES_SQL)?;
        let Some(rs) = sets.first() else {
            return Ok(Vec::new());
        };

        let mut out = Vec::with_capacity(rs.row_count());
        for r in 0..rs.row_count() {
            let schema = rs.format_cell(r, 0).into_owned();
            let name = rs.format_cell(r, 1).into_owned();
            let kind_raw = rs.format_cell(r, 2);
            let kind = ProgrammableKind::from_str_name(kind_raw.trim())
                .unwrap_or(ProgrammableKind::Procedure);
            let definition = rs.format_cell(r, 3).into_owned();
            let key = format!("{schema}.{name}");
            let parameters = param_map.remove(&key).unwrap_or_default();
            out.push(ProgrammableObject {
                schema,
                name,
                kind,
                definition,
                parameters,
            });
        }
        Ok(out)
    }

    fn get_definition(&self, schema: &str, name: &str) -> Result<ProgrammableObject, DbError> {
        self.list_programmables()?
            .into_iter()
            .find(|p| p.schema.eq_ignore_ascii_case(schema) && p.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| DbError::Query(format!("programmable '{schema}.{name}' not found")))
    }

    fn get_dependencies(&self) -> Result<Vec<ObjectDependency>, DbError> {
        let sets = self.run_raw_query(SYS_DEPENDENCIES_SQL)?;
        let Some(rs) = sets.first() else {
            return Ok(Vec::new());
        };
        let mut out = Vec::with_capacity(rs.row_count());
        for r in 0..rs.row_count() {
            out.push(ObjectDependency {
                caller_key: rs.format_cell(r, 0).into_owned(),
                callee_key: rs.format_cell(r, 1).into_owned(),
                relation: rs.format_cell(r, 2).into_owned(),
            });
        }
        Ok(out)
    }

    fn build_deploy_sql(&self, _kind: ProgrammableKind, definition: &str) -> String {
        build_deploy_script(definition, supports_create_or_alter(&self.server_version))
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
        assert!(!SYS_DEPENDENCIES_SQL.contains("is_updated"));
        assert!(SYS_DEPENDENCIES_SQL.contains("is_caller_dependent"));
        assert!(SYS_PARAMETERS_SQL.contains("(MAX)"));
        assert!(SYS_SERVER_VERSION_SQL.contains("ProductVersion"));
    }
}
