use crate::app::command::{AppCommand, ConnectField};
use crate::app::ZBaseApp;
use std::collections::HashSet;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};
use zbase_core::{
    ColumnData, ColumnSchema, ColumnType, DbKind, FileSecretVault, ResultSet, SpilledColumnStore,
    SshAuthKind, SslMode, VirtualGridSource,
};
use zero_ui::{run_headless_smoke_test, AppEvent, UiContext, ZApplication, ZTheme};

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
        AppCommand::PreviewImportFile,
        AppCommand::ToggleImportColumn(0),
        AppCommand::ToggleImportColumn(4),
        AppCommand::SubmitBulkImportDirect,
        AppCommand::CancelBulkImport,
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

#[test]
fn virtual_export_profiler_and_streaming_bulk_import_work_end_to_end() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = std::env::temp_dir().join(format!("zbase_v4_m2_{nanos}"));
    let _ = fs::create_dir_all(&tmp);

    let mut app = ZBaseApp::new();
    app.export_dir = tmp.join("exports");
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    // 1. Spilled virtual source export + profiler
    let cols = vec![
        ColumnSchema { name: "id".into(), col_type: ColumnType::Int64 },
        ColumnSchema { name: "amount".into(), col_type: ColumnType::Float64 },
    ];
    let store = std::sync::Arc::new(SpilledColumnStore::create(cols.clone(), 2).expect("spill"));
    store
        .append_chunk(ResultSet {
            columns: cols,
            data: vec![
                ColumnData::from_i64(vec![Some(1), Some(2), Some(3)]),
                ColumnData::from_f64(vec![Some(10.0), Some(20.0), Some(30.0)]),
            ],
        })
        .expect("chunk");
    app.tabs[0].virtual_source = Some(VirtualGridSource::Spilled(store));
    app.dispatch(AppCommand::ExportActiveCsv, &mut ctx);
    app.dispatch(AppCommand::OpenColumnProfiler, &mut ctx);

    for _ in 0..40 {
        app.update(AppEvent::Wake, &mut ctx);
        if app.v2.v3.profiler.profile.is_some()
            && app.notice.as_ref().is_some_and(|n| n.message.contains("ready") || n.message.contains("Exported"))
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(app.export_dir.join("Invoices_sql_export.csv").exists());
    let prof = app.v2.v3.profiler.profile.as_ref().expect("virtual profile");
    assert_eq!(prof.total_rows, 3);

    // 2. Streaming Bulk Import preview -> column toggle -> direct DB insert
    let csv_p = tmp.join("bulk.csv");
    fs::write(&csv_p, "Id,Code,Branch,Amount,Status\n901,INV-901,HCM,450,OPEN\n902,INV-902,HN,550,PAID\n").expect("csv");
    app.dispatch(AppCommand::OpenImportDataModal, &mut ctx);
    app.v2.import_modal.path_input.value = csv_p.display().to_string();
    app.v2.import_modal.table_input.value = "Invoices".into();
    app.dispatch(AppCommand::PreviewImportFile, &mut ctx);
    assert_eq!(app.v2.v4.import_state.mappings.len(), 5);
    let (nodes, _, _, _) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(nodes > 20);
    app.dispatch(AppCommand::SubmitBulkImportDirect, &mut ctx);
    assert_eq!(app.v2.v4.import_state.imported_rows, 2);

    let _ = fs::remove_dir_all(&tmp);
}
