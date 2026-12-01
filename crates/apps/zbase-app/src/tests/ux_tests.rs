use crate::app::command::{AppCommand, DrawerKind};
use crate::app::state::RightDrawer;
use crate::app::ZBaseApp;
use crate::platform::config::Language;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};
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
