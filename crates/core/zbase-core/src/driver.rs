use crate::catalog::{
    CatalogNode, DbKind, EnvTier, ObjectDependency, ProgrammableKind, ProgrammableObject,
    TableSchemaInfo,
};
use crate::driver_uri::{is_mongo_uri, mask_uri_credentials, strip_uri_credentials};
use crate::error::DbError;
pub use crate::guard::EnvGuard;
use crate::monitor::{DbaMonitorSnapshot, QueryCancelHandle};
use crate::ssh_tunnel::{SshTunnelConfig, SslMode};
use crate::value::{QueryOutput, ResultSet};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AuthMode {
    #[default]
    None,
    SqlPassword { username: String },
    WindowsIntegrated,
}

/// Non-secret connection descriptor; credentials live in OS Keychain or local encrypted vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionProfile {
    pub id: String,
    pub name: String,
    pub kind: DbKind,
    pub host: String,
    pub port: u16,
    pub database: String,
    pub env: EnvTier,
    pub read_only: bool,
    #[serde(default)]
    pub auth: AuthMode,
    #[serde(default)]
    pub trust_cert: bool,
    #[serde(default)]
    pub instance_name: Option<String>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub last_used_at: Option<u64>,
    #[serde(default)]
    pub save_password: bool,
    #[serde(default)]
    pub ssl_mode: SslMode,
    #[serde(default)]
    pub ca_cert_path: Option<String>,
    #[serde(default)]
    pub ssh_tunnel: Option<SshTunnelConfig>,
}

impl ConnectionProfile {
    pub fn sqlite_memory(name: &str) -> Self {
        Self {
            id: format!("sqlite:{name}"),
            name: name.to_string(),
            kind: DbKind::Sqlite,
            host: ":memory:".to_string(),
            port: 0,
            database: "main".to_string(),
            env: EnvTier::Dev,
            read_only: false,
            auth: AuthMode::None,
            trust_cert: false,
            instance_name: None,
            pinned: false,
            last_used_at: None,
            save_password: false,
            ssl_mode: SslMode::Disable,
            ca_cert_path: None,
            ssh_tunnel: None,
        }
    }

    pub fn mssql(
        name: impl Into<String>,
        host: impl Into<String>,
        port: u16,
        database: impl Into<String>,
        env: EnvTier,
        auth: AuthMode,
        trust_cert: bool,
    ) -> Self {
        let name_s = name.into();
        let host_s = host.into();
        let db_s = database.into();
        Self {
            id: format!("mssql:{host_s}:{port}/{db_s}"),
            name: name_s,
            kind: DbKind::Mssql,
            host: host_s,
            port,
            database: db_s,
            env,
            read_only: false,
            auth,
            trust_cert,
            instance_name: None,
            pinned: false,
            last_used_at: None,
            save_password: false,
            ssl_mode: SslMode::Prefer,
            ca_cert_path: None,
            ssh_tunnel: None,
        }
    }

    pub fn mongo(
        name: impl Into<String>,
        host: impl Into<String>,
        port: u16,
        database: impl Into<String>,
        env: EnvTier,
        auth: AuthMode,
        trust_cert: bool,
    ) -> Self {
        let name_s = name.into();
        let host_s = host.into();
        let db_s = database.into();
        let safe_host = strip_uri_credentials(&host_s);
        let id = if is_mongo_uri(&host_s) {
            format!("mongo:{safe_host}/{db_s}")
        } else {
            format!("mongo:{host_s}:{port}/{db_s}")
        };
        Self {
            id,
            name: name_s,
            kind: DbKind::Mongo,
            host: host_s,
            port,
            database: db_s,
            env,
            read_only: false,
            auth,
            trust_cert,
            instance_name: None,
            pinned: false,
            last_used_at: None,
            save_password: false,
            ssl_mode: SslMode::Prefer,
            ca_cert_path: None,
            ssh_tunnel: None,
        }
    }

    pub fn requires_password(&self) -> bool {
        matches!(self.auth, AuthMode::SqlPassword { .. })
    }

    pub fn display_subtitle(&self) -> String {
        if self.kind == DbKind::Sqlite {
            return self.host.clone();
        }
        if self.kind == DbKind::Mongo && is_mongo_uri(&self.host) {
            let masked = mask_uri_credentials(&self.host);
            let mut out = if self.database.trim().is_empty() {
                masked
            } else {
                format!("{masked}/{}", self.database.trim())
            };
            if let AuthMode::SqlPassword { username } = &self.auth {
                if !username.is_empty() {
                    out.push_str(" · ");
                    out.push_str(username);
                }
            }
            return out;
        }
        let mut out = match self.instance_name.as_deref() {
            Some(inst) if !inst.is_empty() && self.kind == DbKind::Mssql => {
                format!("{}\\{}:{}/{}", self.host, inst, self.port, self.database)
            }
            _ => format!("{}:{}/{}", self.host, self.port, self.database),
        };
        if let Some(inst) = self.instance_name.as_deref() {
            if !inst.is_empty() && self.kind == DbKind::Mongo {
                out.push_str(" · authSource=");
                out.push_str(inst);
            }
        }
        match &self.auth {
            AuthMode::WindowsIntegrated => out.push_str(" · SSPI"),
            AuthMode::SqlPassword { username } if !username.is_empty() => {
                out.push_str(" · ");
                out.push_str(username);
            }
            _ => {}
        }
        out
    }

