use super::tags_v4::*;
use super::{AppCommand, ConnectField};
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
        _ => None,
    }
}
