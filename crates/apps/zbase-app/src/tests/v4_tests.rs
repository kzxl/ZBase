use crate::app::command::{AppCommand, ConnectField, DrawerKind};
use crate::app::state::{ActiveOverlay, QueryExecState, ResultTabView, RightDrawer};
use crate::app::v4::doc_tree_ops::{build_doc_tree_lines, extract_mongo_collection, DocTreeState};
use crate::app::v4::editor_ext::{extract_error_lines, EditorHighlightCache, EditorHistory};
use crate::app::v4::grid_ext::{effective_column_order, GridColumnPrefs};
use crate::app::v4::tx_ops::TxState;
use crate::app::ZBaseApp;
use crate::engine::query_pool::{PoolResponse, QueryPool, TxOpKind};
use std::collections::HashSet;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};
use zbase_core::{
    AiProviderKind, AiTaskKind, ColumnData, ColumnSchema, ColumnType, ConnectionProfile,
    DataDiffReport, DataDiffRow, DataDiffStatus, DbKind, FileSecretVault, QueryOutput, ResultSet,
    RuntimeSecret, SpilledColumnStore, SshAuthKind, SslMode, VirtualGridSource,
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
        AppCommand::ToggleTxMode,
        AppCommand::TxBegin,
        AppCommand::TxCommit,
        AppCommand::TxRollback,
        AppCommand::RunStatementAtCursor,
        AppCommand::EditorUndo,
        AppCommand::EditorRedo,
        AppCommand::JumpToEditorLine(42),
        AppCommand::BrowseSqlFile,
        AppCommand::BrowseImportFile,
        AppCommand::BrowseGitRepoDir,
        AppCommand::BrowseSslCaCert,
        AppCommand::BrowseSshKey,
        AppCommand::TogglePinColumn(2),
        AppCommand::ToggleHideColumn(3),
        AppCommand::ResetGridColumns,
        AppCommand::ToggleColumnPicker,
        AppCommand::CopyColumnAsSqlIn,
        AppCommand::CopySelectedRowAsJson,
        AppCommand::CopySelectedRowAsCsv,
        AppCommand::ShowDocTreeTab,
        AppCommand::DocTreeToggleNode(5),
        AppCommand::DocTreeExpandAll(true),
        AppCommand::DocTreeExpandAll(false),
        AppCommand::FocusDocTreeFilter,
        AppCommand::EditSelectedDocument,
        AppCommand::ToggleRightDrawer(DrawerKind::AiAssistant),
        AppCommand::AiCycleProvider,
        AppCommand::AiToggleConfig,
        AppCommand::AiFocusPrompt,
        AppCommand::AiFocusEndpoint,
        AppCommand::AiFocusModel,
        AppCommand::AiFocusApiKey,
        AppCommand::AiSaveApiKey,
        AppCommand::AiSetTask(AiTaskKind::GenerateSql),
        AppCommand::AiSetTask(AiTaskKind::FixError),
        AppCommand::AiSetTask(AiTaskKind::AdvisePlan),
        AppCommand::AiSendPrompt,
        AppCommand::AiInsertSqlToTab,
        AppCommand::OpenDataDiffModal,
        AppCommand::FocusDataDiffTable,
        AppCommand::FocusDataDiffPk,
        AppCommand::SelectDataDiffProfile(2),
        AppCommand::RunDataDiff,
        AppCommand::ToggleDataDiffRow(5),
        AppCommand::OpenDataDiffSyncTab,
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

#[test]
fn manual_tx_mode_transitions_and_rollback_on_tab_close() {
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    let mut app = ZBaseApp::new();
    app.bootstrap(&mut ctx);

    assert_eq!(app.tabs[0].tx_state, TxState::AutoCommit);
    app.dispatch(AppCommand::ToggleTxMode, &mut ctx);
    assert_eq!(app.tabs[0].tx_state, TxState::ManualIdle);

    // Executing SQL while ManualIdle auto-begins TX cleanly.
    app.tabs[0].editor.value = "SELECT COUNT(*) AS C FROM Invoices;".into();
    app.dispatch(AppCommand::RunQuery, &mut ctx);
    assert_eq!(app.tabs[0].tx_state, TxState::ManualOpen { statements: 1 });

    // Refuses to switch to AutoCommit while TX is open.
    app.dispatch(AppCommand::ToggleTxMode, &mut ctx);
    assert_eq!(app.tabs[0].tx_state, TxState::ManualOpen { statements: 1 });

    // Smoke-render open TX indicator in tab + toolbar + statusbar.
    let (nodes, _, _, _) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(nodes > 20);

    app.dispatch(AppCommand::TxCommit, &mut ctx);
    assert_eq!(app.tabs[0].tx_state, TxState::ManualIdle);

    // Open a second tab, start a TX in it, then close it -> triggers rollback warning.
    app.dispatch(AppCommand::NewTab, &mut ctx);
    assert_eq!(app.tabs.len(), 2);
    app.dispatch(AppCommand::ToggleTxMode, &mut ctx);
    app.dispatch(AppCommand::TxBegin, &mut ctx);
    assert_eq!(app.tabs[1].tx_state, TxState::ManualOpen { statements: 0 });
    app.dispatch(AppCommand::CloseTab(1), &mut ctx);
    assert_eq!(app.tabs.len(), 1);
    assert!(app
        .notice
        .as_ref()
        .is_some_and(|n| n.message.contains("Rolled back")));
}

#[test]
fn query_pool_executes_concurrent_tabs_on_sqlite_file() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("zbase_m3_pool_{stamp}"));
    let _ = fs::create_dir_all(&dir);
    let db_path = dir.join("pool_test.db");

    let mut prof = ConnectionProfile::sqlite_memory("PoolSQLite");
    prof.host = db_path.display().to_string();
    prof.database = prof.host.clone();
    prof.id = format!("pool-{stamp}");
    let sec = RuntimeSecret::default();

    let mut pool = QueryPool::new();
    pool.set_active_auth(7, Some((prof, sec)));
    assert!(pool.can_pool_active());

    assert!(pool.dispatch_execute(101, "SELECT 42 AS A;".into(), None, true, None));
    assert!(pool.dispatch_execute(202, "SELECT 99 AS B;".into(), None, false, None));
    assert!(pool.dispatch_tx_op(101, TxOpKind::Commit));

    let mut tab101_done = false;
    let mut tab202_done = false;
    let mut tab101_committed = false;
    for _ in 0..80 {
        for resp in pool.drain_responses() {
            match resp {
                PoolResponse::QueryDone { tab_id, .. }
                | PoolResponse::StreamFinished { tab_id, .. } => {
                    if tab_id == 101 {
                        tab101_done = true;
                    }
                    if tab_id == 202 {
                        tab202_done = true;
                    }
                }
                PoolResponse::TxAck {
                    tab_id,
                    op: TxOpKind::Commit,
                    result,
                    ..
                } => {
                    assert!(result.is_ok(), "TX commit failed: {result:?}");
                    if tab_id == 101 {
                        tab101_committed = true;
                    }
                }
                PoolResponse::QueryFailed { tab_id, error, .. } => {
                    panic!("Tab {tab_id} query failed unexpectedly: {error}");
                }
                _ => {}
            }
        }
        if tab101_done && tab202_done && tab101_committed {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    pool.shutdown_all();
    let _ = fs::remove_dir_all(&dir);

    assert!(tab101_done, "tab 101 should complete");
    assert!(tab202_done, "tab 202 should complete");
    assert!(tab101_committed, "tab 101 should commit TX");
}

#[test]
fn editor_history_highlight_cache_error_jump_and_run_at_cursor() {
    // 1. EditorHistory coalesce & undo/redo
    let mut hist = EditorHistory::default();
    hist.record_edit("".into(), 0, 1); // initial snapshot ""
    hist.record_edit("S".into(), 1, 2); // rapid 1-char typing -> coalesced
    assert_eq!(hist.undo("SE", 2), Some(("".into(), 0)));
    assert_eq!(hist.redo("", 0), Some(("SE".into(), 2)));

    hist.record_edit("SE".into(), 2, 10); // multi-char paste -> new frame
    assert_eq!(hist.undo("SELECT * ;", 10), Some(("SE".into(), 2)));

    // 2. EditorHighlightCache
    let mut cache = EditorHighlightCache::default();
    let sql = "SELECT 1;\nSELECT Code FROM Invoices;";
    assert!(cache.cached_lines(sql).is_none());
    cache.ensure(sql, zbase_dialect::SqlDialectKind::Sqlite);
    assert_eq!(cache.cached_lines(sql).map(|l| l.len()), Some(2));
    assert!(cache.cached_lines("SELECT 2;").is_none());

    // 3. Error line parser
    assert_eq!(
        extract_error_lines("Msg 102, Line 12: syntax; LINE 3: unexpected token"),
        vec![3, 12]
    );

    // 4. App RunStatementAtCursor, Undo/Redo, JumpToEditorLine, native dialog guard, render
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    let mut app = ZBaseApp::new();
    app.bootstrap(&mut ctx);
    assert!(!app.native_dialogs_enabled);

    app.tabs[0].editor.value = "SELECT 1 AS FirstCol;\nSELECT Code FROM Invoices;".into();
    app.tabs[0].editor.cursor = app.tabs[0].editor.value.find("Code").expect("cursor");
    app.dispatch(AppCommand::RunStatementAtCursor, &mut ctx);
    let rs = app.tabs[0].active_result_set().expect("result set");
    assert_eq!(rs.columns[0].name, "Code");

    // Jump to line 2 + horizontal scroll + error gutter + headless render
    app.tabs[0].error_lines = vec![1];
    app.tabs[0].editor_scroll_x = 3;
    app.dispatch(AppCommand::JumpToEditorLine(2), &mut ctx);
    assert!(app.tabs[0].editor.focused);
    assert_eq!(app.tabs[0].editor.cursor, "SELECT 1 AS FirstCol;\n".len());
    let (nodes, _, _, _) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(nodes > 20);

    // Non-blocking Browse* no-op guard in headless mode
    app.dispatch(AppCommand::BrowseSqlFile, &mut ctx);
    app.dispatch(AppCommand::BrowseImportFile, &mut ctx);
    app.dispatch(AppCommand::BrowseGitRepoDir, &mut ctx);
    app.dispatch(AppCommand::BrowseSslCaCert, &mut ctx);
    app.dispatch(AppCommand::BrowseSshKey, &mut ctx);
}

#[test]
fn grid_column_pin_hide_copy_formats_and_mongo_doc_tree_work() {
    // 1. GridColumnPrefs ordering & pin/hide
    let mut prefs = GridColumnPrefs::default();
    assert_eq!(effective_column_order(5, &prefs), vec![0, 1, 2, 3, 4]);
    prefs.toggle_pin(3);
    assert!(prefs.toggle_hide(1, 5));
    assert_eq!(effective_column_order(5, &prefs), vec![3, 0, 2, 4]);

    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    let mut app = ZBaseApp::new();
    app.bootstrap(&mut ctx);

    app.dispatch(AppCommand::ToggleColumnPicker, &mut ctx);
    assert!(app.tabs[0].grid_col_prefs.picker_open);
    app.dispatch(AppCommand::TogglePinColumn(2), &mut ctx);
    app.dispatch(AppCommand::ToggleHideColumn(1), &mut ctx);
    assert_eq!(
        effective_column_order(5, &app.tabs[0].grid_col_prefs),
        vec![2, 0, 3, 4]
    );
    app.tabs[0].selected_cell = Some((0, 0));
    app.dispatch(AppCommand::CopyColumnAsSqlIn, &mut ctx);
    assert!(app.notice.as_ref().is_some_and(|n| n.message.contains("SQL IN")));
    app.dispatch(AppCommand::CopySelectedRowAsJson, &mut ctx);
    assert!(app.notice.as_ref().is_some_and(|n| n.message.contains("JSON")));
    app.dispatch(AppCommand::CopySelectedRowAsCsv, &mut ctx);
    assert!(app.notice.as_ref().is_some_and(|n| n.message.contains("CSV")));
    let (nodes_grid, _, _, _) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(nodes_grid > 20);
    app.dispatch(AppCommand::ResetGridColumns, &mut ctx);
    assert!(app.tabs[0].grid_col_prefs.pinned.is_empty());

    // 2. MongoDB Document Tree view + collapse/expand + Edit Document -> replaceOne tab
    assert_eq!(
        extract_mongo_collection("db.getCollection(\"users\").find({})"),
        "users"
    );
    assert_eq!(extract_mongo_collection("db.orders.find({});"), "orders");
    let rs = ResultSet {
        columns: vec![
            ColumnSchema {
                name: "_id".into(),
                col_type: ColumnType::Text,
            },
            ColumnSchema {
                name: "meta".into(),
                col_type: ColumnType::Text,
            },
        ],
        data: vec![
            ColumnData::from_text(vec![Some("u1".into())]),
            ColumnData::from_text(vec![Some(r#"{"role":"admin","active":true}"#.into())]),
        ],
    };
    let (lines, docs) = build_doc_tree_lines(&rs, &DocTreeState::default(), 50);
    assert_eq!(docs.len(), 1);
    assert!(lines.len() >= 4);

    app.tabs[0].last_executed_sql = "db.getCollection(\"users\").find({});".into();
    app.tabs[0].exec_state = QueryExecState::Ready(QueryOutput {
        result_sets: vec![rs],
        messages: Vec::new(),
        affected_rows: 1,
        elapsed_ms: 4,
    });
    app.dispatch(AppCommand::ShowDocTreeTab, &mut ctx);
    assert_eq!(app.tabs[0].result_view, ResultTabView::DocTree);
    let (nodes_tree, _, _, _) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(nodes_tree > 20);

    app.dispatch(AppCommand::DocTreeToggleNode(0), &mut ctx);
    app.dispatch(AppCommand::DocTreeExpandAll(true), &mut ctx);
    app.dispatch(AppCommand::EditSelectedDocument, &mut ctx);
    assert!(app
        .tabs
        .last()
        .is_some_and(|t| t.editor.value.contains("replaceOne")));
}

#[test]
fn ai_assistant_drawer_and_cross_env_data_diff_work() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("zbase_m6_ai_dd_{stamp}"));
    let _ = fs::create_dir_all(&dir);

    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    let mut app = ZBaseApp::new();
    app.config_path = dir.join("config.json");
    app.vault_path = dir.join("vault.json");
    app.bootstrap(&mut ctx);

    // 1. AI Assistant Drawer, Vault secret isolation, Reply insert & render
    app.dispatch(AppCommand::ToggleRightDrawer(DrawerKind::AiAssistant), &mut ctx);
    assert_eq!(app.right_drawer, RightDrawer::AiAssistant);
    app.dispatch(AppCommand::AiToggleConfig, &mut ctx);
    assert!(app.v2.v4.ai.config_open);
    app.dispatch(AppCommand::AiCycleProvider, &mut ctx);
    assert_eq!(app.v2.v4.ai.provider, AiProviderKind::OpenAiCompat);

    app.v2.v4.ai.api_key.value = "sk-secret-test-key".into();
    app.dispatch(AppCommand::AiSaveApiKey, &mut ctx);
    assert!(app.v2.v4.ai.has_saved_key);
    app.save_persisted_config();
    let cfg_raw = fs::read_to_string(&app.config_path).expect("cfg");
    assert!(!cfg_raw.contains("sk-secret-test-key"), "API key must stay out of config.json");

    app.v2.v4.ai.reply = "Try:\n```sql\nSELECT Id, Amount FROM Invoices;\n```".into();
    let (nodes_ai, _, _, _) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(nodes_ai > 20);
    app.dispatch(AppCommand::AiInsertSqlToTab, &mut ctx);
    assert!(app.tabs[0].editor.value.contains("SELECT Id, Amount FROM Invoices;"));

    // 2. Cross-Env Data Diff modal & transactional sync script tab
    app.dispatch(AppCommand::OpenDataDiffModal, &mut ctx);
    assert_eq!(app.overlay, ActiveOverlay::DataDiffModal);
    app.dispatch(AppCommand::RunDataDiff, &mut ctx);
    assert!(app
        .v2
        .v4
        .data_diff
        .report
        .as_ref()
        .is_some_and(|r| r.identical_count > 0));

    let fake_report = DataDiffReport {
        table_name: "Invoices".into(),
        pk_columns: vec!["Id".into()],
        columns: vec![
            ColumnSchema {
                name: "Id".into(),
                col_type: ColumnType::Int64,
            },
            ColumnSchema {
                name: "Status".into(),
                col_type: ColumnType::Text,
            },
        ],
        identical_count: 1,
        inserts: 1,
        updates: 0,
        deletes: 0,
        rows: vec![DataDiffRow {
            status: DataDiffStatus::Insert,
            pk_display: "99".into(),
            pk_values: vec![Some("99".into())],
            row_values: vec![Some("99".into()), Some("OPEN".into())],
            col_deltas: Vec::new(),
        }],
    };
    app.apply_data_diff_ready(Ok(fake_report));
    let (nodes_dd, _, _, _) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(nodes_dd > 20);

    app.dispatch(AppCommand::OpenDataDiffSyncTab, &mut ctx);
    assert_eq!(app.overlay, ActiveOverlay::None);
    assert!(app
        .tabs
        .last()
        .is_some_and(|t| t.editor.value.contains("INSERT INTO") && t.editor.value.contains("COMMIT;")));

    let _ = fs::remove_dir_all(&dir);
}
