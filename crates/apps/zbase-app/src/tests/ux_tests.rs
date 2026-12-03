use crate::app::command::{AppCommand, DrawerKind};
use crate::app::state::{ActiveOverlay, ExplorerKindFilter, RightDrawer};
use crate::app::ZBaseApp;
use crate::platform::config::Language;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};
use zbase_core::DbKind;
use zero_ui::{SortDirection, StatusTone, UiContext, ZTheme};

#[test]
fn app_config_persists_and_restores_theme_language_and_layout() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp_root = std::env::temp_dir().join(format!("zbase_cfg_{nanos}"));
    let cfg_file = temp_root.join("config.json");

    let mut app = ZBaseApp::new();
    app.config_path = cfg_file.clone();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    app.sidebar_width = 310.0;
    app.drawer_width = 410.0;
    app.editor_rows = 14;
    app.dispatch(AppCommand::ToggleTheme, &mut ctx);
    app.dispatch(AppCommand::ToggleLanguage, &mut ctx);
    assert!(!app.dark_theme);
    assert_eq!(app.language, Language::Vi);
    assert!(cfg_file.exists());

    let mut restored = ZBaseApp::new();
    restored.config_path = cfg_file;
    let mut ctx2 = UiContext::new(ZTheme::obsidian_dark());
    restored.bootstrap(&mut ctx2);
    restored.load_persisted_config(&mut ctx2);

    assert!(!restored.dark_theme);
    assert!(!ctx2.theme.is_dark);
    assert_eq!(restored.language, Language::Vi);
    assert_eq!(restored.sidebar_width, 310.0);
    assert_eq!(restored.drawer_width, 410.0);
    assert_eq!(restored.editor_rows, 14);

    let _ = fs::remove_dir_all(&temp_root);
}

#[test]
fn result_grid_sorts_columns_selects_row_copies_tsv_and_exports_json() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp_root = std::env::temp_dir().join(format!("zbase_grid_{nanos}"));

    let mut app = ZBaseApp::new();
    app.export_dir = temp_root.join("exports");
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    // Amount column index = 3 on sample Invoices table (1450.00, 820.50, 3190.25, 540.00).
    app.dispatch(AppCommand::SortResultCol(3), &mut ctx);
    assert_eq!(app.tabs[0].sort_col, Some((3, SortDirection::Asc)));
    let asc_first = app.tabs[0]
        .sorted_indices
        .as_ref()
        .and_then(|v| v.first().copied());
    assert_eq!(asc_first, Some(3)); // Row 3 has Amount = 540.00

    app.dispatch(AppCommand::SortResultCol(3), &mut ctx);
    assert_eq!(app.tabs[0].sort_col, Some((3, SortDirection::Desc)));
    let desc_first = app.tabs[0]
        .sorted_indices
        .as_ref()
        .and_then(|v| v.first().copied());
    assert_eq!(desc_first, Some(2)); // Row 2 has Amount = 3190.25

    app.dispatch(AppCommand::SortResultCol(3), &mut ctx);
    assert_eq!(app.tabs[0].sort_col, None);
    assert!(app.tabs[0].sorted_indices.is_none());

    app.dispatch(AppCommand::SelectResultRow(1), &mut ctx);
    assert_eq!(app.tabs[0].selected_row, Some(1));
    app.dispatch(AppCommand::CopySelectedRow, &mut ctx);
    let notice = app.notice.as_ref().expect("copy notice");
    assert_eq!(notice.tone, StatusTone::Success);
    assert!(notice.message.contains("Copied row 2"));

    app.dispatch(AppCommand::ExportActiveJson, &mut ctx);
    let json_file = app.export_dir.join("Invoices_sql_export.json");
    assert!(json_file.exists());
    let raw = fs::read_to_string(&json_file).expect("read json");
    let parsed: serde_json::Value = serde_json::from_str(&raw).expect("valid json");
    assert_eq!(parsed.as_array().map(Vec::len), Some(4));

    let _ = fs::remove_dir_all(&temp_root);
}

