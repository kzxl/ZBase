use crate::catalog::{CatalogNode, DbKind, TableSchemaInfo};
use crate::driver::{ConnectionProfile, DbSession, ProgrammableExt};
use crate::error::DbError;
use crate::monitor::{DbaMonitorSnapshot, QueryCancelHandle};
use crate::value::{QueryOutput, ResultSet};
use serde::{Deserialize, Serialize};
use std::fs;
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SslMode {
    Disable,
    #[default]
    Prefer,
    Require,
    VerifyCa,
    VerifyFull,
}

impl SslMode {
    pub const ALL: [Self; 5] = [
        Self::Disable,
        Self::Prefer,
        Self::Require,
        Self::VerifyCa,
        Self::VerifyFull,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Disable => "Disable",
            Self::Prefer => "Prefer",
            Self::Require => "Require",
            Self::VerifyCa => "Verify CA",
            Self::VerifyFull => "Verify Full",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Disable => Self::Prefer,
            Self::Prefer => Self::Require,
            Self::Require => Self::VerifyCa,
            Self::VerifyCa => Self::VerifyFull,
            Self::VerifyFull => Self::Disable,
        }
    }

    pub const fn to_index(self) -> usize {
        match self {
            Self::Disable => 0,
            Self::Prefer => 1,
            Self::Require => 2,
            Self::VerifyCa => 3,
            Self::VerifyFull => 4,
        }
    }

    pub const fn from_index(idx: usize) -> Self {
        match idx {
            0 => Self::Disable,
            1 => Self::Prefer,
            2 => Self::Require,
            3 => Self::VerifyCa,
            _ => Self::VerifyFull,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SshAuthKind {
    #[default]
    Agent,
    PrivateKey {
        key_path: String,
    },
    Password,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshTunnelConfig {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub username: String,
    #[serde(default)]
    pub auth: SshAuthKind,
    #[serde(default)]
    pub save_secret: bool,
}

impl Default for SshTunnelConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            host: String::new(),
            port: 22,
            username: String::new(),
            auth: SshAuthKind::Agent,
            save_secret: false,
        }
    }
}

pub struct SshTunnelGuard {
    local_port: u16,
    child: Child,
    askpass_path: Option<PathBuf>,
}

impl SshTunnelGuard {
    pub fn local_port(&self) -> u16 {
        self.local_port
    }

    pub fn start(
        cfg: &SshTunnelConfig,
        target_host: &str,
        target_port: u16,
        ssh_secret: Option<&str>,
    ) -> Result<Self, DbError> {
        let ssh_host = cfg.host.trim();
        if ssh_host.is_empty() {
            return Err(DbError::InvalidArgument(
                "SSH bastion host cannot be empty".into(),
            ));
        }
        if target_host.trim().is_empty() || target_port == 0 {
            return Err(DbError::InvalidArgument(
                "Target database host/port required for SSH tunnel".into(),
            ));
        }
        let local_port = allocate_ephemeral_port()?;
        let args = build_ssh_args(cfg, local_port, target_host.trim(), target_port);

        let mut cmd = Command::new("ssh");
        cmd.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());

        let mut askpass_path = None;
        if let Some(secret) = ssh_secret.filter(|s| !s.is_empty()) {
            let script_path = create_askpass_helper()?;
            cmd.env("ZBASE_SSH_ASKPASS_SECRET", secret);
            cmd.env("SSH_ASKPASS", &script_path);
            cmd.env("SSH_ASKPASS_REQUIRE", "force");
            cmd.env("DISPLAY", "zbase:0");
            askpass_path = Some(script_path);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| DbError::Connection(format!("Failed to launch ssh client: {e}")))?;

        let deadline = Instant::now() + Duration::from_secs(8);
        let addr = format!("127.0.0.1:{local_port}");
        loop {
            if let Ok(stream) = TcpStream::connect_timeout(
                &addr
                    .parse()
                    .map_err(|e| DbError::Connection(format!("Invalid local addr: {e}")))?,
                Duration::from_millis(120),
            ) {
                drop(stream);
                break;
            }
            if let Some(status) = child
                .try_wait()
                .map_err(|e| DbError::Connection(format!("SSH wait error: {e}")))?
            {
                let mut err_txt = String::new();
                if let Some(mut stderr) = child.stderr.take() {
                    let _ = std::io::Read::read_to_string(&mut stderr, &mut err_txt);
                }
                if let Some(path) = askpass_path.take() {
                    let _ = fs::remove_file(path);
                }
                return Err(DbError::Connection(format!(
                    "SSH tunnel exited ({status}): {}",
                    err_txt.trim()
                )));
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                if let Some(path) = askpass_path.take() {
                    let _ = fs::remove_file(path);
                }
                return Err(DbError::Connection(
                    "Timed out waiting for SSH port forward (8s)".into(),
                ));
            }
            std::thread::sleep(Duration::from_millis(50));
        }

