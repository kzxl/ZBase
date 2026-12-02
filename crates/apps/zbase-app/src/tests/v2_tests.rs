use crate::app::command::AppCommand;
use crate::app::context_menu::detect_and_format_cell;
use crate::app::state::ActiveOverlay;
use crate::app::v2_state::{CellFormatKind, ContextMenuTarget};
use crate::app::ZBaseApp;
use crate::platform::config::Language;
use std::collections::HashSet;
use zbase_core::CatalogNodeKind;
use zero_ui::{run_headless_smoke_test, AppEvent, KeyCode, UiContext, ZApplication, ZTheme};

#[test]
fn v2_commands_are_bijective_and_all_eight_ext_languages_are_populated() {
    let cmds = [
        AppCommand::DismissContextMenu,
        AppCommand::InspectSelectedCell,
        AppCommand::CopyInspectorText(false),
        AppCommand::CopyInspectorText(true),
        AppCommand::FilterGridBySelectedCell,
        AppCommand::CopyRowAsSqlInsert,
        AppCommand::CopyRowAsMarkdown,
        AppCommand::CopyAllFilteredRows,
        AppCommand::SortResultDir(true),
        AppCommand::SortResultDir(false),
        AppCommand::ClearResultSort,
        AppCommand::CopyActiveColumnName,
        AppCommand::ToggleCommandPalette,
        AppCommand::FocusPaletteInput,
        AppCommand::PalettePrev,
        AppCommand::PaletteNext,
        AppCommand::PaletteConfirm,
        AppCommand::SelectPaletteCommand(3),
        AppCommand::ToggleLineComment,
        AppCommand::OpenFindReplace(false),
        AppCommand::OpenFindReplace(true),
        AppCommand::CloseFindReplace,
        AppCommand::FocusFindInput,
        AppCommand::FocusReplaceInput,
        AppCommand::FindNextInTab,
        AppCommand::ReplaceOneInTab,
        AppCommand::ReplaceAllInTab,
        AppCommand::OpenRenameTabModal(2),
        AppCommand::ConfirmRenameTab,
        AppCommand::DuplicateTab(1),
        AppCommand::CloseOtherTabs(0),
        AppCommand::OpenSqlFileModal(false),
        AppCommand::OpenSqlFileModal(true),
        AppCommand::SubmitSqlFileModal,
        AppCommand::SelectScriptFile(4),
        AppCommand::ExportActiveXlsx,
        AppCommand::OpenImportDataModal,
        AppCommand::FocusImportPath,
        AppCommand::FocusImportTable,
        AppCommand::SubmitImportData,
        AppCommand::OpenSchemaDiffModal,
        AppCommand::SelectDiffTargetProfile(1),
        AppCommand::RunSchemaDiff,
        AppCommand::OpenDiffMigrationTab,
        AppCommand::FocusSettingsGitDir,
        AppCommand::ApplySettingsGitDir,
        AppCommand::KillRemoteSession(0),
        AppCommand::BindTabToCurrentDb(1),
        AppCommand::ClearTabDbBinding(1),
        AppCommand::OpenGridEditModal,
        AppCommand::FocusGridEditValue,
        AppCommand::ToggleGridEditNull,
        AppCommand::SubmitGridEditModal,
        AppCommand::StageDeleteSelectedRow,
        AppCommand::PreviewStagedDml,
        AppCommand::ClearStagedGridEdits,
    ];
    let mut seen = HashSet::new();
    for cmd in cmds {
        let id = cmd.to_id();
        assert_ne!(id, 0);
        assert!(seen.insert(id), "duplicate ActionId {id} for {cmd:?}");
        assert_eq!(AppCommand::from_id(id), Some(cmd));
    }

    for &lang in &Language::ALL {
        let mut app = ZBaseApp::new();
        app.language = lang;
        let s = app.tr_ext();
        assert!(!s.ctx_select_top.is_empty());
        assert!(!s.cell_inspector.is_empty());
        assert!(!s.command_palette.is_empty());
        assert!(!s.schema_diff.is_empty());
        assert!(!s.import_data.is_empty());
        assert!(!s.preview_dml.is_empty());
    }
}

