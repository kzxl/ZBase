use crate::app::command::{AppCommand, ConnectField};
use crate::app::ZBaseApp;
use std::collections::HashSet;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};
use zbase_core::{DbKind, FileSecretVault, SshAuthKind, SslMode};
use zero_ui::{run_headless_smoke_test, UiContext, ZTheme};

#[test]
fn v4_commands_are_bijective() {
    let cmds = [
        AppCommand::CycleConnectSslMode,
        AppCommand::ToggleSshSection,
        AppCommand::ToggleSshEnabled,
        AppCommand::CycleSshAuthKind,
        AppCommand::ToggleSshSaveSecret,
        AppCommand::ToggleSshSecretMask,
        AppCommand::FocusConnectField(ConnectField::CaCert),
        AppCommand::FocusConnectField(ConnectField::SshHost),
        AppCommand::FocusConnectField(ConnectField::SshPort),
        AppCommand::FocusConnectField(ConnectField::SshUser),
        AppCommand::FocusConnectField(ConnectField::SshKeyPath),
        AppCommand::FocusConnectField(ConnectField::SshSecret),
    ];
    let mut seen = HashSet::new();
    for cmd in cmds {
        assert!(cmd.is_v4_command(), "{cmd:?} must be V4");
        assert!(!cmd.is_v3_command());
        assert!(!cmd.is_v2_command());
        let id = cmd.to_id();
        assert!(seen.insert(id), "Duplicate ActionId {id} for {cmd:?}");
        assert_eq!(AppCommand::from_id(id), Some(cmd));
    }
}

#[test]
fn connect_modal_ssl_and_ssh_tunnel_vault_roundtrip_and_render() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = std::env::temp_dir().join(format!("zbase_v4_ssh_{nanos}"));
    let _ = fs::create_dir_all(&tmp);

    let mut app = ZBaseApp::new();
    app.profiles_path = tmp.join("connections.json");
    app.vault_path = tmp.join("secrets.vault");
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    app.dispatch(AppCommand::OpenConnectModal, &mut ctx);
    app.dispatch(AppCommand::SelectConnectKind(DbKind::Postgres), &mut ctx);
    app.connect_form.host.value = "pg.prod.internal".into();
    app.connect_form.port.value = "5432".into();
    app.connect_form.database.value = "erp".into();
    app.connect_form.username.value = "pg_user".into();
    app.connect_form.password.value = "db_pass_1".into();
    app.connect_form.ca_cert_path.value = "/etc/ssl/rds-ca.pem".into();

    app.dispatch(AppCommand::CycleConnectSslMode, &mut ctx);
    assert_eq!(app.connect_form.ssl_mode, SslMode::Require);
    app.dispatch(AppCommand::CycleConnectSslMode, &mut ctx);
    app.dispatch(AppCommand::CycleConnectSslMode, &mut ctx);
    assert_eq!(app.connect_form.ssl_mode, SslMode::VerifyFull);

    app.dispatch(AppCommand::ToggleSshEnabled, &mut ctx);
    assert!(app.connect_form.ssh.enabled);
    assert!(app.connect_form.ssh.section_open);
    app.connect_form.ssh.host.value = "bastion.prod.internal".into();
    app.connect_form.ssh.port.value = "2222".into();
    app.connect_form.ssh.username.value = "ops".into();
    app.dispatch(AppCommand::CycleSshAuthKind, &mut ctx);
    app.dispatch(AppCommand::CycleSshAuthKind, &mut ctx);
    app.connect_form.ssh.secret.value = "ssh_pass_secret".into();
    app.dispatch(AppCommand::ToggleSshSaveSecret, &mut ctx);
    assert!(app.connect_form.ssh.save_secret);

    app.dispatch(AppCommand::SaveConnectProfile, &mut ctx);
    assert_eq!(app.saved_profiles.len(), 1);
    let saved = &app.saved_profiles[0];
    assert_eq!(saved.ssl_mode, SslMode::VerifyFull);
    assert_eq!(saved.ca_cert_path.as_deref(), Some("/etc/ssl/rds-ca.pem"));
    let ssh = saved.ssh_tunnel.as_ref().expect("ssh tunnel saved");
    assert!(ssh.enabled);
    assert_eq!(ssh.host, "bastion.prod.internal");
    assert_eq!(ssh.port, 2222);
    assert_eq!(ssh.auth, SshAuthKind::Password);

    let raw_json = fs::read_to_string(&app.profiles_path).expect("profiles json");
    assert!(!raw_json.contains("ssh_pass_secret"));
    assert!(!raw_json.contains("db_pass_1"));

    let vault = FileSecretVault::new(app.vault_path.clone());
    assert_eq!(
        vault
            .get(&format!("ssh:{}", saved.id))
            .expect("vault read")
            .as_deref(),
        Some("ssh_pass_secret")
    );

    let (nodes, _, _, _) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(nodes > 20);
    let _ = fs::remove_dir_all(&tmp);
}