        Ok(Self {
            local_port,
            child,
            askpass_path,
        })
    }
}

impl Drop for SshTunnelGuard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(path) = self.askpass_path.take() {
            let _ = fs::remove_file(path);
        }
    }
}

pub fn build_ssh_args(
    cfg: &SshTunnelConfig,
    local_port: u16,
    target_host: &str,
    target_port: u16,
) -> Vec<String> {
    let ssh_port = if cfg.port == 0 { 22 } else { cfg.port };
    let mut args = vec![
        "-N".to_string(),
        "-T".to_string(),
        "-o".to_string(),
        "ExitOnForwardFailure=yes".to_string(),
        "-o".to_string(),
        "ServerAliveInterval=30".to_string(),
        "-o".to_string(),
        "StrictHostKeyChecking=accept-new".to_string(),
        "-p".to_string(),
        ssh_port.to_string(),
        "-L".to_string(),
        format!("127.0.0.1:{local_port}:{target_host}:{target_port}"),
    ];
    if let SshAuthKind::PrivateKey { key_path } = &cfg.auth {
        let kp = key_path.trim();
        if !kp.is_empty() {
            args.push("-i".to_string());
            args.push(kp.to_string());
        }
    }
    if matches!(cfg.auth, SshAuthKind::Agent) {
        args.push("-o".to_string());
        args.push("BatchMode=yes".to_string());
    }
    let user = cfg.username.trim();
    if user.is_empty() {
        args.push(cfg.host.trim().to_string());
    } else {
        args.push(format!("{user}@{}", cfg.host.trim()));
    }
    args
}

pub fn rewrite_profile_for_tunnel(
    profile: &ConnectionProfile,
    local_port: u16,
) -> Result<ConnectionProfile, DbError> {
    let mut out = profile.clone();
    out.ssh_tunnel = None;
    if profile.kind == DbKind::Mongo && profile.host.trim_start().starts_with("mongodb+srv://") {
        return Err(DbError::InvalidArgument(
            "mongodb+srv:// SRV records cannot be forwarded over a single SSH tunnel; use standard host/port or mongodb://".into(),
        ));
    }
    if profile.kind == DbKind::Mongo && profile.host.trim_start().starts_with("mongodb://") {
        let raw = profile.host.trim();
        if let Some(rest) = raw.strip_prefix("mongodb://") {
            let (creds_and_hosts, suffix) = match rest.find('/') {
                Some(idx) => (&rest[..idx], &rest[idx..]),
                None => (rest, ""),
            };
            let creds = creds_and_hosts
                .rsplit_once('@')
                .map(|(c, _)| format!("{c}@"))
                .unwrap_or_default();
            out.host = format!("mongodb://{creds}127.0.0.1:{local_port}{suffix}");
            out.port = local_port;
            return Ok(out);
        }
    }
    out.host = "127.0.0.1".to_string();
    out.port = local_port;
    Ok(out)
}

pub struct TunneledSession {
    inner: Box<dyn DbSession>,
    original_profile: ConnectionProfile,
    _tunnel: SshTunnelGuard,
}

impl TunneledSession {
    pub fn new(
        inner: Box<dyn DbSession>,
        original_profile: ConnectionProfile,
        tunnel: SshTunnelGuard,
    ) -> Self {
        Self {
            inner,
            original_profile,
            _tunnel: tunnel,
        }
    }
}