#[test]
fn schema_inspector_loads_columns_copies_list_and_generates_select() {
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    app.dispatch(AppCommand::ToggleRightDrawer(DrawerKind::TableSchema), &mut ctx);
    assert_eq!(app.right_drawer, RightDrawer::TableSchema);

    let info = app
        .drawer
        .table_schema
        .as_ref()
        .expect("bootstrap inspected first table");
    assert_eq!(info.name, "Invoices");
    assert_eq!(info.columns.len(), 5);
    assert!(info.columns.iter().any(|c| c.name == "Id" && c.is_primary_key));

    app.dispatch(AppCommand::CopySchemaColumns, &mut ctx);
    let notice = app.notice.as_ref().expect("copy columns notice");
    assert_eq!(notice.tone, StatusTone::Success);
    assert!(notice.message.contains("Copied 5 column(s)"));

    app.dispatch(AppCommand::GenerateSelectFromSchema, &mut ctx);
    assert_eq!(app.tabs.len(), 1);
    assert_eq!(app.tabs[0].title, "Invoices.sql");
    assert!(app.tabs[0].editor.value.contains("\"Id\""));
    assert!(app.tabs[0].editor.value.contains("FROM \"Invoices\""));

    let stock_idx = app
        .explorer
        .iter()
        .position(|e| e.node.label == "StockLedger")
        .expect("StockLedger node");
    app.dispatch(AppCommand::SelectTreeNode(stock_idx), &mut ctx);
    let stock_info = app
        .drawer
        .table_schema
        .as_ref()
        .expect("StockLedger inspected");
    assert_eq!(stock_info.name, "StockLedger");

    app.dispatch(AppCommand::GenerateSelectFromSchema, &mut ctx);
    assert_eq!(app.tabs.len(), 3);
    assert_eq!(app.tabs[2].title, "StockLedger.sql");
    assert!(app.tabs[2].editor.value.contains("\"Sku\""));
}

#[test]
fn query_history_records_queries_filters_opens_tab_and_clears() {
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    app.tabs[0].editor.value = "SELECT 42 AS MagicNumber;".into();
    app.dispatch(AppCommand::RunQuery, &mut ctx);

    app.dispatch(AppCommand::ToggleHistoryModal, &mut ctx);
    assert_eq!(app.overlay, ActiveOverlay::HistoryModal);
    assert!(app.history.entries.len() >= 2);

    app.history.input.value = "MagicNumber".into();
    app.refresh_history();
    assert_eq!(app.history.entries.len(), 1);
    assert!(app.history.entries[0].sql.contains("MagicNumber"));

    app.dispatch(AppCommand::HistoryNext, &mut ctx);
    app.dispatch(AppCommand::HistoryPrev, &mut ctx);
    app.dispatch(AppCommand::HistoryConfirm, &mut ctx);
    assert_eq!(app.overlay, ActiveOverlay::None);
    assert_eq!(app.tabs.len(), 2);
    assert_eq!(app.tabs[1].title, "History.sql");
    assert!(app.tabs[1].editor.value.contains("MagicNumber"));

    app.dispatch(AppCommand::ToggleHistoryModal, &mut ctx);
    app.dispatch(AppCommand::ClearHistory, &mut ctx);
    assert!(app.history.entries.is_empty());
}

#[test]
fn profile_management_saves_tests_and_deletes_saved_profiles() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp_root = std::env::temp_dir().join(format!("zbase_prof_{nanos}"));

    let mut app = ZBaseApp::new();
    app.profiles_path = temp_root.join("connections.json");
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    app.dispatch(AppCommand::OpenConnectModal, &mut ctx);
    app.dispatch(AppCommand::SelectConnectKind(DbKind::Sqlite), &mut ctx);
    app.connect_form.host.value = ":memory:".into();

    app.dispatch(AppCommand::SaveConnectProfile, &mut ctx);
    assert_eq!(app.saved_profiles.len(), 1);
    assert!(app.profiles_path.exists());

    app.dispatch(AppCommand::TestConnect, &mut ctx);
    assert_eq!(app.overlay, ActiveOverlay::ConnectModal);
    let (ok, msg) = app
        .connect_form
        .test_status
        .as_ref()
        .expect("inline test status");
    assert!(*ok);
    assert!(msg.contains("Connection OK"));

    app.dispatch(AppCommand::DeleteSavedProfile(0), &mut ctx);
    assert!(app.saved_profiles.is_empty());

    let _ = fs::remove_dir_all(&temp_root);
}

