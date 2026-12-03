use crate::app::command::{AppCommand, ConnectField};
use crate::app::connect_state::ConnectEnvFilter;
use crate::app::keybindings::map_key_to_command;
use crate::app::state::{ActiveOverlay, NoticeBanner, SessionState};
use crate::app::ZBaseApp;
use std::fs;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use zbase_core::{AuthMode, ConnectionProfile, DbKind, EnvTier, RuntimeSecret};
use zero_ui::{run_headless_smoke_test, KeyCode, KeyModifiers, Rect, StatusTone, UiContext, ZTheme};

fn temp_dir(prefix: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("{prefix}_{nanos}"))
}

#[test]
fn new_connect_commands_are_bijective_and_keybindings_route_ctrl_k() {
    let cmds = [
        AppCommand::FocusConnectField(ConnectField::Name),
        AppCommand::FocusConnectField(ConnectField::Filter),
        AppCommand::ToggleQuickConnect,
        AppCommand::FocusQuickConnectInput,
        AppCommand::QuickConnectPrev,
        AppCommand::QuickConnectNext,
        AppCommand::QuickConnectConfirm,
        AppCommand::QuickConnectSelect(0),
        AppCommand::QuickConnectSelect(7),
        AppCommand::FocusQuickConnectPassword,
        AppCommand::SubmitQuickConnectPassword,
        AppCommand::CancelQuickConnectPassword,
        AppCommand::NewConnectProfile,
        AppCommand::DuplicateConnectProfile,
        AppCommand::SetConnectEnv(EnvTier::Dev),
        AppCommand::SetConnectEnv(EnvTier::Staging),
        AppCommand::SetConnectEnv(EnvTier::Prod),
        AppCommand::SetConnectEnvFilter(ConnectEnvFilter::All),
        AppCommand::SetConnectEnvFilter(ConnectEnvFilter::Pinned),
        AppCommand::SetConnectEnvFilter(ConnectEnvFilter::Dev),
        AppCommand::SetConnectEnvFilter(ConnectEnvFilter::Staging),
        AppCommand::SetConnectEnvFilter(ConnectEnvFilter::Prod),
        AppCommand::TogglePinProfile(0),
        AppCommand::TogglePinProfile(4),
        AppCommand::ArmDeleteProfile(0),
        AppCommand::ArmDeleteProfile(4),
        AppCommand::CancelDeleteProfile,
        AppCommand::ToggleSaveOnConnect,
        AppCommand::ConnectListScrollTrack,
    ];
    for cmd in cmds {
        assert_eq!(AppCommand::from_id(cmd.to_id()), Some(cmd));
    }

    let app = ZBaseApp::new();
    let ctx = UiContext::new(ZTheme::obsidian_dark());
    let ctrl = KeyModifiers {
        ctrl: true,
        shift: false,
        alt: false,
        super_key: false,
    };
    let ctrl_shift = KeyModifiers {
        ctrl: true,
        shift: true,
        alt: false,
        super_key: false,
    };
    assert_eq!(
        map_key_to_command(KeyCode::KeyK, ctrl, &app, &ctx),
        Some(AppCommand::ToggleQuickConnect)
    );
    assert_eq!(
        map_key_to_command(KeyCode::KeyK, ctrl_shift, &app, &ctx),
        Some(AppCommand::OpenConnectModal)
    );
}