    pub fn make_unique_id(
        kind: DbKind,
        host: &str,
        port: u16,
        database: &str,
        instance: Option<&str>,
        username: &str,
        existing_ids: &[&str],
    ) -> String {
        let mut base = if kind == DbKind::Sqlite {
            format!("sqlite:{host}")
        } else {
            let host_key = if kind == DbKind::Mongo && is_mongo_uri(host) {
                strip_uri_credentials(host)
            } else {
                host.to_string()
            };
            let mut s = if kind == DbKind::Mongo && is_mongo_uri(host) {
                format!("{}:{host_key}/{database}", kind.as_str())
            } else {
                format!("{}:{host_key}:{port}/{database}", kind.as_str())
            };
            if let Some(inst) = instance.filter(|i| !i.is_empty()) {
                s.push('/');
                s.push_str(inst);
            }
            if !username.is_empty() {
                s.push('@');
                s.push_str(username);
            }
            s
        };
        if !existing_ids.contains(&base.as_str()) {
            return base;
        }
        let mut suffix = 2usize;
        loop {
            let candidate = format!("{base}-{suffix}");
            if !existing_ids.contains(&candidate.as_str()) {
                base = candidate;
                return base;
            }
            suffix += 1;
        }
    }
}

/// Ephemeral in-memory secret material; intentionally non-Serializable and redacted in `Debug`.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct RuntimeSecret {
    pub password: Option<String>,
    pub ssh_secret: Option<String>,
}

impl RuntimeSecret {
    pub fn empty() -> Self {
        Self {
            password: None,
            ssh_secret: None,
        }
    }

    pub fn with_password(password: impl Into<String>) -> Self {
        Self {
            password: Some(password.into()),
            ssh_secret: None,
        }
    }
}

impl fmt::Debug for RuntimeSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RuntimeSecret(***)")
    }
}

pub fn save_profiles(path: &Path, profiles: &[ConnectionProfile]) -> Result<(), DbError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(profiles)
        .map_err(|e| DbError::InvalidArgument(e.to_string()))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, &json)?;
    if fs::rename(&tmp, path).is_err() {
        fs::write(path, &json)?;
        let _ = fs::remove_file(&tmp);
    }
    Ok(())
}

pub fn load_profiles(path: &Path) -> Result<Vec<ConnectionProfile>, DbError> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = fs::read_to_string(path)?;
    serde_json::from_str(&raw).map_err(|e| DbError::InvalidArgument(e.to_string()))
}

/// Core factory trait implemented by each database engine adapter.
pub trait DbDriver: Send + Sync {
    fn kind(&self) -> DbKind;

    fn connect(&self, profile: &ConnectionProfile) -> Result<Box<dyn DbSession>, DbError> {
        self.connect_with_secret(profile, &RuntimeSecret::empty())
    }

    fn connect_with_secret(
        &self,
        profile: &ConnectionProfile,
        secret: &RuntimeSecret,
    ) -> Result<Box<dyn DbSession>, DbError>;
}

/// Dedicated session bound to a single workspace tab so transactions and cancellation stay isolated.
pub trait DbSession: Send {
    fn profile(&self) -> &ConnectionProfile;
    fn execute(&self, sql: &str) -> Result<QueryOutput, DbError>;
    fn list_nodes(&self, parent: Option<&str>) -> Result<Vec<CatalogNode>, DbError>;
    fn list_databases(&self) -> Result<Vec<String>, DbError> {
        let db = self.profile().database.trim();
        if db.is_empty() {
            Ok(Vec::new())
        } else {
            Ok(vec![db.to_string()])
        }
    }
    fn inspect_table(&self, _schema: &str, _table: &str) -> Result<TableSchemaInfo, DbError> {
        Err(DbError::Unsupported(
            "table schema inspection unavailable".into(),
        ))
    }
    /// Captures an Estimated (`actual = false`) or Actual (`actual = true`) execution plan payload.
    fn explain_plan(&self, _sql: &str, _actual: bool) -> Result<(QueryOutput, String), DbError> {
        Err(DbError::Unsupported(
            "execution plan capture unavailable".into(),
        ))
    }
    /// Returns a thread-safe handle to cancel an in-flight query on this session.
    fn cancel_handle(&self) -> Option<QueryCancelHandle> {
        None
    }
    /// Executes SQL with an optional wall-clock timeout in seconds (`None` = no timeout).
    fn execute_with_timeout(
        &self,
        sql: &str,
        _timeout_secs: Option<u64>,
    ) -> Result<QueryOutput, DbError> {
        self.execute(sql)
    }
    /// Streams result sets chunk-by-chunk (`on_chunk(chunk, is_last_chunk_of_set)`). Returning
    /// `false` from `on_chunk` requests early termination of remaining rows.
    fn execute_streaming(
        &self,
        sql: &str,
        timeout_secs: Option<u64>,
        _chunk_rows: usize,
        on_chunk: &mut dyn FnMut(ResultSet, bool) -> bool,
    ) -> Result<QueryOutput, DbError> {
        let mut out = self.execute_with_timeout(sql, timeout_secs)?;
        let sets = std::mem::take(&mut out.result_sets);
        for rs in sets {
            if !on_chunk(rs, true) {
                break;
            }
        }
        Ok(out)
    }
    /// Captures active/blocking sessions and table storage metrics for DBA Monitor.
    fn monitor_snapshot(&self) -> Result<DbaMonitorSnapshot, DbError> {
        Err(DbError::Unsupported("DBA monitor unavailable".into()))
    }
    /// Cancels or terminates a remote server session by its string ID.
    fn kill_session(&self, _session_id: &str) -> Result<String, DbError> {
        Err(DbError::Unsupported(
            "remote session cancellation unavailable".into(),
        ))
    }
    fn programmable(&self) -> Option<&dyn ProgrammableExt> {
        None
    }
}