#[test]
fn settings_modal_switches_language_and_theme_and_persists() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp_root = std::env::temp_dir().join(format!("zbase_settings_{nanos}"));
    let cfg_file = temp_root.join("config.json");

    let mut app = ZBaseApp::new();
    app.config_path = cfg_file.clone();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    app.dispatch(AppCommand::ToggleSettingsModal, &mut ctx);
    assert_eq!(app.overlay, ActiveOverlay::SettingsModal);

    app.dispatch(AppCommand::SelectLanguage(Language::Vi), &mut ctx);
    assert_eq!(app.language, Language::Vi);
    assert_eq!(app.tr().settings, "Cài Đặt");
    assert_eq!(app.tr().explorer, "Cây Đối Tượng");
    assert_eq!(app.tr().language_label, "Ngôn Ngữ");
    app.dispatch(AppCommand::SelectLanguage(Language::Vi), &mut ctx);
    assert_eq!(app.language, Language::Vi);

    for lang in Language::ALL {
        app.dispatch(AppCommand::SelectLanguage(lang), &mut ctx);
        assert_eq!(app.language, lang);
        assert!(!app.tr().settings.is_empty());
        assert!(!app.tr().explorer.is_empty());
        let _el = crate::ui::view_app(&app, &ctx);
    }
    app.dispatch(AppCommand::SelectLanguage(Language::Ja), &mut ctx);

    app.dispatch(AppCommand::SetTheme(false), &mut ctx);
    assert!(!app.dark_theme);
    assert!(!ctx.theme.is_dark);
    app.dispatch(AppCommand::SetTheme(false), &mut ctx);
    assert!(!app.dark_theme);

    let _element = crate::ui::view_app(&app, &ctx);
    assert!(cfg_file.exists());

    let mut restored = ZBaseApp::new();
    restored.config_path = cfg_file;
    let mut ctx2 = UiContext::new(ZTheme::obsidian_dark());
    restored.bootstrap(&mut ctx2);
    restored.load_persisted_config(&mut ctx2);
    assert_eq!(restored.language, Language::Ja);
    assert!(!restored.dark_theme);

    app.dispatch(AppCommand::ToggleSettingsModal, &mut ctx);
    assert_eq!(app.overlay, ActiveOverlay::None);

    let _ = fs::remove_dir_all(&temp_root);
}

#[test]
fn object_explorer_filters_by_kind_expands_collapses_and_renders_states() {
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    let full_count = app.visible_explorer_indices().len();
    let folder_count = app
        .explorer
        .iter()
        .filter(|e| e.node.parent_id.is_none())
        .count();
    assert!(app.explorer_leaf_total > 0);
    assert!(full_count > folder_count);
    assert!(app.explorer.iter().any(|e| e.node.parent_id.is_none() && e.child_count > 0));

    // Collapse all folds everything down to folder rows; Expand all restores everything.
    app.dispatch(AppCommand::CollapseAllFolders, &mut ctx);
    assert_eq!(app.visible_explorer_indices().len(), folder_count);
    app.dispatch(AppCommand::ExpandAllFolders, &mut ctx);
    assert_eq!(app.visible_explorer_indices().len(), full_count);

    // Filtering by kind narrows both folders and leaves cleanly.
    app.dispatch(AppCommand::SetExplorerKindFilter(ExplorerKindFilter::Tables), &mut ctx);
    assert_eq!(app.explorer_kind_filter, ExplorerKindFilter::Tables);
    assert!(app.visible_explorer_indices().len() < full_count);
    assert!(app.visible_explorer_indices().iter().all(|&i| {
        let item = &app.explorer[i];
        item.node.parent_id.is_none()
            || matches!(item.node.kind, zbase_core::CatalogNodeKind::Table)
    }));

    app.dispatch(AppCommand::SetExplorerKindFilter(ExplorerKindFilter::Views), &mut ctx);
    assert!(app.visible_explorer_indices().iter().all(|&i| {
        let item = &app.explorer[i];
        item.node.parent_id.is_none()
            || matches!(item.node.kind, zbase_core::CatalogNodeKind::View)
    }));

    // Unmatched text filter shows empty match state without panicking, and ClearExplorerFilter resets both.
    app.explorer_filter.value = "__no_such_object_xyz__".into();
    app.rebuild_visible_explorer();
    assert_eq!(app.visible_explorer_indices().len(), 0);
    let _no_match_el = crate::ui::view_app(&app, &ctx);

    app.dispatch(AppCommand::ClearExplorerFilter, &mut ctx);
    assert_eq!(app.explorer_kind_filter, ExplorerKindFilter::All);
    assert!(app.explorer_filter.value.is_empty());
    assert_eq!(app.visible_explorer_indices().len(), full_count);

    // Dragging the explorer scrollbar track safely updates explorer_scroll.
    app.dispatch_drag(
        AppCommand::ExplorerScrollTrack,
        5.0,
        200.0,
        zero_ui::Rect::new(0.0, 0.0, 10.0, 260.0),
        &ctx,
    );
}

