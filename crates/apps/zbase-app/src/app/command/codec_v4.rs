use super::tags_v4::*;
use super::{AppCommand, ConnectField, DrawerKind};
use zbase_core::AiTaskKind;
use zero_ui::ActionId;

pub(super) const fn to_id_v4(cmd: AppCommand) -> Option<ActionId> {
    match cmd {
        AppCommand::CycleConnectSslMode => Some(TAG_CYCLE_CONNECT_SSL_MODE),
        AppCommand::ToggleSshSection => Some(TAG_TOGGLE_SSH_SECTION),
        AppCommand::ToggleSshEnabled => Some(TAG_TOGGLE_SSH_ENABLED),
        AppCommand::CycleSshAuthKind => Some(TAG_CYCLE_SSH_AUTH_KIND),
        AppCommand::ToggleSshSaveSecret => Some(TAG_TOGGLE_SSH_SAVE_SECRET),
        AppCommand::ToggleSshSecretMask => Some(TAG_TOGGLE_SSH_SECRET_MASK),
        AppCommand::FocusConnectField(ConnectField::CaCert) => Some(TAG_CONNECT_FIELD_CA_CERT),
        AppCommand::FocusConnectField(ConnectField::SshHost) => Some(TAG_CONNECT_FIELD_SSH_HOST),
        AppCommand::FocusConnectField(ConnectField::SshPort) => Some(TAG_CONNECT_FIELD_SSH_PORT),
        AppCommand::FocusConnectField(ConnectField::SshUser) => Some(TAG_CONNECT_FIELD_SSH_USER),
        AppCommand::FocusConnectField(ConnectField::SshKeyPath) => {
            Some(TAG_CONNECT_FIELD_SSH_KEY_PATH)
        }
        AppCommand::FocusConnectField(ConnectField::SshSecret) => Some(TAG_CONNECT_FIELD_SSH_SECRET),
        AppCommand::PreviewImportFile => Some(TAG_PREVIEW_IMPORT_FILE),
        AppCommand::ToggleImportColumn(i) => {
            Some(BASE_TOGGLE_IMPORT_COL + (i as u64) % V4_RANGE_LEN)
        }
        AppCommand::SubmitBulkImportDirect => Some(TAG_SUBMIT_BULK_IMPORT_DIRECT),
        AppCommand::CancelBulkImport => Some(TAG_CANCEL_BULK_IMPORT),
        AppCommand::ToggleTxMode => Some(TAG_TOGGLE_TX_MODE),
        AppCommand::TxBegin => Some(TAG_TX_BEGIN),
        AppCommand::TxCommit => Some(TAG_TX_COMMIT),
        AppCommand::TxRollback => Some(TAG_TX_ROLLBACK),
        AppCommand::RunStatementAtCursor => Some(TAG_RUN_STATEMENT_AT_CURSOR),
        AppCommand::EditorUndo => Some(TAG_EDITOR_UNDO),
        AppCommand::EditorRedo => Some(TAG_EDITOR_REDO),
        AppCommand::JumpToEditorLine(line) => {
            Some(BASE_JUMP_TO_EDITOR_LINE + (line as u64) % V4_LINE_RANGE_LEN)
        }
        AppCommand::BrowseSqlFile => Some(TAG_BROWSE_SQL_FILE),
        AppCommand::BrowseImportFile => Some(TAG_BROWSE_IMPORT_FILE),
        AppCommand::BrowseGitRepoDir => Some(TAG_BROWSE_GIT_REPO_DIR),
        AppCommand::BrowseSslCaCert => Some(TAG_BROWSE_SSL_CA_CERT),
        AppCommand::BrowseSshKey => Some(TAG_BROWSE_SSH_KEY),
        AppCommand::TogglePinColumn(col) => {
            Some(BASE_TOGGLE_PIN_COL + (col as u64) % V4_RANGE_LEN)
        }
        AppCommand::ToggleHideColumn(col) => {
            Some(BASE_TOGGLE_HIDE_COL + (col as u64) % V4_RANGE_LEN)
        }
        AppCommand::ResetGridColumns => Some(TAG_RESET_GRID_COLUMNS),
        AppCommand::ToggleColumnPicker => Some(TAG_TOGGLE_COLUMN_PICKER),
        AppCommand::CopyColumnAsSqlIn => Some(TAG_COPY_COLUMN_SQL_IN),
        AppCommand::CopySelectedRowAsJson => Some(TAG_COPY_ROW_JSON),
        AppCommand::CopySelectedRowAsCsv => Some(TAG_COPY_ROW_CSV),
        AppCommand::ShowDocTreeTab => Some(TAG_SHOW_DOC_TREE_TAB),
        AppCommand::DocTreeToggleNode(idx) => {
            Some(BASE_DOC_TREE_TOGGLE_NODE + (idx as u64) % V4_RANGE_LEN)
        }
        AppCommand::DocTreeExpandAll(true) => Some(TAG_DOC_TREE_EXPAND_ALL),
        AppCommand::DocTreeExpandAll(false) => Some(TAG_DOC_TREE_COLLAPSE_ALL),
        AppCommand::FocusDocTreeFilter => Some(TAG_FOCUS_DOC_TREE_FILTER),
        AppCommand::EditSelectedDocument => Some(TAG_EDIT_SELECTED_DOCUMENT),
        AppCommand::ToggleRightDrawer(DrawerKind::AiAssistant) => Some(TAG_DRAWER_AI),
        AppCommand::AiCycleProvider => Some(TAG_AI_CYCLE_PROVIDER),
        AppCommand::AiToggleConfig => Some(TAG_AI_TOGGLE_CONFIG),
        AppCommand::AiFocusPrompt => Some(TAG_AI_FOCUS_PROMPT),
        AppCommand::AiFocusEndpoint => Some(TAG_AI_FOCUS_ENDPOINT),
        AppCommand::AiFocusModel => Some(TAG_AI_FOCUS_MODEL),
        AppCommand::AiFocusApiKey => Some(TAG_AI_FOCUS_API_KEY),
        AppCommand::AiSaveApiKey => Some(TAG_AI_SAVE_API_KEY),
        AppCommand::AiSetTask(AiTaskKind::GenerateSql) => Some(TAG_AI_TASK_GEN),
        AppCommand::AiSetTask(AiTaskKind::FixError) => Some(TAG_AI_TASK_FIX),
        AppCommand::AiSetTask(AiTaskKind::AdvisePlan) => Some(TAG_AI_TASK_PLAN),
        AppCommand::AiSendPrompt => Some(TAG_AI_SEND_PROMPT),
        AppCommand::AiInsertSqlToTab => Some(TAG_AI_INSERT_SQL),
        AppCommand::OpenDataDiffModal => Some(TAG_OPEN_DATA_DIFF_MODAL),
        AppCommand::FocusDataDiffTable => Some(TAG_FOCUS_DATA_DIFF_TABLE),
        AppCommand::FocusDataDiffPk => Some(TAG_FOCUS_DATA_DIFF_PK),
        AppCommand::SelectDataDiffProfile(idx) => {
            Some(BASE_SELECT_DATA_DIFF_PROFILE + (idx as u64) % V4_RANGE_LEN)
        }
        AppCommand::RunDataDiff => Some(TAG_RUN_DATA_DIFF),
        AppCommand::ToggleDataDiffRow(idx) => {
            Some(BASE_TOGGLE_DATA_DIFF_ROW + (idx as u64) % V4_RANGE_LEN)
        }
        AppCommand::OpenDataDiffSyncTab => Some(TAG_OPEN_DATA_DIFF_SYNC_TAB),
        _ => None,
    }
}