#[test]
fn four_zone_right_click_context_menus_and_cell_inspector_render_cleanly() {
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    // 1. Explorer node right-click selects node metadata without spawning a preview tab.
    let table_idx = app
        .explorer
        .iter()
        .position(|it| it.node.parent_id.is_some() && matches!(it.node.kind, CatalogNodeKind::Table))
        .expect("demo table");
    let initial_tabs = app.tabs.len();
    app.update(
        AppEvent::RightClick {
            action: Some(AppCommand::SelectTreeNode(table_idx).to_id()),
            x: 120.0,
            y: 220.0,
        },
        &mut ctx,
    );
    assert_eq!(app.tabs.len(), initial_tabs);
    assert!(matches!(
        app.v2.context_menu.as_ref().map(|c| &c.target),
        Some(ContextMenuTarget::ExplorerNode(i)) if *i == table_idx
    ));
    let (nodes_cm, ..) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(nodes_cm > 50);

    // Escape dismisses context menu first.
    app.update(AppEvent::KeyPress(KeyCode::Escape), &mut ctx);
    assert!(app.v2.context_menu.is_none());

    // 2. Result cell right-click, filter by cell, SQL INSERT & Markdown row copy.
    app.update(
        AppEvent::RightClick {
            action: Some(AppCommand::SelectResultCell(0, 1).to_id()),
            x: 420.0,
            y: 480.0,
        },
        &mut ctx,
    );
    assert!(matches!(
        app.v2.context_menu.as_ref().map(|c| &c.target),
        Some(ContextMenuTarget::ResultCell { row: 0, col: 1 })
    ));
    app.dispatch(AppCommand::FilterGridBySelectedCell, &mut ctx);
    assert!(app.v2.context_menu.is_none());
    assert_eq!(app.tabs[app.active_tab].grid_filter.value, "INV-2026-001");
    assert_eq!(app.tabs[app.active_tab].effective_row_count(), 1);
    app.dispatch(AppCommand::ClearGridFilter, &mut ctx);

    app.dispatch(AppCommand::CopyRowAsSqlInsert, &mut ctx);
    assert!(app.notice.as_ref().is_some_and(|n| n.message.contains("SQL INSERT")));
    app.dispatch(AppCommand::CopyRowAsMarkdown, &mut ctx);
    assert!(app.notice.as_ref().is_some_and(|n| n.message.contains("Markdown")));

    // 3. Result column right-click explicit sort & clear sort, QueryTab, SqlEditor.
    app.update(
        AppEvent::RightClick {
            action: Some(AppCommand::SortResultCol(3).to_id()),
            x: 500.0,
            y: 420.0,
        },
        &mut ctx,
    );
    assert!(matches!(
        app.v2.context_menu.as_ref().map(|c| &c.target),
        Some(ContextMenuTarget::ResultColumn(3))
    ));
    app.dispatch(AppCommand::SortResultDir(false), &mut ctx);
    assert!(app.tabs[app.active_tab].sorted_indices.is_some());
    app.dispatch(AppCommand::ClearResultSort, &mut ctx);
    assert!(app.tabs[app.active_tab].sorted_indices.is_none());

    app.update(
        AppEvent::RightClick {
            action: Some(AppCommand::SelectTab(0).to_id()),
            x: 310.0,
            y: 52.0,
        },
        &mut ctx,
    );
    assert!(matches!(
        app.v2.context_menu.as_ref().map(|c| &c.target),
        Some(ContextMenuTarget::QueryTab(0))
    ));

    app.update(
        AppEvent::RightClick {
            action: Some(AppCommand::FocusEditor.to_id()),
            x: 520.0,
            y: 180.0,
        },
        &mut ctx,
    );
    assert!(matches!(
        app.v2.context_menu.as_ref().map(|c| &c.target),
        Some(ContextMenuTarget::SqlEditor)
    ));

    // 4. Cell Inspector JSON/XML formatting + modal render.
    let (jk, jfmt) = detect_and_format_cell(r#"{"order":1,"ok":true}"#);
    assert_eq!(jk, CellFormatKind::Json);
    assert!(jfmt.contains('\n'));
    let (xk, xfmt) = detect_and_format_cell("<Order><Id>9</Id></Order>");
    assert_eq!(xk, CellFormatKind::Xml);
    assert!(xfmt.contains('\n'));

    app.tabs[app.active_tab].selected_cell = Some((0, 1));
    app.dispatch(AppCommand::InspectSelectedCell, &mut ctx);
    assert!(matches!(app.overlay, ActiveOverlay::CellInspector));
    let (nodes_ci, ..) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(nodes_ci > 50);
}

#[test]
fn command_palette_find_replace_toggle_comment_tab_ops_and_custom_sql_file_work() {
    use crate::app::keybindings::map_key_to_command;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};
    use zero_ui::KeyModifiers;

    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    // 1. Hotkeys differentiate Ctrl+Shift+P vs Ctrl+P and Ctrl+Shift+H vs Ctrl+H, plus Ctrl+/ & Ctrl+F.
    let shift_ctrl = KeyModifiers { ctrl: true, shift: true, alt: false, super_key: false };
    let ctrl_only = KeyModifiers { ctrl: true, shift: false, alt: false, super_key: false };
    assert_eq!(map_key_to_command(KeyCode::KeyP, shift_ctrl, &app, &ctx), Some(AppCommand::ToggleCommandPalette));
    assert_eq!(map_key_to_command(KeyCode::KeyP, ctrl_only, &app, &ctx), Some(AppCommand::ToggleQuickSearch));
    assert_eq!(map_key_to_command(KeyCode::KeyH, shift_ctrl, &app, &ctx), Some(AppCommand::OpenFindReplace(true)));
    assert_eq!(map_key_to_command(KeyCode::KeyF, ctrl_only, &app, &ctx), Some(AppCommand::OpenFindReplace(false)));
    assert_eq!(map_key_to_command(KeyCode::Slash, ctrl_only, &app, &ctx), Some(AppCommand::ToggleLineComment));

    // 2. Command Palette filter & execution.
    app.dispatch(AppCommand::ToggleCommandPalette, &mut ctx);
    assert!(matches!(app.overlay, ActiveOverlay::CommandPalette));
    app.v2.palette.input.value = "comment".into();
    app.refresh_command_palette_filter();
    assert!(!app.v2.palette.filtered_indices.is_empty());
    let (nodes_cp, ..) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(nodes_cp > 50);

    app.tabs[0].editor.value = "SELECT 1\nFROM Invoices".into();
    app.tabs[0].editor.cursor = 2;
    app.dispatch(AppCommand::PaletteConfirm, &mut ctx);
    assert!(matches!(app.overlay, ActiveOverlay::None));
    assert!(app.tabs[0].editor.value.starts_with("-- SELECT 1"));
    app.dispatch(AppCommand::ToggleLineComment, &mut ctx);
    assert!(app.tabs[0].editor.value.starts_with("SELECT 1"));

    // 3. Find & Replace in active tab.
    app.dispatch(AppCommand::OpenFindReplace(true), &mut ctx);
    assert!(app.v2.find_replace.open);
    app.v2.find_replace.find_input.value = "Invoices".into();
    app.v2.find_replace.replace_input.value = "Orders".into();
    app.refresh_find_count();
    assert_eq!(app.v2.find_replace.match_count, 1);
    app.dispatch(AppCommand::FindNextInTab, &mut ctx);
    app.dispatch(AppCommand::ReplaceAllInTab, &mut ctx);
    assert!(app.tabs[0].editor.value.contains("FROM Orders"));
    let (nodes_fb, ..) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(nodes_fb > 50);
    app.dispatch(AppCommand::CloseFindReplace, &mut ctx);
    assert!(!app.v2.find_replace.open);

    // 4. Rename Tab, Duplicate Tab, Close Other Tabs.
    app.dispatch(AppCommand::OpenRenameTabModal(0), &mut ctx);
    app.v2.rename_tab.input.value = "OrdersCheck.sql".into();
    app.dispatch(AppCommand::ConfirmRenameTab, &mut ctx);
    assert_eq!(app.tabs[0].title, "OrdersCheck.sql");
    app.dispatch(AppCommand::DuplicateTab(0), &mut ctx);
    assert_eq!(app.tabs.len(), 2);
    assert!(app.tabs[1].title.contains("OrdersCheck.sql"));
    app.dispatch(AppCommand::CloseOtherTabs(1), &mut ctx);
    assert_eq!(app.tabs.len(), 1);

    // 5. Custom .sql file Save & Open modal round-trip.
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let custom_sql = std::env::temp_dir().join(format!("zbase_custom_{nanos}.sql"));
    app.dispatch(AppCommand::OpenSqlFileModal(true), &mut ctx);
    assert!(matches!(app.overlay, ActiveOverlay::SqlFileModal));
    app.v2.sql_file.path_input.value = custom_sql.display().to_string();
    app.dispatch(AppCommand::SubmitSqlFileModal, &mut ctx);
    assert!(custom_sql.exists());

    app.dispatch(AppCommand::OpenSqlFileModal(false), &mut ctx);
    app.v2.sql_file.path_input.value = custom_sql.display().to_string();
    app.dispatch(AppCommand::SubmitSqlFileModal, &mut ctx);
    assert!(matches!(app.overlay, ActiveOverlay::None));
    let _ = fs::remove_file(&custom_sql);
}

