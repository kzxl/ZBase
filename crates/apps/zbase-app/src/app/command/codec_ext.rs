use super::codec_ext2::{from_id_ext2, to_id_ext2};
use super::tags::*;
use super::{AppCommand, DrawerKind};
use zero_ui::ActionId;

pub(super) const fn to_id_ext(cmd: AppCommand) -> Option<ActionId> {
    if let Some(id) = to_id_ext2(cmd) {
        return Some(id);
    }
    match cmd {
        AppCommand::ToggleRightDrawer(DrawerKind::DbaMonitor) => Some(TAG_DRAWER_MONITOR),
        AppCommand::FormatActiveSql => Some(TAG_FORMAT_SQL),
        AppCommand::ExportActiveMarkdown => Some(TAG_EXPORT_MD),
        AppCommand::ExportActiveSqlInsert => Some(TAG_EXPORT_SQL),
        AppCommand::GenerateCreateTableDdl => Some(TAG_GEN_CREATE_DDL),
        AppCommand::GenerateInsertTemplate => Some(TAG_GEN_INSERT),
        AppCommand::GenerateUpdateTemplate => Some(TAG_GEN_UPDATE),
        AppCommand::GenerateDeleteTemplate => Some(TAG_GEN_DELETE),
        AppCommand::CancelRunningQuery => Some(TAG_CANCEL_QUERY),
        AppCommand::CycleQueryTimeout => Some(TAG_CYCLE_TIMEOUT),
        AppCommand::GitDeploySelectedToTab => Some(TAG_GIT_DEPLOY_TAB),
        AppCommand::GitSnapshotTables => Some(TAG_GIT_SNAPSHOT_TABLES),
        AppCommand::ToggleSnippetsModal => Some(TAG_TOGGLE_SNIPPETS),
        AppCommand::FocusSnippetFilter => Some(TAG_FOCUS_SNIPPET_FILTER),
        AppCommand::SaveCurrentTabAsSnippet => Some(TAG_SAVE_SNIPPET),
        AppCommand::TriggerAutocomplete => Some(TAG_TRIGGER_AUTOCOMPLETE),
        AppCommand::DismissAutocomplete => Some(TAG_DISMISS_AUTOCOMPLETE),
        AppCommand::SaveActiveSqlFile => Some(TAG_SAVE_SQL_FILE),
        AppCommand::LoadActiveSqlFile => Some(TAG_LOAD_SQL_FILE),
        AppCommand::RefreshDbaMonitor => Some(TAG_REFRESH_MONITOR),
        AppCommand::SelectSnippet(i) => Some(BASE_SELECT_SNIPPET + (i as u64) % RANGE_LEN),
        AppCommand::DeleteSnippet(i) => Some(BASE_DELETE_SNIPPET + (i as u64) % RANGE_LEN),
        AppCommand::AcceptAutocomplete(i) => {
            Some(BASE_ACCEPT_AUTOCOMPLETE + (i as u64) % RANGE_LEN)
        }
        AppCommand::NavigateDepTarget(i) => Some(BASE_NAV_DEP_TARGET + (i as u64) % RANGE_LEN),
        AppCommand::NavigateDepCaller(i) => Some(BASE_NAV_DEP_CALLER + (i as u64) % RANGE_LEN),
        _ => None,
    }
}

pub(super) const fn from_id_ext(id: ActionId) -> Option<AppCommand> {
    match id {
        TAG_DRAWER_MONITOR => Some(AppCommand::ToggleRightDrawer(DrawerKind::DbaMonitor)),
        TAG_FORMAT_SQL => Some(AppCommand::FormatActiveSql),
        TAG_EXPORT_MD => Some(AppCommand::ExportActiveMarkdown),
        TAG_EXPORT_SQL => Some(AppCommand::ExportActiveSqlInsert),
        TAG_GEN_CREATE_DDL => Some(AppCommand::GenerateCreateTableDdl),
        TAG_GEN_INSERT => Some(AppCommand::GenerateInsertTemplate),
        TAG_GEN_UPDATE => Some(AppCommand::GenerateUpdateTemplate),
        TAG_GEN_DELETE => Some(AppCommand::GenerateDeleteTemplate),
        TAG_CANCEL_QUERY => Some(AppCommand::CancelRunningQuery),
        TAG_CYCLE_TIMEOUT => Some(AppCommand::CycleQueryTimeout),
        TAG_GIT_DEPLOY_TAB => Some(AppCommand::GitDeploySelectedToTab),
        TAG_GIT_SNAPSHOT_TABLES => Some(AppCommand::GitSnapshotTables),
        TAG_TOGGLE_SNIPPETS => Some(AppCommand::ToggleSnippetsModal),
        TAG_FOCUS_SNIPPET_FILTER => Some(AppCommand::FocusSnippetFilter),
        TAG_SAVE_SNIPPET => Some(AppCommand::SaveCurrentTabAsSnippet),
        TAG_TRIGGER_AUTOCOMPLETE => Some(AppCommand::TriggerAutocomplete),
        TAG_DISMISS_AUTOCOMPLETE => Some(AppCommand::DismissAutocomplete),
        TAG_SAVE_SQL_FILE => Some(AppCommand::SaveActiveSqlFile),
        TAG_LOAD_SQL_FILE => Some(AppCommand::LoadActiveSqlFile),
        TAG_REFRESH_MONITOR => Some(AppCommand::RefreshDbaMonitor),
        x if x >= BASE_SELECT_SNIPPET && x < BASE_SELECT_SNIPPET + RANGE_LEN => {
            Some(AppCommand::SelectSnippet((x - BASE_SELECT_SNIPPET) as usize))
        }
        x if x >= BASE_DELETE_SNIPPET && x < BASE_DELETE_SNIPPET + RANGE_LEN => {
            Some(AppCommand::DeleteSnippet((x - BASE_DELETE_SNIPPET) as usize))
        }
        x if x >= BASE_ACCEPT_AUTOCOMPLETE && x < BASE_ACCEPT_AUTOCOMPLETE + RANGE_LEN => {
            Some(AppCommand::AcceptAutocomplete(
                (x - BASE_ACCEPT_AUTOCOMPLETE) as usize,
            ))
        }
        x if x >= BASE_NAV_DEP_TARGET && x < BASE_NAV_DEP_TARGET + RANGE_LEN => {
            Some(AppCommand::NavigateDepTarget(
                (x - BASE_NAV_DEP_TARGET) as usize,
            ))
        }
        x if x >= BASE_NAV_DEP_CALLER && x < BASE_NAV_DEP_CALLER + RANGE_LEN => {
            Some(AppCommand::NavigateDepCaller(
                (x - BASE_NAV_DEP_CALLER) as usize,
            ))
        }
        other => from_id_ext2(other),
    }
}
