use super::codec_v3::{from_id_v3, to_id_v3};
use super::tags_ext::*;
use super::AppCommand;
use zero_ui::ActionId;

pub(super) const fn to_id_ext2(cmd: AppCommand) -> Option<ActionId> {
    if let Some(id) = to_id_v3(cmd) {
        return Some(id);
    }
    match cmd {
        AppCommand::DismissContextMenu => Some(TAG_DISMISS_CONTEXT_MENU),
        AppCommand::InspectSelectedCell => Some(TAG_INSPECT_SELECTED_CELL),
        AppCommand::CopyInspectorText(false) => Some(TAG_COPY_INSPECTOR_RAW),
        AppCommand::CopyInspectorText(true) => Some(TAG_COPY_INSPECTOR_FMT),
        AppCommand::FilterGridBySelectedCell => Some(TAG_FILTER_BY_CELL),
        AppCommand::CopyRowAsSqlInsert => Some(TAG_COPY_ROW_SQL_INSERT),
        AppCommand::CopyRowAsMarkdown => Some(TAG_COPY_ROW_MARKDOWN),
        AppCommand::CopyAllFilteredRows => Some(TAG_COPY_ALL_FILTERED),
        AppCommand::SortResultDir(true) => Some(TAG_SORT_COL_ASC),
        AppCommand::SortResultDir(false) => Some(TAG_SORT_COL_DESC),
        AppCommand::ClearResultSort => Some(TAG_CLEAR_RESULT_SORT),
        AppCommand::CopyActiveColumnName => Some(TAG_COPY_COL_NAME),
        AppCommand::ToggleCommandPalette => Some(TAG_TOGGLE_PALETTE),
        AppCommand::FocusPaletteInput => Some(TAG_FOCUS_PALETTE_INPUT),
        AppCommand::PalettePrev => Some(TAG_PALETTE_PREV),
        AppCommand::PaletteNext => Some(TAG_PALETTE_NEXT),
        AppCommand::PaletteConfirm => Some(TAG_PALETTE_CONFIRM),
        AppCommand::ToggleLineComment => Some(TAG_TOGGLE_LINE_COMMENT),
        AppCommand::OpenFindReplace(false) => Some(TAG_OPEN_FIND_ONLY),
        AppCommand::OpenFindReplace(true) => Some(TAG_OPEN_FIND_REPLACE),
        AppCommand::CloseFindReplace => Some(TAG_CLOSE_FIND_REPLACE),
        AppCommand::FocusFindInput => Some(TAG_FOCUS_FIND_INPUT),
        AppCommand::FocusReplaceInput => Some(TAG_FOCUS_REPLACE_INPUT),
        AppCommand::FindNextInTab => Some(TAG_FIND_NEXT),
        AppCommand::ReplaceOneInTab => Some(TAG_REPLACE_ONE),
        AppCommand::ReplaceAllInTab => Some(TAG_REPLACE_ALL),
        AppCommand::ConfirmRenameTab => Some(TAG_CONFIRM_RENAME_TAB),
        AppCommand::OpenSqlFileModal(false) => Some(TAG_OPEN_SQL_FILE_READ),
        AppCommand::OpenSqlFileModal(true) => Some(TAG_OPEN_SQL_FILE_SAVE),
        AppCommand::SubmitSqlFileModal => Some(TAG_SUBMIT_SQL_FILE_MODAL),
        AppCommand::ExportActiveXlsx => Some(TAG_EXPORT_ACTIVE_XLSX),
        AppCommand::OpenImportDataModal => Some(TAG_OPEN_IMPORT_MODAL),
        AppCommand::FocusImportPath => Some(TAG_FOCUS_IMPORT_PATH),
        AppCommand::FocusImportTable => Some(TAG_FOCUS_IMPORT_TABLE),
        AppCommand::SubmitImportData => Some(TAG_SUBMIT_IMPORT_DATA),
        AppCommand::OpenSchemaDiffModal => Some(TAG_OPEN_SCHEMA_DIFF_MODAL),
        AppCommand::RunSchemaDiff => Some(TAG_RUN_SCHEMA_DIFF),
        AppCommand::OpenDiffMigrationTab => Some(TAG_OPEN_DIFF_MIGRATION_TAB),
        AppCommand::FocusSettingsGitDir => Some(TAG_FOCUS_SETTINGS_GIT_DIR),
        AppCommand::ApplySettingsGitDir => Some(TAG_APPLY_SETTINGS_GIT_DIR),
        AppCommand::OpenGridEditModal => Some(TAG_OPEN_GRID_EDIT_MODAL),
        AppCommand::FocusGridEditValue => Some(TAG_FOCUS_GRID_EDIT_VALUE),
        AppCommand::ToggleGridEditNull => Some(TAG_TOGGLE_GRID_EDIT_NULL),
        AppCommand::SubmitGridEditModal => Some(TAG_SUBMIT_GRID_EDIT_MODAL),
        AppCommand::StageDeleteSelectedRow => Some(TAG_STAGE_DELETE_ROW),
        AppCommand::PreviewStagedDml => Some(TAG_PREVIEW_STAGED_DML),
        AppCommand::ClearStagedGridEdits => Some(TAG_CLEAR_STAGED_EDITS),
        AppCommand::SelectPaletteCommand(i) => Some(BASE_SELECT_PALETTE_CMD + (i as u64) % V2_RANGE_LEN),
        AppCommand::OpenRenameTabModal(i) => Some(BASE_OPEN_RENAME_TAB + (i as u64) % V2_RANGE_LEN),
        AppCommand::DuplicateTab(i) => Some(BASE_DUPLICATE_TAB + (i as u64) % V2_RANGE_LEN),
        AppCommand::CloseOtherTabs(i) => Some(BASE_CLOSE_OTHER_TABS + (i as u64) % V2_RANGE_LEN),
        AppCommand::SelectScriptFile(i) => Some(BASE_SELECT_SCRIPT_FILE + (i as u64) % V2_RANGE_LEN),
        AppCommand::SelectDiffTargetProfile(i) => Some(BASE_SELECT_DIFF_PROFILE + (i as u64) % V2_RANGE_LEN),
        AppCommand::KillRemoteSession(i) => Some(BASE_KILL_REMOTE_SESSION + (i as u64) % V2_RANGE_LEN),
        AppCommand::BindTabToCurrentDb(i) => Some(BASE_BIND_TAB_DB + (i as u64) % V2_RANGE_LEN),
        AppCommand::ClearTabDbBinding(i) => Some(BASE_CLEAR_TAB_DB + (i as u64) % V2_RANGE_LEN),
        _ => None,
    }
}