/// Optional capability trait for engines supporting Stored Procedures, Views, Functions, and dependency metadata.
pub trait ProgrammableExt {
    fn list_programmables(&self) -> Result<Vec<ProgrammableObject>, DbError>;
    fn get_definition(&self, schema: &str, name: &str) -> Result<ProgrammableObject, DbError>;
    fn get_dependencies(&self) -> Result<Vec<ObjectDependency>, DbError>;
    fn build_deploy_sql(&self, kind: ProgrammableKind, definition: &str) -> String;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn runtime_secret_redacts_debug_and_profiles_roundtrip_without_secrets() {
        let secret = RuntimeSecret::with_password("SuperSecret123!");
        assert_eq!(format!("{secret:?}"), "RuntimeSecret(***)");

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!("zbase_profiles_{nanos}.json"));

        let profiles = vec![
            ConnectionProfile::sqlite_memory("local"),
            ConnectionProfile::mssql(
                "ERP Prod", "10.0.0.5", 1433, "ERP_DB", EnvTier::Prod,
                AuthMode::SqlPassword { username: "sa".into() }, true,
            ),
        ];
        save_profiles(&path, &profiles).expect("save profiles");
        let loaded = load_profiles(&path).expect("load profiles");
        assert_eq!(loaded, profiles);
        let _ = fs::remove_file(&path);

        let legacy = r#"[{"id":"mssql:10.0.0.5:1433/DB","name":"Legacy","kind":"Mssql","host":"10.0.0.5","port":1433,"database":"DB","env":"Prod","read_only":true,"auth":{"SqlPassword":{"username":"ro"}},"trust_cert":true}]"#;
        let parsed: Vec<ConnectionProfile> = serde_json::from_str(legacy).expect("legacy json");
        assert!(!parsed[0].pinned && parsed[0].last_used_at.is_none() && !parsed[0].save_password && parsed[0].requires_password());
        assert_eq!(parsed[0].ssl_mode, SslMode::Prefer);
        assert!(parsed[0].ssh_tunnel.is_none());
        assert_eq!(parsed[0].display_subtitle(), "10.0.0.5:1433/DB · ro");
        let id1 = ConnectionProfile::make_unique_id(DbKind::Mssql, "h", 1433, "d", Some("SQLEXPRESS"), "sa", &[]);
        let id2 = ConnectionProfile::make_unique_id(DbKind::Mssql, "h", 1433, "d", Some("SQLEXPRESS"), "sa", &[&id1]);
        assert_eq!(id1, "mssql:h:1433/d/SQLEXPRESS@sa");
        assert_eq!(id2, "mssql:h:1433/d/SQLEXPRESS@sa-2");

        let mut mongo_prof = ConnectionProfile::mongo(
            "Atlas",
            "mongodb+srv://admin:s3cr3t@cluster0.example.mongodb.net/?retryWrites=true",
            27017,
            "orders",
            EnvTier::Staging,
            AuthMode::None,
            false,
        );
        assert_eq!(mongo_prof.kind, DbKind::Mongo);
        assert!(!mongo_prof.id.contains("s3cr3t"));
        let sub = mongo_prof.display_subtitle();
        assert!(sub.contains("admin:***@cluster0.example.mongodb.net"));
        assert!(!sub.contains("s3cr3t"));
        mongo_prof.host = "127.0.0.1".into();
        mongo_prof.instance_name = Some("admin".into());
        assert_eq!(mongo_prof.display_subtitle(), "127.0.0.1:27017/orders · authSource=admin");
    }
}
