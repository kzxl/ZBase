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