impl DbSession for TunneledSession {
    fn profile(&self) -> &ConnectionProfile {
        &self.original_profile
    }
    fn execute(&self, sql: &str) -> Result<QueryOutput, DbError> {
        self.inner.execute(sql)
    }
    fn list_nodes(&self, parent: Option<&str>) -> Result<Vec<CatalogNode>, DbError> {
        self.inner.list_nodes(parent)
    }
    fn list_databases(&self) -> Result<Vec<String>, DbError> {
        self.inner.list_databases()
    }
    fn inspect_table(&self, schema: &str, table: &str) -> Result<TableSchemaInfo, DbError> {
        self.inner.inspect_table(schema, table)
    }
    fn explain_plan(&self, sql: &str, actual: bool) -> Result<(QueryOutput, String), DbError> {
        self.inner.explain_plan(sql, actual)
    }
    fn cancel_handle(&self) -> Option<QueryCancelHandle> {
        self.inner.cancel_handle()
    }
    fn execute_with_timeout(&self, sql: &str, timeout_secs: Option<u64>) -> Result<QueryOutput, DbError> {
        self.inner.execute_with_timeout(sql, timeout_secs)
    }
    fn execute_streaming(
        &self,
        sql: &str,
        timeout_secs: Option<u64>,
        chunk_rows: usize,
        on_chunk: &mut dyn FnMut(ResultSet, bool) -> bool,
    ) -> Result<QueryOutput, DbError> {
        self.inner
            .execute_streaming(sql, timeout_secs, chunk_rows, on_chunk)
    }
    fn monitor_snapshot(&self) -> Result<DbaMonitorSnapshot, DbError> {
        self.inner.monitor_snapshot()
    }
    fn kill_session(&self, session_id: &str) -> Result<String, DbError> {
        self.inner.kill_session(session_id)
    }
    fn programmable(&self) -> Option<&dyn ProgrammableExt> {
        self.inner.programmable()
    }
}

fn allocate_ephemeral_port() -> Result<u16, DbError> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| DbError::Connection(format!("Failed to bind ephemeral tunnel port: {e}")))?;
    let port = listener
        .local_addr()
        .map_err(|e| DbError::Connection(format!("Failed to read ephemeral port: {e}")))?
        .port();
    Ok(port)
}

fn create_askpass_helper() -> Result<PathBuf, DbError> {
    let pid = std::process::id();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    #[cfg(windows)]
    {
        let path = std::env::temp_dir().join(format!("zbase_askpass_{pid}_{nanos}.cmd"));
        fs::write(&path, "@echo off\r\necho %ZBASE_SSH_ASKPASS_SECRET%\r\n")?;
        Ok(path)
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        let path = std::env::temp_dir().join(format!("zbase_askpass_{pid}_{nanos}.sh"));
        fs::write(&path, "#!/bin/sh\nprintf '%s\\n' \"$ZBASE_SSH_ASKPASS_SECRET\"\n")?;
        let mut perms = fs::metadata(&path)?.permissions();
        perms.set_mode(0o700);
        fs::set_permissions(&path, perms)?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::EnvTier;
    use crate::driver::AuthMode;

    #[test]
    fn ssh_args_and_tunnel_rewrite() {
        let cfg = SshTunnelConfig {
            enabled: true,
            host: "bastion.prod.internal".into(),
            port: 2222,
            username: "ops".into(),
            auth: SshAuthKind::PrivateKey {
                key_path: "/keys/id_ed25519".into(),
            },
            save_secret: false,
        };
        let args = build_ssh_args(&cfg, 54321, "10.20.0.8", 5432);
        assert!(args.contains(&"127.0.0.1:54321:10.20.0.8:5432".to_string()));
        assert!(args.contains(&"ops@bastion.prod.internal".to_string()));
        assert!(args.contains(&"/keys/id_ed25519".to_string()));
        assert!(!args.contains(&"BatchMode=yes".to_string()));

        let mut pg = ConnectionProfile::mssql(
            "PG",
            "10.20.0.8",
            5432,
            "erp",
            EnvTier::Prod,
            AuthMode::None,
            false,
        );
        pg.kind = DbKind::Postgres;
        pg.ssh_tunnel = Some(cfg);
        let rewritten = rewrite_profile_for_tunnel(&pg, 54321).expect("rewrite pg");
        assert_eq!(rewritten.host, "127.0.0.1");
        assert_eq!(rewritten.port, 54321);
        assert!(rewritten.ssh_tunnel.is_none());

        let srv = ConnectionProfile::mongo(
            "Atlas",
            "mongodb+srv://cluster0.mongodb.net/",
            27017,
            "db",
            EnvTier::Dev,
            AuthMode::None,
            false,
        );
        assert!(rewrite_profile_for_tunnel(&srv, 50000).is_err());
    }
}
