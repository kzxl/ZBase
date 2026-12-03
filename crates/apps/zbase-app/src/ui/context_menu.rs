use crate::app::command::{AppCommand, DrawerKind};
use crate::app::v2_state::ContextMenuTarget;
use crate::app::ZBaseApp;
use zbase_core::CatalogNodeKind;
use zero_ui::{box_el, z_context_menu, Element, MenuItem, UiContext};

pub fn view_context_menu(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let Some(ref cm) = app.v2.context_menu else {
        return box_el();
    };
    let s = app.tr_ext();
    let v3 = app.tr_v3();
    let t = &ctx.theme;
    let items: Vec<Option<MenuItem<'_>>> = match cm.target {
        ContextMenuTarget::ExplorerNode(idx) => build_explorer_items(app, idx, s, v3),
        ContextMenuTarget::ResultCell { col, .. } => build_result_cell_items(col, s, v3),
        ContextMenuTarget::ResultRow(_) => build_result_row_items(s),
        ContextMenuTarget::ResultColumn(col) => build_result_col_items(col, s, v3),
        ContextMenuTarget::QueryTab(tab_idx) => build_tab_items(app, tab_idx, s),
        ContextMenuTarget::SqlEditor => build_editor_items(s),
    };
    if items.is_empty() {
        return box_el();
    }
    z_context_menu(
        &items,
        cm.x,
        cm.y,
        ctx.window_size,
        AppCommand::DismissContextMenu.to_id(),
        t,
    )
}

fn item<'a>(label: &'a str, shortcut: Option<&'a str>, cmd: AppCommand) -> Option<MenuItem<'a>> {
    Some(MenuItem {
        label,
        shortcut,
        action: cmd.to_id(),
        danger: false,
        disabled: false,
    })
}

fn danger_item<'a>(
    label: &'a str,
    shortcut: Option<&'a str>,
    cmd: AppCommand,
    disabled: bool,
) -> Option<MenuItem<'a>> {
    Some(MenuItem {
        label,
        shortcut,
        action: cmd.to_id(),
        danger: true,
        disabled,
    })
}

fn build_explorer_items<'a>(
    app: &ZBaseApp,
    idx: usize,
    s: &'a crate::platform::i18n_ext::ExtStrings,
    v3: &'a crate::platform::i18n_v3::V3Strings,
) -> Vec<Option<MenuItem<'a>>> {
    let Some(entry) = app.explorer.get(idx) else {
        return Vec::new();
    };
    if entry.node.parent_id.is_none() {
        return vec![
            item(s.ctx_copy_name, None, AppCommand::ExplorerQuickCopyName),
            item("Refresh", None, AppCommand::RefreshExplorer),
            item(v3.er_diagram, None, AppCommand::OpenErDiagramModal),
        ];
    }
    match entry.node.kind {
        CatalogNodeKind::Table | CatalogNodeKind::View => vec![
            item(s.ctx_select_top, None, AppCommand::ExplorerQuickSelect),
            item("Browse Virtual (>10M)", None, AppCommand::BrowseTableVirtual),
            item(s.ctx_count_rows, None, AppCommand::ExplorerQuickCount),
            item(
                s.ctx_inspect_schema,
                None,
                AppCommand::ToggleRightDrawer(DrawerKind::TableSchema),
            ),
            item(v3.er_diagram, None, AppCommand::OpenErDiagramModal),
            None,
            item(s.ctx_gen_ddl, None, AppCommand::GenerateCreateTableDdl),
            item(v3.ctx_generate_model, None, AppCommand::OpenCodegenModal(false)),
            item(s.ctx_gen_insert, None, AppCommand::GenerateInsertTemplate),
            item(s.ctx_gen_update, None, AppCommand::GenerateUpdateTemplate),
            item(s.ctx_gen_delete, None, AppCommand::GenerateDeleteTemplate),
            None,
            item(s.ctx_snapshot_git, None, AppCommand::GitSnapshotTables),
            item(s.ctx_copy_name, None, AppCommand::ExplorerQuickCopyName),
        ],
        CatalogNodeKind::Procedure | CatalogNodeKind::Function | CatalogNodeKind::Trigger => vec![
            item(s.ctx_open_source, None, AppCommand::ExplorerQuickOpenSource),
            item(
                s.ctx_run_sp,
                None,
                AppCommand::ToggleRightDrawer(DrawerKind::SpInspector),
            ),
            None,
            item(s.ctx_copy_name, None, AppCommand::ExplorerQuickCopyName),
        ],
        _ => vec![item(s.ctx_copy_name, None, AppCommand::ExplorerQuickCopyName)],
    }
}

