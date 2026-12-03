use crate::app::command::AppCommand;
use crate::app::keybindings::map_key_to_command;
use crate::app::state::QueryExecState;
use crate::app::ZBaseApp;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use zbase_core::{
    AuthMode, CatalogNode, CatalogNodeKind, ConnectionProfile, EnvTier, FileSecretVault,
    RuntimeSecret,
};
use zero_ui::{
    run_headless_smoke_test, AppEvent, KeyCode, KeyModifiers, StatusTone, UiContext, ZApplication,
    ZTheme,
};

fn temp_dir(prefix: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("{prefix}_{nanos}"))
}

#[test]
fn management_commands_are_bijective_and_ctrl_s_saves_workspace() {
    let cmds = [
        AppCommand::RefreshExplorer,
        AppCommand::ExplorerQuickSelect,
        AppCommand::ExplorerQuickCount,
        AppCommand::ExplorerQuickCopyName,
        AppCommand::ExplorerQuickOpenSource,
        AppCommand::FocusGridFilter,
        AppCommand::ClearGridFilter,
        AppCommand::ToggleAutoReconnect,
        AppCommand::SaveWorkspaceNow,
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
    assert_eq!(
        map_key_to_command(KeyCode::KeyS, ctrl, &app, &ctx),
        Some(AppCommand::SaveWorkspaceNow)
    );
}

#[test]
fn workspace_tabs_persist_and_restore_and_auto_reconnect_skips_prod() {
    let root = temp_dir("zbase_ws_persist");
    let mut app = ZBaseApp::new();
    app.config_path = root.join("config.json");
    app.workspace_path = root.join("workspace.json");
    app.profiles_path = root.join("connections.json");
    app.vault_path = root.join("secrets.vault");
    app.workspace_persist_enabled = true;
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    app.tabs[0].title = "Audit.sql".into();
    app.tabs[0].editor.value = "SELECT COUNT(*) FROM Invoices;".into();
    app.dispatch(AppCommand::NewTab, &mut ctx);
    app.tabs[1].title = "DailyCheck.sql".into();
    app.tabs[1].editor.value = "SELECT 42 AS answer;".into();
    app.dispatch(AppCommand::SaveWorkspaceNow, &mut ctx);
    assert!(app.workspace_path.exists());

    // Save two profiles: newer PROD (must be skipped) and older DEV SQLite (must be chosen).
    let mut p_dev = ConnectionProfile::sqlite_memory("DevLocal");
    p_dev.last_used_at = Some(100);
    let mut p_prod = ConnectionProfile::mssql(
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
    p_prod.save_password = true;
    p_prod.last_used_at = Some(999);
    FileSecretVault::new(app.vault_path.clone())
        .set(&p_prod.id, "ProdPass")
        .expect("vault set");
    app.saved_profiles = vec![p_dev.clone(), p_prod];
    app.persist_profiles();

    // Fresh app restores workspace tabs & auto-reconnects to DevLocal (not PROD).
    let mut app2 = ZBaseApp::new();
    app2.config_path = root.join("config.json");
    app2.workspace_path = root.join("workspace.json");
    app2.profiles_path = root.join("connections.json");
    app2.vault_path = root.join("secrets.vault");
    let mut ctx2 = UiContext::new(ZTheme::obsidian_dark());
    app2.on_init(&mut ctx2);

    assert_eq!(app2.tabs.len(), 2);
    assert_eq!(app2.active_tab, 1);
    assert_eq!(app2.tabs[0].title, "Audit.sql");
    assert_eq!(app2.tabs[1].editor.value, "SELECT 42 AS answer;");

    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        app2.poll_worker_events();
        if app2.active_profile_id.as_deref() == Some(p_dev.id.as_str()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(app2.active_profile_id.as_deref(), Some(p_dev.id.as_str()));

    // ToggleAutoReconnect persists to config.json and disables auto-reconnect.
    app2.dispatch(AppCommand::ToggleAutoReconnect, &mut ctx2);
    assert!(!app2.auto_reconnect_last);
    let mut app3 = ZBaseApp::new();
    app3.config_path = root.join("config.json");
    app3.load_persisted_config(&mut ctx2);
    assert!(!app3.auto_reconnect_last);
    assert!(!app3.try_auto_reconnect_last());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn explorer_refresh_quick_actions_and_grid_filter_compose_cleanly() {
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    // 1. RefreshExplorer works sync and async, preserving non-empty object list.
    let before_total = app.explorer_leaf_total;
    app.dispatch(AppCommand::RefreshExplorer, &mut ctx);
    assert_eq!(app.explorer_leaf_total, before_total);

    // 2. Explorer Quick Actions on selected Table: COUNT, TOP 100, Copy Name.
    let tbl_idx = app
        .explorer
        .iter()
        .position(|e| e.node.kind == CatalogNodeKind::Table && e.node.label == "Invoices")
        .expect("Invoices table");
    app.selected_node = Some(tbl_idx);

    app.dispatch(AppCommand::ExplorerQuickCount, &mut ctx);
    assert!(app.tabs[app.active_tab].title.contains("(Count)"));
    assert_eq!(app.active_row_count(), 1);

    app.dispatch(AppCommand::ExplorerQuickCopyName, &mut ctx);
    assert_eq!(
        app.notice.as_ref().map(|n| n.tone),
        Some(StatusTone::Success)
    );

    app.dispatch(AppCommand::ExplorerQuickSelect, &mut ctx);
    assert!(app.tabs[app.active_tab].title.contains("(Preview)"));
    assert_eq!(app.active_row_count(), 4);

    // 3. Result Grid client-side filter + sort composition + empty-filter + ClearGridFilter.
    app.dispatch(AppCommand::FocusGridFilter, &mut ctx);
    app.update(AppEvent::TextInput("HN".into()), &mut ctx);
    assert!(app.active_row_count() > 0 && app.active_row_count() < 4);

    app.dispatch(AppCommand::SortResultCol(0), &mut ctx);
    assert!(app.tabs[app.active_tab].filtered_indices.is_some());

    // Selecting cell in filtered grid maps to the actual underlying row, not index 0.
    app.dispatch(AppCommand::SelectResultCell(0, 1), &mut ctx);
    let expected_actual = app.tabs[app.active_tab]
        .effective_row_indices()
        .expect("filtered")[0] as usize;
    assert_eq!(
        app.tabs[app.active_tab].selected_row,
        Some(expected_actual as u64)
    );

    // No-match filter renders 4-state empty match cleanly; ClearGridFilter restores all rows.
    app.update(AppEvent::TextInput("__NO_SUCH_ROW__".into()), &mut ctx);
    assert_eq!(app.active_row_count(), 0);
    let (nodes, _, _, _) = run_headless_smoke_test(&app, &ctx, 1360.0, 840.0);
    assert!(nodes > 20);

    app.dispatch(AppCommand::ClearGridFilter, &mut ctx);
    assert_eq!(app.active_row_count(), 4);

    // 4. Quick Open Source on SP leaf node opens source tab.
    let sp_node = CatalogNode {
        id: "sp:dbo.usp_PostInvoice".into(),
        parent_id: Some("folder:sps".into()),
        label: "usp_PostInvoice".into(),
        kind: CatalogNodeKind::Procedure,
        badge: Some("dbo".into()),
        has_children: false,
    };
    app.rebuild_explorer_nodes(&[
        CatalogNode {
            id: "folder:sps".into(),
            parent_id: None,
            label: "Procedures".into(),
            kind: CatalogNodeKind::Folder,
            badge: None,
            has_children: true,
        },
        sp_node,
    ]);
    let sp_idx = app
        .explorer
        .iter()
        .position(|e| e.node.kind == CatalogNodeKind::Procedure)
        .expect("SP node");
    app.selected_node = Some(sp_idx);
    app.dispatch(AppCommand::ExplorerQuickOpenSource, &mut ctx);
    assert!(app.tabs[app.active_tab].title.contains("usp_PostInvoice"));
    assert!(matches!(
        app.tabs[app.active_tab].exec_state,
        QueryExecState::Idle
    ));
    let _ = RuntimeSecret::empty();
}