pub(super) const fn from_id_ext2(id: ActionId) -> Option<AppCommand> {
    match id {
        TAG_DISMISS_CONTEXT_MENU => Some(AppCommand::DismissContextMenu),
        TAG_INSPECT_SELECTED_CELL => Some(AppCommand::InspectSelectedCell),
        TAG_COPY_INSPECTOR_RAW => Some(AppCommand::CopyInspectorText(false)),
        TAG_COPY_INSPECTOR_FMT => Some(AppCommand::CopyInspectorText(true)),
        TAG_FILTER_BY_CELL => Some(AppCommand::FilterGridBySelectedCell),
        TAG_COPY_ROW_SQL_INSERT => Some(AppCommand::CopyRowAsSqlInsert),
        TAG_COPY_ROW_MARKDOWN => Some(AppCommand::CopyRowAsMarkdown),
        TAG_COPY_ALL_FILTERED => Some(AppCommand::CopyAllFilteredRows),
        TAG_SORT_COL_ASC => Some(AppCommand::SortResultDir(true)),
        TAG_SORT_COL_DESC => Some(AppCommand::SortResultDir(false)),
        TAG_CLEAR_RESULT_SORT => Some(AppCommand::ClearResultSort),
        TAG_COPY_COL_NAME => Some(AppCommand::CopyActiveColumnName),
        TAG_TOGGLE_PALETTE => Some(AppCommand::ToggleCommandPalette),
        TAG_FOCUS_PALETTE_INPUT => Some(AppCommand::FocusPaletteInput),
        TAG_PALETTE_PREV => Some(AppCommand::PalettePrev),
        TAG_PALETTE_NEXT => Some(AppCommand::PaletteNext),
        TAG_PALETTE_CONFIRM => Some(AppCommand::PaletteConfirm),
        TAG_TOGGLE_LINE_COMMENT => Some(AppCommand::ToggleLineComment),
        TAG_OPEN_FIND_ONLY => Some(AppCommand::OpenFindReplace(false)),
        TAG_OPEN_FIND_REPLACE => Some(AppCommand::OpenFindReplace(true)),
        TAG_CLOSE_FIND_REPLACE => Some(AppCommand::CloseFindReplace),
        TAG_FOCUS_FIND_INPUT => Some(AppCommand::FocusFindInput),
        TAG_FOCUS_REPLACE_INPUT => Some(AppCommand::FocusReplaceInput),
        TAG_FIND_NEXT => Some(AppCommand::FindNextInTab),
        TAG_REPLACE_ONE => Some(AppCommand::ReplaceOneInTab),
        TAG_REPLACE_ALL => Some(AppCommand::ReplaceAllInTab),
        TAG_CONFIRM_RENAME_TAB => Some(AppCommand::ConfirmRenameTab),
        TAG_OPEN_SQL_FILE_READ => Some(AppCommand::OpenSqlFileModal(false)),
        TAG_OPEN_SQL_FILE_SAVE => Some(AppCommand::OpenSqlFileModal(true)),
        TAG_SUBMIT_SQL_FILE_MODAL => Some(AppCommand::SubmitSqlFileModal),
        TAG_EXPORT_ACTIVE_XLSX => Some(AppCommand::ExportActiveXlsx),
        TAG_OPEN_IMPORT_MODAL => Some(AppCommand::OpenImportDataModal),
        TAG_FOCUS_IMPORT_PATH => Some(AppCommand::FocusImportPath),
        TAG_FOCUS_IMPORT_TABLE => Some(AppCommand::FocusImportTable),
        TAG_SUBMIT_IMPORT_DATA => Some(AppCommand::SubmitImportData),
        TAG_OPEN_SCHEMA_DIFF_MODAL => Some(AppCommand::OpenSchemaDiffModal),
        TAG_RUN_SCHEMA_DIFF => Some(AppCommand::RunSchemaDiff),
        TAG_OPEN_DIFF_MIGRATION_TAB => Some(AppCommand::OpenDiffMigrationTab),
        TAG_FOCUS_SETTINGS_GIT_DIR => Some(AppCommand::FocusSettingsGitDir),
        TAG_APPLY_SETTINGS_GIT_DIR => Some(AppCommand::ApplySettingsGitDir),
        TAG_OPEN_GRID_EDIT_MODAL => Some(AppCommand::OpenGridEditModal),
        TAG_FOCUS_GRID_EDIT_VALUE => Some(AppCommand::FocusGridEditValue),
        TAG_TOGGLE_GRID_EDIT_NULL => Some(AppCommand::ToggleGridEditNull),
        TAG_SUBMIT_GRID_EDIT_MODAL => Some(AppCommand::SubmitGridEditModal),
        TAG_STAGE_DELETE_ROW => Some(AppCommand::StageDeleteSelectedRow),
        TAG_PREVIEW_STAGED_DML => Some(AppCommand::PreviewStagedDml),
        TAG_CLEAR_STAGED_EDITS => Some(AppCommand::ClearStagedGridEdits),
        x if x >= BASE_SELECT_PALETTE_CMD && x < BASE_SELECT_PALETTE_CMD + V2_RANGE_LEN => {
            Some(AppCommand::SelectPaletteCommand((x - BASE_SELECT_PALETTE_CMD) as usize))
        }
        x if x >= BASE_OPEN_RENAME_TAB && x < BASE_OPEN_RENAME_TAB + V2_RANGE_LEN => {
            Some(AppCommand::OpenRenameTabModal((x - BASE_OPEN_RENAME_TAB) as usize))
        }
        x if x >= BASE_DUPLICATE_TAB && x < BASE_DUPLICATE_TAB + V2_RANGE_LEN => {
            Some(AppCommand::DuplicateTab((x - BASE_DUPLICATE_TAB) as usize))
        }
        x if x >= BASE_CLOSE_OTHER_TABS && x < BASE_CLOSE_OTHER_TABS + V2_RANGE_LEN => {
            Some(AppCommand::CloseOtherTabs((x - BASE_CLOSE_OTHER_TABS) as usize))
        }
        x if x >= BASE_SELECT_SCRIPT_FILE && x < BASE_SELECT_SCRIPT_FILE + V2_RANGE_LEN => {
            Some(AppCommand::SelectScriptFile((x - BASE_SELECT_SCRIPT_FILE) as usize))
        }
        x if x >= BASE_SELECT_DIFF_PROFILE && x < BASE_SELECT_DIFF_PROFILE + V2_RANGE_LEN => {
            Some(AppCommand::SelectDiffTargetProfile((x - BASE_SELECT_DIFF_PROFILE) as usize))
        }
        x if x >= BASE_KILL_REMOTE_SESSION && x < BASE_KILL_REMOTE_SESSION + V2_RANGE_LEN => {
            Some(AppCommand::KillRemoteSession((x - BASE_KILL_REMOTE_SESSION) as usize))
        }
        x if x >= BASE_BIND_TAB_DB && x < BASE_BIND_TAB_DB + V2_RANGE_LEN => {
            Some(AppCommand::BindTabToCurrentDb((x - BASE_BIND_TAB_DB) as usize))
        }
        x if x >= BASE_CLEAR_TAB_DB && x < BASE_CLEAR_TAB_DB + V2_RANGE_LEN => {
            Some(AppCommand::ClearTabDbBinding((x - BASE_CLEAR_TAB_DB) as usize))
        }
        other => from_id_v3(other),
    }
}