pub(super) const fn from_id_v4(id: ActionId) -> Option<AppCommand> {
    match id {
        TAG_CYCLE_CONNECT_SSL_MODE => Some(AppCommand::CycleConnectSslMode),
        TAG_TOGGLE_SSH_SECTION => Some(AppCommand::ToggleSshSection),
        TAG_TOGGLE_SSH_ENABLED => Some(AppCommand::ToggleSshEnabled),
        TAG_CYCLE_SSH_AUTH_KIND => Some(AppCommand::CycleSshAuthKind),
        TAG_TOGGLE_SSH_SAVE_SECRET => Some(AppCommand::ToggleSshSaveSecret),
        TAG_TOGGLE_SSH_SECRET_MASK => Some(AppCommand::ToggleSshSecretMask),
        TAG_CONNECT_FIELD_CA_CERT => Some(AppCommand::FocusConnectField(ConnectField::CaCert)),
        TAG_CONNECT_FIELD_SSH_HOST => Some(AppCommand::FocusConnectField(ConnectField::SshHost)),
        TAG_CONNECT_FIELD_SSH_PORT => Some(AppCommand::FocusConnectField(ConnectField::SshPort)),
        TAG_CONNECT_FIELD_SSH_USER => Some(AppCommand::FocusConnectField(ConnectField::SshUser)),
        TAG_CONNECT_FIELD_SSH_KEY_PATH => {
            Some(AppCommand::FocusConnectField(ConnectField::SshKeyPath))
        }
        TAG_CONNECT_FIELD_SSH_SECRET => {
            Some(AppCommand::FocusConnectField(ConnectField::SshSecret))
        }
        TAG_PREVIEW_IMPORT_FILE => Some(AppCommand::PreviewImportFile),
        TAG_SUBMIT_BULK_IMPORT_DIRECT => Some(AppCommand::SubmitBulkImportDirect),
        TAG_CANCEL_BULK_IMPORT => Some(AppCommand::CancelBulkImport),
        TAG_TOGGLE_TX_MODE => Some(AppCommand::ToggleTxMode),
        TAG_TX_BEGIN => Some(AppCommand::TxBegin),
        TAG_TX_COMMIT => Some(AppCommand::TxCommit),
        TAG_TX_ROLLBACK => Some(AppCommand::TxRollback),
        TAG_RUN_STATEMENT_AT_CURSOR => Some(AppCommand::RunStatementAtCursor),
        TAG_EDITOR_UNDO => Some(AppCommand::EditorUndo),
        TAG_EDITOR_REDO => Some(AppCommand::EditorRedo),
        TAG_BROWSE_SQL_FILE => Some(AppCommand::BrowseSqlFile),
        TAG_BROWSE_IMPORT_FILE => Some(AppCommand::BrowseImportFile),
        TAG_BROWSE_GIT_REPO_DIR => Some(AppCommand::BrowseGitRepoDir),
        TAG_BROWSE_SSL_CA_CERT => Some(AppCommand::BrowseSslCaCert),
        TAG_BROWSE_SSH_KEY => Some(AppCommand::BrowseSshKey),
        TAG_RESET_GRID_COLUMNS => Some(AppCommand::ResetGridColumns),
        TAG_TOGGLE_COLUMN_PICKER => Some(AppCommand::ToggleColumnPicker),
        TAG_COPY_COLUMN_SQL_IN => Some(AppCommand::CopyColumnAsSqlIn),
        TAG_COPY_ROW_JSON => Some(AppCommand::CopySelectedRowAsJson),
        TAG_COPY_ROW_CSV => Some(AppCommand::CopySelectedRowAsCsv),
        TAG_SHOW_DOC_TREE_TAB => Some(AppCommand::ShowDocTreeTab),
        TAG_DOC_TREE_EXPAND_ALL => Some(AppCommand::DocTreeExpandAll(true)),
        TAG_DOC_TREE_COLLAPSE_ALL => Some(AppCommand::DocTreeExpandAll(false)),
        TAG_FOCUS_DOC_TREE_FILTER => Some(AppCommand::FocusDocTreeFilter),
        TAG_EDIT_SELECTED_DOCUMENT => Some(AppCommand::EditSelectedDocument),
        TAG_DRAWER_AI => Some(AppCommand::ToggleRightDrawer(DrawerKind::AiAssistant)),
        TAG_AI_CYCLE_PROVIDER => Some(AppCommand::AiCycleProvider),
        TAG_AI_TOGGLE_CONFIG => Some(AppCommand::AiToggleConfig),
        TAG_AI_FOCUS_PROMPT => Some(AppCommand::AiFocusPrompt),
        TAG_AI_FOCUS_ENDPOINT => Some(AppCommand::AiFocusEndpoint),
        TAG_AI_FOCUS_MODEL => Some(AppCommand::AiFocusModel),
        TAG_AI_FOCUS_API_KEY => Some(AppCommand::AiFocusApiKey),
        TAG_AI_SAVE_API_KEY => Some(AppCommand::AiSaveApiKey),
        TAG_AI_TASK_GEN => Some(AppCommand::AiSetTask(AiTaskKind::GenerateSql)),
        TAG_AI_TASK_FIX => Some(AppCommand::AiSetTask(AiTaskKind::FixError)),
        TAG_AI_TASK_PLAN => Some(AppCommand::AiSetTask(AiTaskKind::AdvisePlan)),
        TAG_AI_SEND_PROMPT => Some(AppCommand::AiSendPrompt),
        TAG_AI_INSERT_SQL => Some(AppCommand::AiInsertSqlToTab),
        TAG_OPEN_DATA_DIFF_MODAL => Some(AppCommand::OpenDataDiffModal),
        TAG_FOCUS_DATA_DIFF_TABLE => Some(AppCommand::FocusDataDiffTable),
        TAG_FOCUS_DATA_DIFF_PK => Some(AppCommand::FocusDataDiffPk),
        TAG_RUN_DATA_DIFF => Some(AppCommand::RunDataDiff),
        TAG_OPEN_DATA_DIFF_SYNC_TAB => Some(AppCommand::OpenDataDiffSyncTab),
        x if x >= BASE_TOGGLE_IMPORT_COL && x < BASE_TOGGLE_IMPORT_COL + V4_RANGE_LEN => {
            Some(AppCommand::ToggleImportColumn((x - BASE_TOGGLE_IMPORT_COL) as usize))
        }
        x if x >= BASE_JUMP_TO_EDITOR_LINE && x < BASE_JUMP_TO_EDITOR_LINE + V4_LINE_RANGE_LEN => {
            Some(AppCommand::JumpToEditorLine((x - BASE_JUMP_TO_EDITOR_LINE) as usize))
        }
        x if x >= BASE_TOGGLE_PIN_COL && x < BASE_TOGGLE_PIN_COL + V4_RANGE_LEN => {
            Some(AppCommand::TogglePinColumn((x - BASE_TOGGLE_PIN_COL) as usize))
        }
        x if x >= BASE_TOGGLE_HIDE_COL && x < BASE_TOGGLE_HIDE_COL + V4_RANGE_LEN => {
            Some(AppCommand::ToggleHideColumn((x - BASE_TOGGLE_HIDE_COL) as usize))
        }
        x if x >= BASE_DOC_TREE_TOGGLE_NODE && x < BASE_DOC_TREE_TOGGLE_NODE + V4_RANGE_LEN => {
            Some(AppCommand::DocTreeToggleNode((x - BASE_DOC_TREE_TOGGLE_NODE) as usize))
        }
        x if x >= BASE_SELECT_DATA_DIFF_PROFILE
            && x < BASE_SELECT_DATA_DIFF_PROFILE + V4_RANGE_LEN =>
        {
            Some(AppCommand::SelectDataDiffProfile(
                (x - BASE_SELECT_DATA_DIFF_PROFILE) as usize,
            ))
        }
        x if x >= BASE_TOGGLE_DATA_DIFF_ROW && x < BASE_TOGGLE_DATA_DIFF_ROW + V4_RANGE_LEN => {
            Some(AppCommand::ToggleDataDiffRow((x - BASE_TOGGLE_DATA_DIFF_ROW) as usize))
        }
        _ => None,
    }
}