#[test]
fn profile_sorting_custom_name_unique_id_and_pinning_work() {
    let root = temp_dir("zbase_conn_sort");
    let mut app = ZBaseApp::new();
    app.profiles_path = root.join("connections.json");
    app.vault_path = root.join("secrets.vault");
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    let mut p_alpha = ConnectionProfile::sqlite_memory("Alpha");
    p_alpha.last_used_at = Some(100);
    let mut p_recent = ConnectionProfile::sqlite_memory("Zulu");
    p_recent.last_used_at = Some(500);
    let mut p_pinned = ConnectionProfile::mssql(
        "ERP Prod",
        "10.0.0.5",
        1433,
        "ERP",
        EnvTier::Prod,
        AuthMode::SqlPassword {
            username: "sa".into(),
        },
        true,
    );
    p_pinned.pinned = true;
    p_pinned.last_used_at = Some(10);
    app.saved_profiles = vec![p_alpha, p_recent, p_pinned];

    let sorted = app.filtered_profile_indices("", ConnectEnvFilter::All);
    assert_eq!(sorted, vec![2, 1, 0]);

    let prod_only = app.filtered_profile_indices("10.0", ConnectEnvFilter::Prod);
    assert_eq!(prod_only, vec![2]);

    // Unpinning moves ERP Prod behind Zulu (500) and Alpha (100).
    app.dispatch(AppCommand::TogglePinProfile(2), &mut ctx);
    assert!(!app.saved_profiles[2].pinned);
    assert_eq!(
        app.filtered_profile_indices("", ConnectEnvFilter::All),
        vec![1, 0, 2]
    );

    // Custom profile name & non-colliding IDs on duplicate host/db.
    app.dispatch(AppCommand::NewConnectProfile, &mut ctx);
    app.connect_form.name.value = "Analytics RO".into();
    app.connect_form.host.value = "10.0.0.5".into();
    app.connect_form.database.value = "ERP".into();
    app.connect_form.username.value = "ro_user".into();
    app.dispatch(AppCommand::SetConnectEnv(EnvTier::Staging), &mut ctx);
    app.dispatch(AppCommand::SaveConnectProfile, &mut ctx);
    assert_eq!(app.saved_profiles.len(), 4);
    assert_eq!(app.saved_profiles[3].name, "Analytics RO");
    assert_eq!(app.saved_profiles[3].env, EnvTier::Staging);
    assert_ne!(app.saved_profiles[3].id, app.saved_profiles[2].id);

    let (standalone, _) = app.connect_form.build_profile_and_secret();
    assert_eq!(standalone.name, "Analytics RO");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn quick_connect_handles_one_click_sqlite_and_inline_sql_password_prompt() {
    let root = temp_dir("zbase_qc");
    let mut app = ZBaseApp::new();
    app.profiles_path = root.join("connections.json");
    app.vault_path = root.join("secrets.vault");
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);
    app.engine.start_worker(None);

    let sql_auth = ConnectionProfile::mssql(
        "Alpha SQL",
        "10.0.0.8",
        1433,
        "Sales",
        EnvTier::Prod,
        AuthMode::SqlPassword {
            username: "sa".into(),
        },
        true,
    );
    let sqlite = ConnectionProfile::sqlite_memory("Local Mem");
    app.saved_profiles = vec![sql_auth.clone(), sqlite];

    // Selecting SQL Auth without cached secret opens inline password prompt.
    app.dispatch(AppCommand::ToggleQuickConnect, &mut ctx);
    assert_eq!(app.overlay, ActiveOverlay::QuickConnect);
    app.dispatch(AppCommand::QuickConnectSelect(0), &mut ctx);
    assert_eq!(app.quick_connect.password_prompt, Some(0));
    assert_eq!(app.overlay, ActiveOverlay::QuickConnect);
    app.dispatch(AppCommand::CancelQuickConnectPassword, &mut ctx);
    assert_eq!(app.quick_connect.password_prompt, None);

    // Navigating to SQLite (index 1 in sorted list: Alpha SQL < Local Mem) connects in 1 click.
    app.dispatch(AppCommand::QuickConnectNext, &mut ctx);
    assert_eq!(app.quick_connect.selected, 1);
    app.dispatch(AppCommand::QuickConnectConfirm, &mut ctx);
    assert_eq!(app.overlay, ActiveOverlay::None);

    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        app.poll_worker_events();
        if matches!(app.session_state, SessionState::Ready { .. })
            && app.active_profile_id.as_deref() == Some("sqlite:Local Mem")
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(app.active_profile_id.as_deref(), Some("sqlite:Local Mem"));
    assert!(app.saved_profiles[1].last_used_at.is_some());

    // Cached session secret bypasses password prompt on subsequent Quick Connect.
    app.session_secrets
        .insert(sql_auth.id.clone(), RuntimeSecret::with_password("s3cr3t"));
    app.dispatch(AppCommand::ToggleQuickConnect, &mut ctx);
    app.dispatch(AppCommand::QuickConnectSelect(0), &mut ctx);
    assert_eq!(app.quick_connect.password_prompt, None);
    assert_eq!(app.overlay, ActiveOverlay::None);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn connect_manager_smart_focus_duplicate_two_step_delete_and_headless_render() {
    let root = temp_dir("zbase_cm");
    let mut app = ZBaseApp::new();
    app.profiles_path = root.join("connections.json");
    app.vault_path = root.join("secrets.vault");
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    // Empty QuickConnect renders cleanly.
    app.dispatch(AppCommand::ToggleQuickConnect, &mut ctx);
    let (nodes, _, _, _) = run_headless_smoke_test(&app, &ctx, 1360.0, 840.0);
    assert!(nodes > 20);
    app.dispatch(AppCommand::CloseOverlay, &mut ctx);

    for i in 0..10 {
        let mut p = ConnectionProfile::mssql(
            format!("Server {i:02}"),
            format!("10.0.0.{i}"),
            1433,
            "AppDb",
            if i % 2 == 0 {
                EnvTier::Dev
            } else {
                EnvTier::Prod
            },
            AuthMode::SqlPassword {
                username: "sa".into(),
            },
            true,
        );
        p.id = format!("srv-{i}");
        app.saved_profiles.push(p);
    }

    // Smart focus lands on Password when SQL Auth has no cached password.
    app.dispatch(AppCommand::OpenConnectModal, &mut ctx);
    app.dispatch(AppCommand::SelectSavedProfile(0), &mut ctx);
    assert_eq!(app.connect_form.focused_field, ConnectField::Password);

    // Duplicate resets editing_profile_id and appends (Copy).
    app.dispatch(AppCommand::DuplicateConnectProfile, &mut ctx);
    assert!(app.connect_form.editing_profile_id.is_none());
    assert!(app.connect_form.name.value.ends_with("(Copy)"));
    app.dispatch(AppCommand::ToggleSaveOnConnect, &mut ctx);
    assert!(!app.connect_form.save_on_connect);

    // 2-step delete arm/cancel/confirm & scrollbar drag.
    app.dispatch(AppCommand::SelectSavedProfile(0), &mut ctx);
    app.dispatch(AppCommand::ArmDeleteProfile(0), &mut ctx);
    assert_eq!(app.connect_form.pending_delete, Some(0));
    let _modal_el = crate::ui::view_app(&app, &ctx);
    app.dispatch(AppCommand::CancelDeleteProfile, &mut ctx);
    assert_eq!(app.connect_form.pending_delete, None);
    app.dispatch_drag(
        AppCommand::ConnectListScrollTrack,
        4.0,
        240.0,
        Rect::new(0.0, 0.0, 8.0, 324.0),
        &ctx,
    );
    app.dispatch(AppCommand::DeleteSavedProfile(0), &mut ctx);
    assert_eq!(app.saved_profiles.len(), 9);

    // QuickConnect with inline password prompt renders cleanly.
    app.dispatch(AppCommand::ToggleQuickConnect, &mut ctx);
    app.dispatch(AppCommand::QuickConnectSelect(0), &mut ctx);
    assert_eq!(app.quick_connect.password_prompt, Some(0));
    let (qc_nodes, _, _, _) = run_headless_smoke_test(&app, &ctx, 1360.0, 840.0);
    assert!(qc_nodes > 20);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn long_connection_error_wraps_within_banner_bounds_and_renders_cleanly() {
    let err = "connection failed: TDS error: Sql Error: 18456: Class 14: State 1: Login failed for user 'testing' on server 192.168.19.70 line 1 (additional diagnostic details that exceed single line width)";
    let lines = crate::ui::connect_modal::wrap_status_lines(err, 62, 3);
    assert_eq!(lines.len(), 3);
    assert!(lines.iter().all(|l| l.chars().count() <= 62));
    assert!(lines[0].contains("Login failed") || lines[1].contains("Login failed"));
    assert!(lines[2].ends_with("..."));

    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);
    app.dispatch(AppCommand::OpenConnectModal, &mut ctx);
    app.connect_form.test_status = Some((false, err.to_string()));
    let (nodes, quads, texts, _) = run_headless_smoke_test(&app, &ctx, 1360.0, 840.0);
    assert!(nodes > 20 && quads > 5 && texts > 5);
}

#[test]
fn connect_modal_supports_mongodb_defaults_auth_modes_and_headless_render() {
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);
    app.dispatch(AppCommand::OpenConnectModal, &mut ctx);
    app.connect_form.windows_auth = true;

    app.dispatch(AppCommand::SelectConnectKind(DbKind::Mongo), &mut ctx);
    assert_eq!(app.connect_form.db_kind, DbKind::Mongo);
    assert_eq!(app.connect_form.port.value, "27017");
    assert_eq!(app.connect_form.database.value, "test");
    assert_eq!(app.connect_form.username.value, "");
    assert!(!app.connect_form.windows_auth);

    // Local no-auth Mongo profile.
    let (noauth_prof, _) = app.connect_form.build_profile_and_secret();
    assert_eq!(noauth_prof.kind, DbKind::Mongo);
    assert_eq!(noauth_prof.auth, AuthMode::None);

    // Authenticated Mongo profile with authSource.
    app.connect_form.username.value = "mongoadmin".into();
    app.connect_form.password.value = "pw123".into();
    app.connect_form.instance_name.value = "admin".into();
    let (auth_prof, sec) = app.connect_form.build_profile_and_secret();
    assert_eq!(auth_prof.kind, DbKind::Mongo);
    assert_eq!(
        auth_prof.auth,
        AuthMode::SqlPassword {
            username: "mongoadmin".into()
        }
    );
    assert_eq!(auth_prof.instance_name.as_deref(), Some("admin"));
    assert_eq!(sec.password.as_deref(), Some("pw123"));

    // URI with embedded password masks secret in subtitle.
    app.connect_form.host.value = "mongodb+srv://atlas:s3cr3t@cluster0.example.mongodb.net".into();
    app.connect_form.username.value.clear();
    let (uri_prof, _) = app.connect_form.build_profile_and_secret();
    assert!(uri_prof.host.starts_with("mongodb+srv://"));
    assert!(!uri_prof.display_subtitle().contains("s3cr3t"));

    let (nodes, quads, texts, _) = run_headless_smoke_test(&app, &ctx, 1360.0, 840.0);
    assert!(nodes > 20 && quads > 5 && texts > 5);
}