#[test]
fn xlsx_export_import_schema_diff_git_dir_kill_tab_bind_and_staged_dml_work() {
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};
    use zbase_core::{ActiveSessionInfo, DbaMonitorSnapshot};

    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let temp_root = std::env::temp_dir().join(format!("zbase_v2_m6_{nanos}"));
    let mut app = ZBaseApp::new();
    app.export_dir = temp_root.join("exports");
    app.config_path = temp_root.join("config.json");
    app.workspace_path = temp_root.join("workspace.json");
    app.workspace_persist_enabled = true;
    let mut ctx = UiContext::new(ZTheme::clean_light());
    app.bootstrap(&mut ctx);

    // 1. XLSX export writes real PKZip workbook even with active filter.
    app.dispatch(AppCommand::ExportActiveXlsx, &mut ctx);
    let xlsx_path = app.export_dir.join("Invoices_sql_export.xlsx");
    assert!(xlsx_path.exists());
    let xlsx_bytes = fs::read(&xlsx_path).expect("xlsx");
    assert!(xlsx_bytes.starts_with(b"PK\x03\x04"));

    // 2. Import CSV modal generates INSERT batch tab.
    let csv_path = temp_root.join("seed.csv");
    let _ = fs::create_dir_all(&temp_root);
    fs::write(&csv_path, "Id,Code,Amount\n9,INV-9,500\n").expect("csv");
    app.dispatch(AppCommand::OpenImportDataModal, &mut ctx);
    assert!(matches!(app.overlay, ActiveOverlay::ImportDataModal));
    app.v2.import_modal.path_input.value = csv_path.display().to_string();
    app.v2.import_modal.table_input.value = "Invoices".into();
    let (nodes_imp, ..) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(nodes_imp > 50);
    app.dispatch(AppCommand::SubmitImportData, &mut ctx);
    assert!(matches!(app.overlay, ActiveOverlay::None));
    assert!(app.tabs[app.active_tab].editor.value.contains("INSERT INTO"));

    // 3. Schema Diff modal runs sync demo compare and opens migration SQL tab.
    app.dispatch(AppCommand::OpenSchemaDiffModal, &mut ctx);
    assert!(matches!(app.overlay, ActiveOverlay::SchemaDiffModal));
    app.dispatch(AppCommand::RunSchemaDiff, &mut ctx);
    assert!(app.v2.schema_diff.report.is_some());
    let (nodes_sd, ..) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(nodes_sd > 50);
    app.dispatch(AppCommand::OpenDiffMigrationTab, &mut ctx);
    assert_eq!(app.tabs[app.active_tab].title, "schema_migration.sql");

    // 4. Settings Git Workspace Directory updates & persists config.
    let custom_git = temp_root.join("my_git_repo");
    app.dispatch(AppCommand::ToggleSettingsModal, &mut ctx);
    app.v2.settings_git_dir.value = custom_git.display().to_string();
    app.dispatch(AppCommand::ApplySettingsGitDir, &mut ctx);
    assert_eq!(app.git_repo_dir, custom_git);
    let mut app2 = ZBaseApp::new();
    app2.config_path = app.config_path.clone();
    app2.load_persisted_config(&mut ctx);
    assert_eq!(app2.git_repo_dir, custom_git);
    app.dispatch(AppCommand::CloseOverlay, &mut ctx);

    // 5. DBA Monitor 2-step session kill arming + drawer render.
    app.drawer.dba_monitor = Some(DbaMonitorSnapshot {
        engine: "MSSQL".into(),
        active_sessions: vec![ActiveSessionInfo {
            session_id: "77".into(),
            status: "running".into(),
            database: "ERP_DB".into(),
            wait_type: None,
            blocking_session_id: None,
            elapsed_ms: 420,
            sql_preview: "SELECT 1".into(),
        }],
        table_storage: Vec::new(),
    });
    app.dispatch(AppCommand::KillRemoteSession(0), &mut ctx);
    assert_eq!(app.v2.armed_kill_session.as_deref(), Some("77"));
    app.dispatch(AppCommand::KillRemoteSession(0), &mut ctx);
    assert!(app.v2.armed_kill_session.is_none());

    // 6. Per-tab DB binding + persistence + Staged Grid Edits -> Dry-Run transactional DML.
    app.dispatch(AppCommand::SelectTab(0), &mut ctx);
    app.dispatch(AppCommand::BindTabToCurrentDb(0), &mut ctx);
    assert_eq!(app.tabs[0].bound_database.as_deref(), Some("ERP_DEV"));
    app.tabs[0].selected_cell = Some((0, 1));
    app.dispatch(AppCommand::OpenGridEditModal, &mut ctx);
    assert!(matches!(app.overlay, ActiveOverlay::GridEditModal));
    app.v2.grid_edit.value_input.value = "INV-UPDATED".into();
    let (nodes_ge, ..) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(nodes_ge > 50);
    app.dispatch(AppCommand::SubmitGridEditModal, &mut ctx);
    app.dispatch(AppCommand::StageDeleteSelectedRow, &mut ctx);
    assert_eq!(app.tabs[0].staged_edits.len(), 1);
    assert_eq!(app.tabs[0].staged_deletes.len(), 1);
    app.dispatch(AppCommand::PreviewStagedDml, &mut ctx);
    assert!(app.tabs[app.active_tab].editor.value.contains("BEGIN TRANSACTION;"));
    assert!(app.tabs[app.active_tab].editor.value.contains("DELETE FROM"));

    // 7. Re-verify all 8 languages render cleanly under UI smoke test.
    for &lang in &Language::ALL {
        app.dispatch(AppCommand::SelectLanguage(lang), &mut ctx);
        let (nodes, ..) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
        assert!(nodes > 50);
    }

    let _ = fs::remove_dir_all(&temp_root);
}
