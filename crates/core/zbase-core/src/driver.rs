use crate::catalog::{
    CatalogNode, DbKind, EnvTier, ObjectDependency, ProgrammableKind, ProgrammableObject,
    TableSchemaInfo,
};
use crate::error::DbError;
use crate::value::QueryOutput;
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
        }
    }

    pub fn requires_password(&self) -> bool {
        matches!(self.auth, AuthMode::SqlPassword { .. })
    }

    pub fn display_subtitle(&self) -> String {
        if self.kind == DbKind::Sqlite {
            return self.host.clone();
        }
        let mut out = match self.instance_name.as_deref() {
            Some(inst) if !inst.is_empty() => {
                format!("{}\\{}:{}/{}", self.host, inst, self.port, self.database)
            }
            _ => format!("{}:{}/{}", self.host, self.port, self.database),
        };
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
            let mut s = format!("{}:{host}:{port}/{database}", kind.as_str());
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
}

impl RuntimeSecret {
    pub fn empty() -> Self {
        Self { password: None }
    }

    pub fn with_password(password: impl Into<String>) -> Self {
        Self {
            password: Some(password.into()),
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

/// Production and read-only SQL safety guard preventing accidental destructive statements.
pub struct EnvGuard;

impl EnvGuard {
    pub fn check_sql(env: EnvTier, read_only: bool, sql: &str) -> Result<(), DbError> {
        if sql.trim().is_empty() {
            return Err(DbError::InvalidArgument("SQL batch is empty".into()));
        }
        let scrubbed = strip_sql_comments_and_strings(sql);
        let upper = scrubbed.to_ascii_uppercase();
        let trimmed = upper.trim_start();
        if trimmed.is_empty() {
            return Err(DbError::InvalidArgument("SQL batch is empty".into()));
        }

        if read_only && is_mutating_keyword(trimmed) {
            return Err(DbError::GuardBlocked(
                "read-only connection blocks DDL/DML statements".into(),
            ));
        }

        if env == EnvTier::Prod {
            if contains_word(trimmed, "TRUNCATE") || contains_word(trimmed, "DROP") {
                return Err(DbError::GuardBlocked(
                    "PROD guard blocks DROP/TRUNCATE statements without explicit override".into(),
                ));
            }
            if (contains_word(trimmed, "DELETE") || contains_word(trimmed, "UPDATE"))
                && !contains_word(trimmed, "WHERE")
            {
                return Err(DbError::GuardBlocked(
                    "PROD guard blocks DELETE/UPDATE without a WHERE clause".into(),
                ));
            }
        }
        Ok(())
    }
}

fn strip_sql_comments_and_strings(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len());
    let mut chars = sql.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '-' && chars.peek() == Some(&'-') {
            chars.next();
            out.push(' ');
            for c in chars.by_ref() {
                if c == '\n' {
                    out.push('\n');
                    break;
                }
            }
        } else if ch == '/' && chars.peek() == Some(&'*') {
            chars.next();
            out.push(' ');
            while let Some(c) = chars.next() {
                if c == '*' && chars.peek() == Some(&'/') {
                    chars.next();
                    break;
                }
            }
        } else if ch == '\'' {
            out.push(' ');
            while let Some(c) = chars.next() {
                if c == '\'' {
                    if chars.peek() == Some(&'\'') {
                        chars.next();
                    } else {
                        break;
                    }
                }
            }
        } else {
            out.push(ch);
        }
    }

    out
}

fn is_mutating_keyword(upper: &str) -> bool {
    const MUTATING: &[&str] = &[
        "INSERT", "UPDATE", "DELETE", "DROP", "ALTER", "CREATE", "TRUNCATE", "MERGE", "EXEC",
    ];
    MUTATING.iter().any(|kw| contains_word(upper, kw))
}

fn contains_word(haystack: &str, word: &str) -> bool {
    let bytes = haystack.as_bytes();
    let wlen = word.len();
    let mut idx = 0usize;
    while let Some(rel) = haystack[idx..].find(word) {
        let pos = idx + rel;
        let left_ok = pos == 0 || !is_ident_byte(bytes[pos - 1]);
        let right_pos = pos + wlen;
        let right_ok = right_pos >= bytes.len() || !is_ident_byte(bytes[right_pos]);
        if left_ok && right_ok {
            return true;
        }
        idx = pos + wlen;
    }
    false
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn env_guard_blocks_dangerous_prod_and_readonly_queries() {
        assert!(EnvGuard::check_sql(EnvTier::Dev, false, "DROP TABLE dbo.Orders").is_ok());
        assert!(EnvGuard::check_sql(EnvTier::Prod, false, "DROP TABLE dbo.Orders").is_err());
        assert!(EnvGuard::check_sql(EnvTier::Prod, false, "DELETE FROM dbo.Orders").is_err());
        assert!(
            EnvGuard::check_sql(EnvTier::Prod, false, "DELETE FROM dbo.Orders WHERE Id = 1")
                .is_ok()
        );
        assert!(EnvGuard::check_sql(EnvTier::Dev, true, "SELECT * FROM dbo.Orders").is_ok());
        assert!(EnvGuard::check_sql(EnvTier::Dev, true, "UPDATE dbo.Orders SET X = 1").is_err());

        // Strings and comments must not cause false positives or hide missing WHERE.
        assert!(
            EnvGuard::check_sql(
                EnvTier::Dev,
                true,
                "SELECT * FROM Logs WHERE Action = 'INSERT' -- update later"
            )
            .is_ok()
        );
        assert!(
            EnvGuard::check_sql(EnvTier::Prod, false, "DELETE FROM Orders -- WHERE id = 1")
                .is_err()
        );
        assert!(
            EnvGuard::check_sql(EnvTier::Prod, false, "/* note */ DROP TABLE Users").is_err()
        );
        assert!(
            EnvGuard::check_sql(EnvTier::Dev, true, "/* note */ DROP TABLE Users").is_err()
        );
    }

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
                "ERP Prod",
                "10.0.0.5",
                1433,
                "ERP_DB",
                EnvTier::Prod,
                AuthMode::SqlPassword {
                    username: "sa".into(),
                },
                true,
            ),
        ];

        save_profiles(&path, &profiles).expect("save profiles");
        let loaded = load_profiles(&path).expect("load profiles");
        assert_eq!(loaded, profiles);
        let _ = fs::remove_file(&path);

        let legacy = r#"[{"id":"mssql:10.0.0.5:1433/DB","name":"Legacy","kind":"Mssql","host":"10.0.0.5","port":1433,"database":"DB","env":"Prod","read_only":true,"auth":{"SqlPassword":{"username":"ro"}},"trust_cert":true}]"#;
        let parsed: Vec<ConnectionProfile> = serde_json::from_str(legacy).expect("legacy json");
        assert!(!parsed[0].pinned && parsed[0].last_used_at.is_none() && !parsed[0].save_password && parsed[0].requires_password());
        assert_eq!(parsed[0].display_subtitle(), "10.0.0.5:1433/DB · ro");
        let id1 = ConnectionProfile::make_unique_id(DbKind::Mssql, "h", 1433, "d", Some("SQLEXPRESS"), "sa", &[]);
        let id2 = ConnectionProfile::make_unique_id(DbKind::Mssql, "h", 1433, "d", Some("SQLEXPRESS"), "sa", &[&id1]);
        assert_eq!(id1, "mssql:h:1433/d/SQLEXPRESS@sa");
        assert_eq!(id2, "mssql:h:1433/d/SQLEXPRESS@sa-2");
    }
}