#[test]
fn sql_editor_click_positions_caret_inside_query_and_accepts_vietnamese_input() {
    use zero_ui::{AppEvent, Rect, ZApplication};

    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    app.tabs[0].editor.value = "SELECT * FROM Invoices\nWHERE Note = N''".into();
    app.tabs[0].editor.cursor = app.tabs[0].editor.value.len();
    app.tabs[0].editor.set_focused(false);

    // Simulate find bar input previously holding focus.
    app.v2.find_replace.open = true;
    app.v2.find_replace.find_input.set_focused(true);

    let editor_action = AppCommand::FocusEditor.to_id();
    let layout = crate::ui::sql_editor::sql_editor_layout(
        app.tabs[0].editor.line_count(),
        app.editor_rows,
    );
    let rect = Rect::new(260.0, 100.0, 700.0, 220.0);

    // Click inside line 1 at column 6 ("SELECT" | " * FROM Invoices") -> x = rect.x + left_pad + 6 * char_width.
    let click_x = rect.x + layout.left_pad + 6.0 * layout.char_width;
    let click_y = rect.y + layout.top_pad + 4.0;
    app.update(
        AppEvent::PointerDown {
            action: editor_action,
            x: click_x,
            y: click_y,
            rect,
        },
        &mut ctx,
    );
    // Trailing mouse-up Click(FocusEditor) must preserve the placed caret instead of jumping to the end.
    app.update(AppEvent::Click(editor_action), &mut ctx);

    assert!(app.tabs[0].editor.focused);
    assert!(!app.v2.find_replace.find_input.focused);
    assert_eq!(app.tabs[0].editor.line_col(), (1, 7));

    // Type Vietnamese text right at the middle cursor position.
    app.update(AppEvent::TextInput(" tiếng Việt".into()), &mut ctx);
    assert_eq!(
        app.tabs[0].editor.value,
        "SELECT tiếng Việt * FROM Invoices\nWHERE Note = N''"
    );

    // Drag inside line 1 and double-click to select without losing focus or selection on trailing Click.
    app.update(
        AppEvent::PointerDrag {
            action: editor_action,
            x: rect.x + layout.left_pad + 6.0 * layout.char_width,
            y: click_y,
            dx: -20.0,
            dy: 0.0,
            rect,
        },
        &mut ctx,
    );
    app.update(AppEvent::Click(editor_action), &mut ctx);
    assert_eq!(app.tabs[0].editor.selected_text(), Some(" tiếng Việt"));

    // Double-clicking on "Invoices" on line 1 selects only that identifier.
    app.update(
        AppEvent::PointerDown {
            action: editor_action,
            x: rect.x + layout.left_pad + 27.0 * layout.char_width,
            y: click_y,
            rect,
        },
        &mut ctx,
    );
    app.update(
        AppEvent::DoubleClick {
            action: Some(editor_action),
            x: rect.x + layout.left_pad + 27.0 * layout.char_width,
            y: click_y,
        },
        &mut ctx,
    );
    app.update(AppEvent::Click(editor_action), &mut ctx);
    assert_eq!(app.tabs[0].editor.selected_text(), Some("Invoices"));
}

#[test]
fn connect_modal_kind_dropdown_toggles_selects_closes_and_renders() {
    use zero_ui::{run_headless_smoke_test, AppEvent, KeyCode, ZApplication};

    assert_eq!(
        AppCommand::from_id(AppCommand::ToggleConnectKindPicker.to_id()),
        Some(AppCommand::ToggleConnectKindPicker)
    );
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);
    app.dispatch(AppCommand::OpenConnectModal, &mut ctx);
    assert!(!app.connect_form.kind_picker_open);
    let (closed_nodes, _, _, _) = run_headless_smoke_test(&app, &ctx, 1360.0, 840.0);

    app.dispatch(AppCommand::ToggleConnectKindPicker, &mut ctx);
    assert!(app.connect_form.kind_picker_open);
    let (open_nodes, _, _, _) = run_headless_smoke_test(&app, &ctx, 1360.0, 840.0);
    assert!(open_nodes > closed_nodes);

    app.update(AppEvent::KeyPress(KeyCode::Escape), &mut ctx);
    assert!(!app.connect_form.kind_picker_open);
    assert!(matches!(app.overlay, ActiveOverlay::ConnectModal));

    app.dispatch(AppCommand::ToggleConnectKindPicker, &mut ctx);
    app.dispatch(AppCommand::SelectConnectKind(DbKind::Mongo), &mut ctx);
    assert_eq!(app.connect_form.db_kind, DbKind::Mongo);
    assert_eq!(app.connect_form.port.value, "27017");
    assert!(!app.connect_form.kind_picker_open);
}
