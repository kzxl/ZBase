use mongodb::options::{AuthMechanism, ClientOptions, Credential, ServerAddress, Tls};
use std::time::Duration;
use zbase_core::{AuthMode, ConnectionProfile, DbError, RuntimeSecret};

fn is_mongo_uri(host: &str) -> bool {
    let lower = host.trim().to_ascii_lowercase();
    lower.starts_with("mongodb://") || lower.starts_with("mongodb+srv://")
}

/// Builds `mongodb::options::ClientOptions` and resolves the active database name.
pub fn build_mongo_client_options(
    profile: &ConnectionProfile,
    secret: &RuntimeSecret,
) -> Result<(ClientOptions, String), DbError> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| DbError::Connection(e.to_string()))?;
    rt.block_on(build_mongo_client_options_async(profile, secret))
}

pub(crate) async fn build_mongo_client_options_async(
    profile: &ConnectionProfile,
    secret: &RuntimeSecret,
) -> Result<(ClientOptions, String), DbError> {
    let host = profile.host.trim();
    if host.is_empty() {
        return Err(DbError::InvalidArgument("MongoDB host or URI cannot be empty".into()));
    }
    if matches!(profile.auth, AuthMode::WindowsIntegrated) {
        return Err(DbError::InvalidArgument(
            "MongoDB does not support WindowsIntegrated SSPI auth; use SqlPassword or None".into(),
        ));
    }

    let mut opts = if is_mongo_uri(host) {
        ClientOptions::parse(host)
            .await
            .map_err(|e| DbError::Connection(e.to_string()))?
    } else {
        let port = if profile.port == 0 { 27017 } else { profile.port };
        let mut o = ClientOptions::default();
        o.hosts = vec![ServerAddress::Tcp {
            host: host.to_string(),
            port: Some(port),
        }];
        o
    };

    opts.app_name = Some("ZBase".to_string());
    if opts.connect_timeout.is_none() {
        opts.connect_timeout = Some(Duration::from_secs(10));
    }
    if opts.server_selection_timeout.is_none() {
        opts.server_selection_timeout = Some(Duration::from_secs(10));
    }

    if let AuthMode::SqlPassword { username } = &profile.auth {
        let u = username.trim();
        if !u.is_empty() {
            let mut cred = opts.credential.take().unwrap_or_default();
            cred.username = Some(u.to_string());
            if let Some(pw) = secret.password.as_deref() {
                cred.password = Some(pw.to_string());
            }
            if let Some(auth_db) = profile
                .instance_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                cred.source = Some(auth_db.to_string());
            } else if cred.source.is_none() {
                cred.source = Some("admin".to_string());
            }
            if cred.mechanism.is_none() {
                cred.mechanism = Some(AuthMechanism::ScramSha256);
            }
            opts.credential = Some(cred);
        }
    } else if opts.credential.is_none() {
        opts.credential = None::<Credential>;
    }

    if profile.trust_cert {
        if let Some(Tls::Enabled(ref mut tls_opts)) = opts.tls {
            tls_opts.allow_invalid_certificates = Some(true);
        }
    }

    let db_name = if !profile.database.trim().is_empty() {
        profile.database.trim().to_string()
    } else {
        opts.default_database
            .clone()
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| "test".to_string())
    };
    opts.default_database = Some(db_name.clone());
    Ok((opts, db_name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbase_core::{DbKind, EnvTier};

    #[test]
    fn builds_mongo_client_options_for_standard_noauth_and_uri() {
        let mut prof = ConnectionProfile::mongo(
            "Local Mongo",
            "127.0.0.1",
            0,
            "erp",
            EnvTier::Dev,
            AuthMode::SqlPassword {
                username: "appuser".into(),
            },
            true,
        );
        prof.instance_name = Some("admin".into());
        let (opts, db) = build_mongo_client_options(&prof, &RuntimeSecret::with_password("pw"))
            .expect("standard options");
        assert_eq!(db, "erp");
        assert_eq!(
            opts.credential.as_ref().and_then(|c| c.source.as_deref()),
            Some("admin")
        );
        assert!(opts.tls.is_none());

        let tls_uri = ConnectionProfile::mongo(
            "TLS URI",
            "mongodb://127.0.0.1:27017/?tls=true",
            27017,
            "erp",
            EnvTier::Dev,
            AuthMode::None,
            true,
        );
        let (tls_opts, _) =
            build_mongo_client_options(&tls_uri, &RuntimeSecret::empty()).expect("tls uri");
        assert!(matches!(
            tls_opts.tls,
            Some(Tls::Enabled(ref o)) if o.allow_invalid_certificates == Some(true)
        ));

        let noauth = ConnectionProfile::mongo(
            "Local NoAuth",
            "localhost",
            27017,
            "",
            EnvTier::Dev,
            AuthMode::None,
            false,
        );
        let (noauth_opts, noauth_db) =
            build_mongo_client_options(&noauth, &RuntimeSecret::empty()).expect("noauth");
        assert_eq!(noauth_db, "test");
        assert!(noauth_opts.credential.is_none());

        let uri_prof = ConnectionProfile::mongo(
            "URI",
            "mongodb://u:p@127.0.0.1:27018/analytics?authSource=admin",
            27017,
            "",
            EnvTier::Staging,
            AuthMode::None,
            false,
        );
        let (uri_opts, uri_db) =
            build_mongo_client_options(&uri_prof, &RuntimeSecret::empty()).expect("uri");
        assert_eq!(uri_db, "analytics");
        assert_eq!(uri_opts.hosts.len(), 1);

        let mut bad = prof;
        bad.auth = AuthMode::WindowsIntegrated;
        assert!(build_mongo_client_options(&bad, &RuntimeSecret::empty()).is_err());

        bad.kind = DbKind::Mongo;
        bad.host = "  ".into();
        assert!(build_mongo_client_options(&bad, &RuntimeSecret::empty()).is_err());
    }
}