#[test]
fn long_notice_toast_wraps_cleanly_within_bounds_and_renders_headlessly() {
    let msg = "invalid argument: unsupported MongoDB statement 'SELECT Id, Code, Branch, Amount, Status FROM Invoices WHERE Status = \"POSTED\"'; expected db.<collection>.<method>(...) or JSON command";
    let lines = crate::ui::connect_modal::wrap_status_lines(msg, 46, 4);
    assert!(lines.len() >= 2 && lines.len() <= 4);
    assert!(lines.iter().all(|l| l.chars().count() <= 46));

    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);
    app.notice = Some(NoticeBanner {
        message: msg.to_string(),
        tone: StatusTone::Danger,
    });
    let (nodes, quads, texts, _) = run_headless_smoke_test(&app, &ctx, 1360.0, 840.0);
    assert!(nodes > 20 && quads > 5 && texts > 5);
}

#[test]
fn clicking_mongodb_collection_in_explorer_generates_valid_mongo_find_query() {
    use crate::app::state::ExplorerItem;
    use zbase_core::{CatalogNode, CatalogNodeKind};

    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);
    app.active_db_kind = DbKind::Mongo;
    app.active_db = "rhelpdesk_84_250227_demo".into();
    app.explorer = vec![
        ExplorerItem {
            node: CatalogNode {
                id: "folder:tables".into(),
                parent_id: None,
                label: "Collections".into(),
                kind: CatalogNodeKind::Folder,
                has_children: true,
                badge: None,
            },
            depth: 0,
            expanded: true,
            child_count: 2,
            matched_count: 2,
        },
        ExplorerItem {
            node: CatalogNode {
                id: "rhelpdesk_84_250227_demo.6D".into(),
                parent_id: Some("folder:tables".into()),
                label: "6D".into(),
                kind: CatalogNodeKind::Table,
                has_children: false,
                badge: Some("rhelpdesk_84_250227_demo".into()),
            },
            depth: 1,
            expanded: false,
            child_count: 0,
            matched_count: 0,
        },
        ExplorerItem {
            node: CatalogNode {
                id: "rhelpdesk_84_250227_demo.users".into(),
                parent_id: Some("folder:tables".into()),
                label: "users".into(),
                kind: CatalogNodeKind::Table,
                has_children: false,
                badge: Some("rhelpdesk_84_250227_demo".into()),
            },
            depth: 1,
            expanded: false,
            child_count: 0,
            matched_count: 0,
        },
    ];

    app.dispatch(AppCommand::SelectTreeNode(1), &mut ctx);
    assert_eq!(app.tabs[app.active_tab].title, "6D (Preview)");
    let q1 = &app.tabs[app.active_tab].editor.value;
    assert_eq!(q1, "db.getCollection(\"6D\").find({}).limit(100);");
    assert!(zbase_mongo::parse_mongo_script(q1).is_ok());

    app.dispatch(AppCommand::SelectTreeNode(2), &mut ctx);
    assert_eq!(app.tabs[app.active_tab].title, "users (Preview)");
    let q2 = &app.tabs[app.active_tab].editor.value;
    assert_eq!(q2, "db.users.find({}).limit(100);");
    assert!(zbase_mongo::parse_mongo_script(q2).is_ok());
}

#[test]
fn long_db_picker_name_and_connection_label_render_cleanly_headlessly() {
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);
    app.session_state = SessionState::Ready {
        label: "mongodb+srv://very-long-atlas-cluster-name-for-erp (MONGO)".into(),
        env: EnvTier::Prod,
    };
    app.active_db = "rhelpdesk_84_250227_demo_production_cluster".into();
    app.available_databases = vec![
        "rhelpdesk_84_250227_demo_production_cluster".into(),
        "admin".into(),
    ];

    let (closed_nodes, _, _, _) = run_headless_smoke_test(&app, &ctx, 1360.0, 840.0);
    assert!(closed_nodes > 20);

    app.db_picker_open = true;
    let (open_nodes, _, _, _) = run_headless_smoke_test(&app, &ctx, 1360.0, 840.0);
    assert!(open_nodes > closed_nodes);
}