fn build_result_cell_items<'a>(
    col: usize,
    s: &'a crate::platform::i18n_ext::ExtStrings,
    v3: &'a crate::platform::i18n_v3::V3Strings,
) -> Vec<Option<MenuItem<'a>>> {
    vec![
        item(s.ctx_copy_cell, None, AppCommand::CopySelectedCell),
        item(s.ctx_inspect_cell, None, AppCommand::InspectSelectedCell),
        item(s.ctx_filter_cell, None, AppCommand::FilterGridBySelectedCell),
        item("Copy Column as SQL IN (...)", None, AppCommand::CopyColumnAsSqlIn),
        item(v3.profile_col, None, AppCommand::OpenColumnProfiler),
        item(v3.jump_fk_row, None, AppCommand::JumpToFkRow),
        item(v3.ctx_generate_model, None, AppCommand::OpenCodegenModal(true)),
        None,
        item("Pin / Unpin Column", None, AppCommand::TogglePinColumn(col)),
        item("Hide Column", None, AppCommand::ToggleHideColumn(col)),
        None,
        item(s.ctx_copy_row, None, AppCommand::CopySelectedRow),
        item(
            s.ctx_copy_row_hdr,
            None,
            AppCommand::CopySelectedRowWithHeaders,
        ),
        item("Copy Row as JSON", None, AppCommand::CopySelectedRowAsJson),
        item("Copy Row as CSV", None, AppCommand::CopySelectedRowAsCsv),
        item(s.ctx_copy_sql_insert, None, AppCommand::CopyRowAsSqlInsert),
        item(s.ctx_copy_markdown, None, AppCommand::CopyRowAsMarkdown),
        item(s.ctx_copy_filtered, None, AppCommand::CopyAllFilteredRows),
        None,
        item(s.ctx_edit_cell, None, AppCommand::OpenGridEditModal),
        danger_item(s.ctx_stage_delete, None, AppCommand::StageDeleteSelectedRow, false),
    ]
}

fn build_result_row_items<'a>(
    s: &'a crate::platform::i18n_ext::ExtStrings,
) -> Vec<Option<MenuItem<'a>>> {
    vec![
        item(s.ctx_copy_row, None, AppCommand::CopySelectedRow),
        item(
            s.ctx_copy_row_hdr,
            None,
            AppCommand::CopySelectedRowWithHeaders,
        ),
        item("Copy Row as JSON", None, AppCommand::CopySelectedRowAsJson),
        item("Copy Row as CSV", None, AppCommand::CopySelectedRowAsCsv),
        item(s.ctx_copy_sql_insert, None, AppCommand::CopyRowAsSqlInsert),
        item(s.ctx_copy_markdown, None, AppCommand::CopyRowAsMarkdown),
        item(s.ctx_copy_filtered, None, AppCommand::CopyAllFilteredRows),
        None,
        danger_item(s.ctx_stage_delete, None, AppCommand::StageDeleteSelectedRow, false),
    ]
}

fn build_result_col_items<'a>(
    col: usize,
    s: &'a crate::platform::i18n_ext::ExtStrings,
    v3: &'a crate::platform::i18n_v3::V3Strings,
) -> Vec<Option<MenuItem<'a>>> {
    vec![
        item(s.ctx_sort_asc, None, AppCommand::SortResultDir(true)),
        item(s.ctx_sort_desc, None, AppCommand::SortResultDir(false)),
        item(s.ctx_clear_sort, None, AppCommand::ClearResultSort),
        None,
        item("Pin / Unpin Column", None, AppCommand::TogglePinColumn(col)),
        item("Hide Column", None, AppCommand::ToggleHideColumn(col)),
        item("Reset Columns", None, AppCommand::ResetGridColumns),
        None,
        item("Copy Column as SQL IN (...)", None, AppCommand::CopyColumnAsSqlIn),
        item(v3.profile_col, None, AppCommand::OpenColumnProfiler),
        item(s.ctx_copy_col_name, None, AppCommand::CopyActiveColumnName),
        item(s.ctx_copy_filtered, None, AppCommand::CopyAllFilteredRows),
    ]
}

fn build_tab_items<'a>(
    app: &ZBaseApp,
    tab_idx: usize,
    s: &'a crate::platform::i18n_ext::ExtStrings,
) -> Vec<Option<MenuItem<'a>>> {
    let can_close = app.tabs.len() > 1;
    let is_bound = app
        .tabs
        .get(tab_idx)
        .is_some_and(|t| t.bound_database.is_some());
    let bind_item = if is_bound {
        item(
            s.ctx_clear_tab_db,
            None,
            AppCommand::ClearTabDbBinding(tab_idx),
        )
    } else {
        item(
            s.ctx_bind_tab_db,
            None,
            AppCommand::BindTabToCurrentDb(tab_idx),
        )
    };
    vec![
        item(s.ctx_rename_tab, None, AppCommand::OpenRenameTabModal(tab_idx)),
        item(s.ctx_duplicate_tab, None, AppCommand::DuplicateTab(tab_idx)),
        item(s.save_file, None, AppCommand::OpenSqlFileModal(true)),
        None,
        bind_item,
        None,
        danger_item(
            s.ctx_close_tab,
            Some("Ctrl+W"),
            AppCommand::CloseTab(tab_idx),
            !can_close,
        ),
        danger_item(
            s.ctx_close_other_tabs,
            None,
            AppCommand::CloseOtherTabs(tab_idx),
            !can_close,
        ),
    ]
}

fn build_editor_items<'a>(
    s: &'a crate::platform::i18n_ext::ExtStrings,
) -> Vec<Option<MenuItem<'a>>> {
    vec![
        item(s.ctx_run_selection, Some("F5"), AppCommand::RunQuery),
        item(s.ctx_est_plan, Some("Ctrl+L"), AppCommand::RunEstimatedPlan),
        item(s.ctx_act_plan, Some("Ctrl+M"), AppCommand::RunActualPlan),
        None,
        item(s.ctx_format_sql, Some("Alt+Shift+F"), AppCommand::FormatActiveSql),
        item(s.ctx_toggle_comment, Some("Ctrl+/"), AppCommand::ToggleLineComment),
        item(s.ctx_autocomplete, Some("Ctrl+Space"), AppCommand::TriggerAutocomplete),
        None,
        item(s.ctx_save_snippet, None, AppCommand::SaveCurrentTabAsSnippet),
        item(s.save_file, None, AppCommand::OpenSqlFileModal(true)),
    ]
}
