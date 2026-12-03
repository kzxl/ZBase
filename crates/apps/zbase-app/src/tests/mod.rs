mod advanced_tests;
mod connect_tests;
mod grid_tests;
mod layout_bench_tests;
mod management_tests;
mod plan_tests;
mod ux_tests;
mod v2_tests;
mod v3_tests;
mod v4_tests;
mod vault_tests;
use crate::app::command::{AppCommand, ConnectField, DrawerKind};
use crate::app::state::{
    ActiveOverlay, ExplorerKindFilter, QueryExecState, ResultTabView, RightDrawer, SessionState,
};
use crate::app::ZBaseApp;
use crate::platform::config::Language;
use std::fs;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use zbase_core::{ConnectionProfile, DbKind};
use zbase_git::DriftKind;
use zero_ui::{run_headless_smoke_test, Rect, UiContext, ZTheme};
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
        AppCommand::ToggleRightDrawer(DrawerKind::TableSchema),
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
        AppCommand::SelectConnectKind(DbKind::Mongo),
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
        AppCommand::EditorSplit,
        AppCommand::FocusExplorerFilter,
        AppCommand::ClearExplorerFilter,
        AppCommand::ToggleDbPicker,
        AppCommand::ToggleConnectPasswordMask,
        AppCommand::QuickSearchPrev,
        AppCommand::QuickSearchNext,
        AppCommand::QuickSearchConfirm,
        AppCommand::ConnectNextField,
        AppCommand::ConnectPrevField,
        AppCommand::SelectDatabase(0),
        AppCommand::SelectDatabase(9),
        AppCommand::OpenSpSourceToTab,
        AppCommand::FocusSpParam(0),
        AppCommand::FocusSpParam(3),
        AppCommand::ToggleSpParamNull(1),
        AppCommand::SelectDriftEntry(0),
        AppCommand::SelectDriftEntry(4),
        AppCommand::ExportActiveJson,
        AppCommand::CopySelectedRow,
        AppCommand::SortResultCol(0),
        AppCommand::SortResultCol(4),
        AppCommand::SelectResultRow(0),
        AppCommand::SelectResultRow(12),
        AppCommand::CopySchemaColumns,
        AppCommand::GenerateSelectFromSchema,
        AppCommand::ToggleHistoryModal,
        AppCommand::FocusHistoryInput,
        AppCommand::HistoryPrev,
        AppCommand::HistoryNext,
        AppCommand::HistoryConfirm,
        AppCommand::ClearHistory,
        AppCommand::TestConnect,
        AppCommand::SaveConnectProfile,
        AppCommand::SelectHistoryEntry(0),
        AppCommand::SelectHistoryEntry(7),
        AppCommand::DeleteSavedProfile(0),
        AppCommand::DeleteSavedProfile(5),
        AppCommand::ToggleSettingsModal,
        AppCommand::SetTheme(true),
        AppCommand::SetTheme(false),
        AppCommand::SetExplorerKindFilter(ExplorerKindFilter::All),
        AppCommand::SetExplorerKindFilter(ExplorerKindFilter::Tables),
        AppCommand::SetExplorerKindFilter(ExplorerKindFilter::Views),
        AppCommand::SetExplorerKindFilter(ExplorerKindFilter::Procedures),
        AppCommand::SetExplorerKindFilter(ExplorerKindFilter::Functions),
        AppCommand::ExpandAllFolders,
        AppCommand::CollapseAllFolders,
        AppCommand::ExplorerScrollTrack,
    ];

    for cmd in all {
        let id = cmd.to_id();
        assert_eq!(AppCommand::from_id(id), Some(cmd));
    }
    for lang in Language::ALL {
        let cmd = AppCommand::SelectLanguage(lang);
        assert_eq!(AppCommand::from_id(cmd.to_id()), Some(cmd));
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
    let prof_file = std::env::temp_dir().join(format!("zbase_mod_rt_{}.json", std::process::id()));
    let _ = fs::remove_file(&prof_file);
    let mut app = ZBaseApp::new();
    app.profiles_path = prof_file.clone();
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
    let _ = fs::remove_file(&prof_file);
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

#[test]
fn table_preview_preserves_existing_tab_and_closing_tab_restores_focus() {
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    let original_sql = "SELECT 999 AS CustomWork;".to_string();
    app.tabs[0].editor.value = original_sql.clone();
    let table_idx = app
        .explorer
        .iter()
        .position(|e| e.node.label == "StockLedger")
        .expect("StockLedger in explorer");

    app.dispatch(AppCommand::SelectTreeNode(table_idx), &mut ctx);
    assert_eq!(app.tabs.len(), 2);
    assert_eq!(app.active_tab, 1);
    assert_eq!(app.tabs[1].title, "StockLedger (Preview)");
    assert_eq!(app.tabs[0].editor.value, original_sql);
    assert_eq!(app.active_row_count(), 2);

    // Selecting the same table reuses its preview tab instead of duplicating.
    app.dispatch(AppCommand::SelectTreeNode(table_idx), &mut ctx);
    assert_eq!(app.tabs.len(), 2);

    app.dispatch(AppCommand::CloseTab(1), &mut ctx);
    assert_eq!(app.tabs.len(), 1);
    assert_eq!(app.active_tab, 0);
    assert_eq!(app.tabs[0].editor.value, original_sql);
}

#[test]
fn run_query_executes_only_selected_sql_when_selection_is_present() {
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    let sql = "SELECT 1 AS a;\nSELECT 10 AS b, 20 AS c;".to_string();
    let second_start = sql.find("SELECT 10").expect("second stmt");
    app.tabs[0].editor.value = sql.clone();
    app.tabs[0].editor.anchor = Some(second_start);
    app.tabs[0].editor.cursor = sql.len();

    app.dispatch(AppCommand::RunQuery, &mut ctx);
    let out = app.tabs[0].output().expect("query output");
    assert_eq!(out.result_sets.len(), 1);
    assert_eq!(out.result_sets[0].columns[0].name, "b");
}

#[test]
fn explorer_filter_modal_tab_cycle_password_mask_quick_search_and_editor_split() {
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    // Explorer filter narrows nodes, ClearExplorerFilter restores them, and folder toggle updates cache.
    let all_count = app.visible_explorer_indices().len();
    app.explorer_filter.value = "Stock".into();
    app.rebuild_visible_explorer();
    let filtered = app.visible_explorer_indices();
    assert!(filtered.len() < all_count);
    assert!(filtered.iter().any(|&i| app.explorer[i].node.label == "StockLedger"));
    app.dispatch(AppCommand::ClearExplorerFilter, &mut ctx);
    assert_eq!(app.visible_explorer_indices().len(), all_count);
    app.dispatch(AppCommand::ToggleTreeFolder(0), &mut ctx);
    assert!(app.visible_explorer_indices().len() < all_count);
    app.dispatch(AppCommand::ToggleTreeFolder(0), &mut ctx);
    assert_eq!(app.visible_explorer_indices().len(), all_count);

    // Connect modal Tab cycling & password mask toggle.
    app.dispatch(AppCommand::OpenConnectModal, &mut ctx);
    assert!(app.connect_form.password.password);
    app.dispatch(AppCommand::ToggleConnectPasswordMask, &mut ctx);
    assert!(!app.connect_form.password.password);
    assert_eq!(app.connect_form.focused_field, ConnectField::Host);
    app.dispatch(AppCommand::ConnectNextField, &mut ctx);
    assert_eq!(app.connect_form.focused_field, ConnectField::Port);
    app.dispatch(AppCommand::ConnectPrevField, &mut ctx);
    assert_eq!(app.connect_form.focused_field, ConnectField::Host);
    app.dispatch(AppCommand::CloseOverlay, &mut ctx);

    // QuickSearch arrow navigation and Enter confirmation.
    app.dispatch(AppCommand::ToggleQuickSearch, &mut ctx);
    assert_eq!(app.quick_search.selected, 0);
    app.dispatch(AppCommand::QuickSearchNext, &mut ctx);
    assert_eq!(app.quick_search.selected, 1);
    app.dispatch(AppCommand::QuickSearchPrev, &mut ctx);
    assert_eq!(app.quick_search.selected, 0);
    app.dispatch(AppCommand::QuickSearchConfirm, &mut ctx);
    assert_eq!(app.overlay, ActiveOverlay::None);

    // Horizontal editor splitter updates editor_rows within clamp bounds.
    app.dispatch_drag(
        AppCommand::EditorSplit,
        300.0,
        442.0,
        Rect::new(0.0, 0.0, 800.0, 6.0),
        &ctx,
    );
    assert_eq!(app.editor_rows, 16);
}

#[test]
fn worker_connect_populates_database_switcher_and_switches_database() {
    let prof_file = std::env::temp_dir().join(format!("zbase_mod_sw_{}.json", std::process::id()));
    let _ = fs::remove_file(&prof_file);
    let mut app = ZBaseApp::new();
    app.profiles_path = prof_file.clone();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);
    app.engine.start_worker(None);

    app.dispatch(AppCommand::OpenConnectModal, &mut ctx);
    app.dispatch(AppCommand::SelectConnectKind(DbKind::Sqlite), &mut ctx);
    app.dispatch(AppCommand::SubmitConnect, &mut ctx);

    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        app.poll_worker_events();
        if app.active_db_kind == DbKind::Sqlite
            && matches!(app.session_state, SessionState::Ready { .. })
            && !app.available_databases.is_empty()
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!app.available_databases.is_empty());

    // Simulate multi-database list and switch database via worker.
    app.available_databases = vec!["main".into(), "temp_db".into()];
    app.active_db = "main".into();
    app.dispatch(AppCommand::SelectDatabase(1), &mut ctx);
    assert!(matches!(app.session_state, SessionState::Connecting { .. }));

    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        app.poll_worker_events();
        if matches!(app.session_state, SessionState::Ready { .. }) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(app.active_db, "temp_db");
    let _ = fs::remove_file(&prof_file);
}

