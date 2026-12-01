use crate::app::command::{AppCommand, ConnectField, DrawerKind};
use crate::app::state::{ActiveOverlay, QueryExecState, ResultTabView, RightDrawer, SessionState};
use crate::app::ZBaseApp;
use std::fs;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use zbase_core::{ConnectionProfile, DbKind};
use zbase_git::DriftKind;
use zero_ui::{run_headless_smoke_test, UiContext, ZTheme};

#[test]
fn app_command_action_id_roundtrip_is_bijective() {
    let all = [
        AppCommand::RunQuery,
        AppCommand::NewTab,
        AppCommand::CloseTab(0),
        AppCommand::CloseTab(42),
        AppCommand::SelectTab(0),
        AppCommand::SelectTab(7),
        AppCommand::FocusEditor,
        AppCommand::SelectTreeNode(0),
        AppCommand::SelectTreeNode(99),
        AppCommand::ToggleTreeFolder(3),
        AppCommand::ToggleRightDrawer(DrawerKind::SpInspector),
        AppCommand::ToggleRightDrawer(DrawerKind::DependencyGraph),
        AppCommand::ToggleRightDrawer(DrawerKind::GitDiff),
        AppCommand::ToggleQuickSearch,
        AppCommand::FocusSearchInput,
        AppCommand::SelectSearchHit(5),
        AppCommand::OpenConnectModal,
        AppCommand::SubmitConnect,
        AppCommand::SelectConnectKind(DbKind::Mssql),
        AppCommand::SelectConnectKind(DbKind::Sqlite),
        AppCommand::SelectConnectKind(DbKind::Postgres),
        AppCommand::SelectConnectKind(DbKind::Mysql),
        AppCommand::ToggleConnectWindowsAuth,
        AppCommand::ToggleConnectTrustCert,
        AppCommand::ToggleConnectReadOnly,
        AppCommand::CycleConnectEnv,
        AppCommand::FocusConnectField(ConnectField::Host),
        AppCommand::FocusConnectField(ConnectField::Port),
        AppCommand::FocusConnectField(ConnectField::Database),
        AppCommand::FocusConnectField(ConnectField::Username),
        AppCommand::FocusConnectField(ConnectField::Password),
        AppCommand::FocusConnectField(ConnectField::Instance),
        AppCommand::InsertSpExecToTab,
        AppCommand::SelectResultSet(0),
        AppCommand::SelectResultSet(3),
        AppCommand::ShowMessagesTab,
        AppCommand::ExportActiveCsv,
        AppCommand::SelectSavedProfile(0),
        AppCommand::SelectSavedProfile(5),
        AppCommand::GitPullToWorkspace,
        AppCommand::CloseOverlay,
        AppCommand::ToggleTheme,
        AppCommand::ToggleLanguage,
        AppCommand::ToggleDryRun,
        AppCommand::DismissNotice,
        AppCommand::SidebarSplit,
        AppCommand::DrawerSplit,
        AppCommand::WindowDrag,
        AppCommand::WindowMinimize,
        AppCommand::WindowMaximize,
        AppCommand::WindowClose,
        AppCommand::ResultScrollTrack,
    ];

    for cmd in all {
        let id = cmd.to_id();
        assert_eq!(AppCommand::from_id(id), Some(cmd));
    }
    assert_eq!(AppCommand::from_id(0), None);
    assert_eq!(AppCommand::from_id(999_999), None);
}

#[test]
fn algebraic_drawers_and_overlays_enforce_mutual_exclusion() {
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    assert_eq!(app.right_drawer, RightDrawer::SpInspector);
    app.dispatch(AppCommand::ToggleRightDrawer(DrawerKind::GitDiff), &mut ctx);
    assert_eq!(app.right_drawer, RightDrawer::GitDiff);
    app.dispatch(AppCommand::ToggleRightDrawer(DrawerKind::GitDiff), &mut ctx);
    assert_eq!(app.right_drawer, RightDrawer::None);

    app.dispatch(AppCommand::ToggleQuickSearch, &mut ctx);
    assert_eq!(app.overlay, ActiveOverlay::QuickSearch);
    app.dispatch(AppCommand::OpenConnectModal, &mut ctx);
    assert_eq!(app.overlay, ActiveOverlay::ConnectModal);
    app.dispatch(AppCommand::CloseOverlay, &mut ctx);
    assert_eq!(app.overlay, ActiveOverlay::None);
}

#[test]
fn connect_modal_insert_sp_exec_and_async_worker_roundtrip() {
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);
    app.engine.start_worker(None);

    app.dispatch(AppCommand::InsertSpExecToTab, &mut ctx);
    assert!(app.tabs[0]
        .editor
        .value
        .contains("EXEC @__ret = [dbo].[usp_PostInvoice]"));

    app.saved_profiles.push(ConnectionProfile::sqlite_memory("SavedDemo"));
    app.dispatch(AppCommand::SelectSavedProfile(0), &mut ctx);
    assert_eq!(app.connect_form.db_kind, DbKind::Sqlite);

    app.dispatch(AppCommand::OpenConnectModal, &mut ctx);
    assert_eq!(app.overlay, ActiveOverlay::ConnectModal);
    app.dispatch(AppCommand::SelectConnectKind(DbKind::Sqlite), &mut ctx);
    app.dispatch(AppCommand::SubmitConnect, &mut ctx);
    assert_eq!(app.overlay, ActiveOverlay::None);

    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        app.poll_worker_events();
        if matches!(app.session_state, SessionState::Ready { .. }) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(matches!(app.session_state, SessionState::Ready { .. }));

    app.tabs[0].editor.value = "SELECT 42 AS answer;".into();
    app.dispatch(AppCommand::RunQuery, &mut ctx);
    assert!(matches!(app.tabs[0].exec_state, QueryExecState::Executing));

    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        app.poll_worker_events();
        if matches!(app.tabs[0].exec_state, QueryExecState::Ready(_)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(app.active_row_count(), 1);
}

#[test]
fn multi_result_tabs_csv_export_and_git_pull_work_end_to_end() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp_root = std::env::temp_dir().join(format!("zbase_app_e2e_{nanos}"));

    let mut app = ZBaseApp::new();
    app.git_repo_dir = temp_root.join("git");
    app.export_dir = temp_root.join("exports");

    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    assert_eq!(app.active_row_count(), 4);
    app.dispatch(AppCommand::SelectResultSet(1), &mut ctx);
    assert_eq!(app.tabs[0].result_view, ResultTabView::ResultSet(1));
    assert_eq!(app.active_row_count(), 1);

    app.dispatch(AppCommand::ShowMessagesTab, &mut ctx);
    assert_eq!(app.tabs[0].result_view, ResultTabView::Messages);

    app.dispatch(AppCommand::SelectResultSet(0), &mut ctx);
    app.dispatch(AppCommand::ExportActiveCsv, &mut ctx);
    let csv_file = app.export_dir.join("Invoices_sql_export.csv");
    assert!(csv_file.exists());

    app.dispatch(AppCommand::GitPullToWorkspace, &mut ctx);
    assert!(!app.git_drifts.is_empty());
    assert!(app
        .git_drifts
        .iter()
        .all(|d| d.kind == DriftKind::InSync));

    let _ = fs::remove_dir_all(&temp_root);
}

#[test]
fn headless_smoke_test_renders_sql_workbench() {
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    assert!(app.active_row_count() >= 4);
    let (nodes, quads, texts, _imgs) = run_headless_smoke_test(&app, &ctx, 1360.0, 840.0);
    assert!(nodes > 20);
    assert!(quads > 5);
    assert!(texts > 5);
}