#[test]
fn interactive_sp_params_open_source_and_real_git_diff_drawer() {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let temp_root = std::env::temp_dir().join(format!("zbase_step3_{nanos}"));
    let mut app = ZBaseApp::new();
    app.git_repo_dir = temp_root.join("git");
    app.export_dir = temp_root.join("exports");

    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);
    // 1. SP params cache is populated and interactive edits update sp_exec_preview.
    assert!(!app.drawer.sp_params.is_empty());
    app.dispatch(AppCommand::FocusSpParam(0), &mut ctx);
    app.drawer.sp_params[0].input.value = "777".into();
    app.rebuild_sp_exec_preview();
    assert!(app.drawer.sp_exec_preview.contains("@InvoiceId = 777"));
    app.dispatch(AppCommand::ToggleSpParamNull(0), &mut ctx);
    assert!(app.drawer.sp_exec_preview.contains("@InvoiceId = NULL"));

    // 2. OpenSpSourceToTab opens SP definition in a dedicated tab without overwriting Tab 0.
    let tab0_sql = app.tabs[0].editor.value.clone();
    app.dispatch(AppCommand::OpenSpSourceToTab, &mut ctx);
    assert_eq!(app.tabs.len(), 2);
    assert_eq!(app.tabs[1].title, "usp_PostInvoice.sql");
    assert!(app.tabs[1].editor.value.contains("CREATE PROCEDURE dbo.usp_PostInvoice"));
    assert_eq!(app.tabs[0].editor.value, tab0_sql);

    // 3. Git Diff drawer shows real NEW_ON_DB diff pre-pull (no fake hotfix) and IN_SYNC post-pull.
    assert!(app.drawer.git_diff_title.contains("[NEW_ON_DB]"));
    assert!(!app.drawer.git_diff_text.contains("enforce warehouse lock"));
    app.dispatch(AppCommand::SelectDriftEntry(1), &mut ctx);
    assert_eq!(app.drawer.selected_drift, 1);
    app.dispatch(AppCommand::GitPullToWorkspace, &mut ctx);
    assert!(app.drawer.git_diff_title.contains("[IN_SYNC]"));
    let _ = fs::remove_dir_all(&temp_root);
}
