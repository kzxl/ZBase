use super::codec_ext::{from_id_ext, to_id_ext};
use super::codec_v4::{from_id_v4, to_id_v4};
use super::tags::*;
use super::{AppCommand, ConnectField, DrawerKind};
use crate::app::connect_state::ConnectEnvFilter;
use crate::app::state::ExplorerKindFilter;
use crate::platform::config::Language;
use zbase_core::{DbKind, EnvTier};
use zbase_plan::PlanMetricAxis;
use zero_ui::ActionId;

impl AppCommand {
    pub const fn to_id(self) -> ActionId {
        match self {
            Self::RunQuery => TAG_RUN_QUERY,
            Self::NewTab => TAG_NEW_TAB,
            Self::FocusEditor => TAG_FOCUS_EDITOR,
            Self::ToggleQuickSearch => TAG_TOGGLE_QUICK_SEARCH,
            Self::FocusSearchInput => TAG_FOCUS_SEARCH_INPUT,
            Self::CloseOverlay => TAG_CLOSE_OVERLAY,
            Self::ToggleTheme => TAG_TOGGLE_THEME,
            Self::ToggleLanguage => TAG_TOGGLE_LANGUAGE,
            Self::ToggleDryRun => TAG_TOGGLE_DRY_RUN,
            Self::DismissNotice => TAG_DISMISS_NOTICE,
            Self::SidebarSplit => TAG_SIDEBAR_SPLIT,
            Self::DrawerSplit => TAG_DRAWER_SPLIT,
            Self::WindowDrag => TAG_WINDOW_DRAG,
            Self::WindowMinimize => TAG_WINDOW_MIN,
            Self::WindowMaximize => TAG_WINDOW_MAX,
            Self::WindowClose => TAG_WINDOW_CLOSE,
            Self::ResultScrollTrack => TAG_RESULT_SCROLL_TRACK,
            Self::ToggleRightDrawer(DrawerKind::SpInspector) => TAG_DRAWER_SP,
            Self::ToggleRightDrawer(DrawerKind::TableSchema) => TAG_DRAWER_SCHEMA,
            Self::ToggleRightDrawer(DrawerKind::DependencyGraph) => TAG_DRAWER_DEP,
            Self::ToggleRightDrawer(DrawerKind::GitDiff) => TAG_DRAWER_GIT,
            Self::OpenConnectModal => TAG_OPEN_CONNECT,
            Self::SubmitConnect => TAG_SUBMIT_CONNECT,
            Self::SelectConnectKind(DbKind::Mssql) => TAG_CONNECT_KIND_MSSQL,
            Self::SelectConnectKind(DbKind::Sqlite) => TAG_CONNECT_KIND_SQLITE,
            Self::SelectConnectKind(DbKind::Postgres) => TAG_CONNECT_KIND_PG,
            Self::SelectConnectKind(DbKind::Mysql) => TAG_CONNECT_KIND_MYSQL,
            Self::SelectConnectKind(DbKind::Mongo) => TAG_CONNECT_KIND_MONGO,
            Self::ToggleConnectKindPicker => TAG_TOGGLE_CONNECT_KIND_PICKER,
            Self::ToggleConnectWindowsAuth => TAG_CONNECT_WIN_AUTH,
            Self::ToggleConnectTrustCert => TAG_CONNECT_TRUST_CERT,
            Self::ToggleConnectReadOnly => TAG_CONNECT_READ_ONLY,
            Self::CycleConnectEnv => TAG_CONNECT_CYCLE_ENV,
            Self::FocusConnectField(ConnectField::Name) => TAG_CONNECT_FIELD_NAME,
            Self::FocusConnectField(ConnectField::Filter) => TAG_CONNECT_FIELD_FILTER,
            Self::FocusConnectField(ConnectField::Host) => TAG_CONNECT_FIELD_HOST,
            Self::FocusConnectField(ConnectField::Port) => TAG_CONNECT_FIELD_PORT,
            Self::FocusConnectField(ConnectField::Database) => TAG_CONNECT_FIELD_DB,
            Self::FocusConnectField(ConnectField::Username) => TAG_CONNECT_FIELD_USER,
            Self::FocusConnectField(ConnectField::Password) => TAG_CONNECT_FIELD_PASS,
            Self::FocusConnectField(ConnectField::Instance) => TAG_CONNECT_FIELD_INST,
            Self::InsertSpExecToTab => TAG_INSERT_SP_EXEC,
            Self::ShowMessagesTab => TAG_SHOW_MESSAGES_TAB,
            Self::ExportActiveCsv => TAG_EXPORT_ACTIVE_CSV,
            Self::GitPullToWorkspace => TAG_GIT_PULL_WORKSPACE,
            Self::EditorSplit => TAG_EDITOR_SPLIT,
            Self::FocusExplorerFilter => TAG_FOCUS_EXPLORER_FILTER,
            Self::ClearExplorerFilter => TAG_CLEAR_EXPLORER_FILTER,
            Self::ToggleDbPicker => TAG_TOGGLE_DB_PICKER,
            Self::ToggleConnectPasswordMask => TAG_CONNECT_PASS_MASK,
            Self::QuickSearchPrev => TAG_QS_PREV,
            Self::QuickSearchNext => TAG_QS_NEXT,
            Self::QuickSearchConfirm => TAG_QS_CONFIRM,
            Self::ConnectNextField => TAG_CONNECT_NEXT_FIELD,
            Self::ConnectPrevField => TAG_CONNECT_PREV_FIELD,
            Self::OpenSpSourceToTab => TAG_OPEN_SP_SOURCE,
            Self::ExportActiveJson => TAG_EXPORT_ACTIVE_JSON,
            Self::CopySelectedRow => TAG_COPY_SELECTED_ROW,
            Self::CopySchemaColumns => TAG_COPY_SCHEMA_COLUMNS,
            Self::GenerateSelectFromSchema => TAG_GEN_SELECT_SCHEMA,
            Self::ToggleHistoryModal => TAG_TOGGLE_HISTORY,
            Self::FocusHistoryInput => TAG_FOCUS_HISTORY_INPUT,
            Self::HistoryPrev => TAG_HISTORY_PREV,
            Self::HistoryNext => TAG_HISTORY_NEXT,
            Self::HistoryConfirm => TAG_HISTORY_CONFIRM,
            Self::ClearHistory => TAG_CLEAR_HISTORY,
            Self::TestConnect => TAG_TEST_CONNECT,
            Self::SaveConnectProfile => TAG_SAVE_CONNECT_PROFILE,
            Self::ToggleSettingsModal => TAG_TOGGLE_SETTINGS,
            Self::SelectLanguage(lang) => BASE_SELECT_LANGUAGE + (lang.to_index() as u64),
            Self::SetTheme(true) => TAG_THEME_DARK,
            Self::SetTheme(false) => TAG_THEME_LIGHT,
            Self::SetExplorerKindFilter(ExplorerKindFilter::All) => TAG_EXPLORER_FILTER_ALL,
            Self::SetExplorerKindFilter(ExplorerKindFilter::Tables) => TAG_EXPLORER_FILTER_TABLES,
            Self::SetExplorerKindFilter(ExplorerKindFilter::Views) => TAG_EXPLORER_FILTER_VIEWS,
            Self::SetExplorerKindFilter(ExplorerKindFilter::Procedures) => TAG_EXPLORER_FILTER_SPS,
            Self::SetExplorerKindFilter(ExplorerKindFilter::Functions) => TAG_EXPLORER_FILTER_FNS,
            Self::ExpandAllFolders => TAG_EXPLORER_EXPAND_ALL,
            Self::CollapseAllFolders => TAG_EXPLORER_COLLAPSE_ALL,
            Self::ExplorerScrollTrack => TAG_EXPLORER_SCROLL_TRACK,
            Self::ToggleQuickConnect => TAG_TOGGLE_QUICK_CONNECT,
            Self::FocusQuickConnectInput => TAG_FOCUS_QUICK_CONNECT_INPUT,
            Self::QuickConnectPrev => TAG_QC_PREV,
            Self::QuickConnectNext => TAG_QC_NEXT,
            Self::QuickConnectConfirm => TAG_QC_CONFIRM,
            Self::FocusQuickConnectPassword => TAG_FOCUS_QC_PASSWORD,
            Self::SubmitQuickConnectPassword => TAG_SUBMIT_QC_PASSWORD,
            Self::CancelQuickConnectPassword => TAG_CANCEL_QC_PASSWORD,
            Self::NewConnectProfile => TAG_NEW_CONNECT_PROFILE,
            Self::DuplicateConnectProfile => TAG_DUPLICATE_CONNECT_PROFILE,
            Self::SetConnectEnv(EnvTier::Dev) => TAG_SET_ENV_DEV,
            Self::SetConnectEnv(EnvTier::Staging) => TAG_SET_ENV_STAGING,
            Self::SetConnectEnv(EnvTier::Prod) => TAG_SET_ENV_PROD,
            Self::SetConnectEnvFilter(ConnectEnvFilter::All) => TAG_ENV_FILTER_ALL,
            Self::SetConnectEnvFilter(ConnectEnvFilter::Pinned) => TAG_ENV_FILTER_PINNED,
            Self::SetConnectEnvFilter(ConnectEnvFilter::Dev) => TAG_ENV_FILTER_DEV,
            Self::SetConnectEnvFilter(ConnectEnvFilter::Staging) => TAG_ENV_FILTER_STAGING,
            Self::SetConnectEnvFilter(ConnectEnvFilter::Prod) => TAG_ENV_FILTER_PROD,
            Self::CancelDeleteProfile => TAG_CANCEL_DELETE_PROFILE,
            Self::ToggleSaveOnConnect => TAG_TOGGLE_SAVE_ON_CONNECT,
            Self::ConnectListScrollTrack => TAG_CONNECT_LIST_SCROLL_TRACK,
            Self::CloseTab(idx) => BASE_CLOSE_TAB + (idx as u64),
            Self::SelectTab(idx) => BASE_SELECT_TAB + (idx as u64),
            Self::SelectTreeNode(idx) => BASE_SELECT_NODE + (idx as u64),
            Self::ToggleTreeFolder(idx) => BASE_TOGGLE_FOLDER + (idx as u64),
            Self::SelectSearchHit(idx) => BASE_SELECT_SEARCH_HIT + (idx as u64),
            Self::SelectResultSet(idx) => BASE_SELECT_RESULT_SET + (idx as u64),
            Self::SelectSavedProfile(idx) => BASE_SELECT_SAVED_PROFILE + (idx as u64),
            Self::SelectDatabase(idx) => BASE_SELECT_DATABASE + (idx as u64),
            Self::FocusSpParam(idx) => BASE_FOCUS_SP_PARAM + (idx as u64),
            Self::ToggleSpParamNull(idx) => BASE_TOGGLE_SP_PARAM_NULL + (idx as u64),
            Self::SelectDriftEntry(idx) => BASE_SELECT_DRIFT + (idx as u64),
            Self::SortResultCol(idx) => BASE_SORT_RESULT_COL + (idx as u64),
            Self::SelectResultRow(idx) => {
                let capped = if idx >= RANGE_LEN as usize {
                    (RANGE_LEN - 1) as usize
                } else {
                    idx
                };
                BASE_SELECT_RESULT_ROW + (capped as u64)
            }
            Self::SelectHistoryEntry(idx) => BASE_SELECT_HISTORY + (idx as u64),
            Self::DeleteSavedProfile(idx) => BASE_DELETE_PROFILE + (idx as u64),
            Self::QuickConnectSelect(idx) => BASE_QUICK_CONNECT_SELECT + (idx as u64),
            Self::TogglePinProfile(idx) => BASE_TOGGLE_PIN_PROFILE + (idx as u64),
            Self::ArmDeleteProfile(idx) => BASE_ARM_DELETE_PROFILE + (idx as u64),
            Self::CopySelectedCell => TAG_COPY_SELECTED_CELL,
            Self::CopySelectedRowWithHeaders => TAG_COPY_ROW_WITH_HEADERS,
            Self::ResultHScrollTrack => TAG_RESULT_HSCROLL_TRACK,
            Self::ResultHScrollLeft => TAG_RESULT_HSCROLL_LEFT,
            Self::ResultHScrollRight => TAG_RESULT_HSCROLL_RIGHT,
            Self::SelectResultCell(r, c) => {
                let rr = if r > 31 { 31 } else { r };
                let cc = if c > 31 { 31 } else { c };
                BASE_SELECT_RESULT_CELL + (rr as u64) * 32 + (cc as u64)
            }
            Self::ResizeResultCol(idx) => BASE_RESIZE_RESULT_COL + (idx as u64),
            Self::ToggleRememberPassword => TAG_TOGGLE_REMEMBER_PASSWORD,
            Self::ClearSavedPassword => TAG_CLEAR_SAVED_PASSWORD,
            Self::ToggleQuickConnectRemember => TAG_TOGGLE_QC_REMEMBER,
            Self::RefreshExplorer => TAG_REFRESH_EXPLORER,
            Self::ExplorerQuickSelect => TAG_EXPLORER_QUICK_SELECT,
            Self::ExplorerQuickCount => TAG_EXPLORER_QUICK_COUNT,
            Self::ExplorerQuickCopyName => TAG_EXPLORER_COPY_NAME,
            Self::ExplorerQuickOpenSource => TAG_EXPLORER_OPEN_SOURCE,
            Self::FocusGridFilter => TAG_FOCUS_GRID_FILTER,
            Self::ClearGridFilter => TAG_CLEAR_GRID_FILTER,
            Self::ToggleAutoReconnect => TAG_TOGGLE_AUTO_RECONNECT,
            Self::SaveWorkspaceNow => TAG_SAVE_WORKSPACE,
            Self::RunEstimatedPlan => TAG_RUN_EST_PLAN,
            Self::RunActualPlan => TAG_RUN_ACT_PLAN,
            Self::ShowPlanTab => TAG_SHOW_PLAN_TAB,
            Self::SetPlanMetricAxis(PlanMetricAxis::CostPct) => TAG_PLAN_AXIS_COST,
            Self::SetPlanMetricAxis(PlanMetricAxis::ExclusiveTimeMs) => TAG_PLAN_AXIS_TIME,
            Self::SetPlanMetricAxis(PlanMetricAxis::LogicalReads) => TAG_PLAN_AXIS_READS,
            Self::SetPlanMetricAxis(PlanMetricAxis::RowMismatch) => TAG_PLAN_AXIS_MISMATCH,
            Self::CopyMissingIndexDdl(i) => BASE_COPY_MISSING_INDEX + i as u64,
            other => match to_id_ext(other) {
                Some(id) => id,
                None => match to_id_v4(other) {
                    Some(id) => id,
                    None => 0,
                },
            },
        }
    }

    pub const fn from_id(id: ActionId) -> Option<Self> {
        match id {
            TAG_RUN_QUERY => Some(Self::RunQuery),
            TAG_NEW_TAB => Some(Self::NewTab),
            TAG_FOCUS_EDITOR => Some(Self::FocusEditor),
            TAG_TOGGLE_QUICK_SEARCH => Some(Self::ToggleQuickSearch),
            TAG_FOCUS_SEARCH_INPUT => Some(Self::FocusSearchInput),
            TAG_CLOSE_OVERLAY => Some(Self::CloseOverlay),
            TAG_TOGGLE_THEME => Some(Self::ToggleTheme),
            TAG_TOGGLE_LANGUAGE => Some(Self::ToggleLanguage),
            TAG_TOGGLE_DRY_RUN => Some(Self::ToggleDryRun),
            TAG_DISMISS_NOTICE => Some(Self::DismissNotice),
            TAG_SIDEBAR_SPLIT => Some(Self::SidebarSplit),
            TAG_DRAWER_SPLIT => Some(Self::DrawerSplit),
            TAG_WINDOW_DRAG => Some(Self::WindowDrag),
            TAG_WINDOW_MIN => Some(Self::WindowMinimize),
            TAG_WINDOW_MAX => Some(Self::WindowMaximize),
            TAG_WINDOW_CLOSE => Some(Self::WindowClose),
            TAG_RESULT_SCROLL_TRACK => Some(Self::ResultScrollTrack),
            TAG_DRAWER_SP => Some(Self::ToggleRightDrawer(DrawerKind::SpInspector)),
            TAG_DRAWER_SCHEMA => Some(Self::ToggleRightDrawer(DrawerKind::TableSchema)),
            TAG_DRAWER_DEP => Some(Self::ToggleRightDrawer(DrawerKind::DependencyGraph)),
            TAG_DRAWER_GIT => Some(Self::ToggleRightDrawer(DrawerKind::GitDiff)),
            TAG_OPEN_CONNECT => Some(Self::OpenConnectModal),
            TAG_SUBMIT_CONNECT => Some(Self::SubmitConnect),
            TAG_CONNECT_KIND_MSSQL => Some(Self::SelectConnectKind(DbKind::Mssql)),
            TAG_CONNECT_KIND_SQLITE => Some(Self::SelectConnectKind(DbKind::Sqlite)),
            TAG_CONNECT_KIND_PG => Some(Self::SelectConnectKind(DbKind::Postgres)),
            TAG_CONNECT_KIND_MYSQL => Some(Self::SelectConnectKind(DbKind::Mysql)),
            TAG_CONNECT_KIND_MONGO => Some(Self::SelectConnectKind(DbKind::Mongo)),
            TAG_TOGGLE_CONNECT_KIND_PICKER => Some(Self::ToggleConnectKindPicker),
            TAG_CONNECT_WIN_AUTH => Some(Self::ToggleConnectWindowsAuth),
            TAG_CONNECT_TRUST_CERT => Some(Self::ToggleConnectTrustCert),
            TAG_CONNECT_READ_ONLY => Some(Self::ToggleConnectReadOnly),
            TAG_CONNECT_CYCLE_ENV => Some(Self::CycleConnectEnv),
            TAG_CONNECT_FIELD_NAME => Some(Self::FocusConnectField(ConnectField::Name)),
            TAG_CONNECT_FIELD_FILTER => Some(Self::FocusConnectField(ConnectField::Filter)),
            TAG_CONNECT_FIELD_HOST => Some(Self::FocusConnectField(ConnectField::Host)),
            TAG_CONNECT_FIELD_PORT => Some(Self::FocusConnectField(ConnectField::Port)),
            TAG_CONNECT_FIELD_DB => Some(Self::FocusConnectField(ConnectField::Database)),
            TAG_CONNECT_FIELD_USER => Some(Self::FocusConnectField(ConnectField::Username)),
            TAG_CONNECT_FIELD_PASS => Some(Self::FocusConnectField(ConnectField::Password)),
            TAG_CONNECT_FIELD_INST => Some(Self::FocusConnectField(ConnectField::Instance)),
            TAG_INSERT_SP_EXEC => Some(Self::InsertSpExecToTab),
            TAG_SHOW_MESSAGES_TAB => Some(Self::ShowMessagesTab),
            TAG_EXPORT_ACTIVE_CSV => Some(Self::ExportActiveCsv),
            TAG_GIT_PULL_WORKSPACE => Some(Self::GitPullToWorkspace),
            TAG_EDITOR_SPLIT => Some(Self::EditorSplit),
            TAG_FOCUS_EXPLORER_FILTER => Some(Self::FocusExplorerFilter),
            TAG_CLEAR_EXPLORER_FILTER => Some(Self::ClearExplorerFilter),
            TAG_TOGGLE_DB_PICKER => Some(Self::ToggleDbPicker),
            TAG_CONNECT_PASS_MASK => Some(Self::ToggleConnectPasswordMask),
            TAG_QS_PREV => Some(Self::QuickSearchPrev),
            TAG_QS_NEXT => Some(Self::QuickSearchNext),
            TAG_QS_CONFIRM => Some(Self::QuickSearchConfirm),
            TAG_CONNECT_NEXT_FIELD => Some(Self::ConnectNextField),
            TAG_CONNECT_PREV_FIELD => Some(Self::ConnectPrevField),
            TAG_OPEN_SP_SOURCE => Some(Self::OpenSpSourceToTab),
            TAG_EXPORT_ACTIVE_JSON => Some(Self::ExportActiveJson),
            TAG_COPY_SELECTED_ROW => Some(Self::CopySelectedRow),
            TAG_COPY_SCHEMA_COLUMNS => Some(Self::CopySchemaColumns),
            TAG_GEN_SELECT_SCHEMA => Some(Self::GenerateSelectFromSchema),
            TAG_TOGGLE_HISTORY => Some(Self::ToggleHistoryModal),
            TAG_FOCUS_HISTORY_INPUT => Some(Self::FocusHistoryInput),
            TAG_HISTORY_PREV => Some(Self::HistoryPrev),
            TAG_HISTORY_NEXT => Some(Self::HistoryNext),
            TAG_HISTORY_CONFIRM => Some(Self::HistoryConfirm),
            TAG_CLEAR_HISTORY => Some(Self::ClearHistory),
            TAG_TEST_CONNECT => Some(Self::TestConnect),
            TAG_SAVE_CONNECT_PROFILE => Some(Self::SaveConnectProfile),
            TAG_TOGGLE_SETTINGS => Some(Self::ToggleSettingsModal),
            TAG_THEME_DARK => Some(Self::SetTheme(true)),
            TAG_THEME_LIGHT => Some(Self::SetTheme(false)),
            TAG_EXPLORER_FILTER_ALL => Some(Self::SetExplorerKindFilter(ExplorerKindFilter::All)),
            TAG_EXPLORER_FILTER_TABLES => {
                Some(Self::SetExplorerKindFilter(ExplorerKindFilter::Tables))
            }
            TAG_EXPLORER_FILTER_VIEWS => {
                Some(Self::SetExplorerKindFilter(ExplorerKindFilter::Views))
            }
            TAG_EXPLORER_FILTER_SPS => {
                Some(Self::SetExplorerKindFilter(ExplorerKindFilter::Procedures))
            }
            TAG_EXPLORER_FILTER_FNS => {
                Some(Self::SetExplorerKindFilter(ExplorerKindFilter::Functions))
            }
            TAG_EXPLORER_EXPAND_ALL => Some(Self::ExpandAllFolders),
            TAG_EXPLORER_COLLAPSE_ALL => Some(Self::CollapseAllFolders),
            TAG_EXPLORER_SCROLL_TRACK => Some(Self::ExplorerScrollTrack),
            TAG_TOGGLE_QUICK_CONNECT => Some(Self::ToggleQuickConnect),
            TAG_FOCUS_QUICK_CONNECT_INPUT => Some(Self::FocusQuickConnectInput),
            TAG_QC_PREV => Some(Self::QuickConnectPrev),
            TAG_QC_NEXT => Some(Self::QuickConnectNext),
            TAG_QC_CONFIRM => Some(Self::QuickConnectConfirm),
            TAG_FOCUS_QC_PASSWORD => Some(Self::FocusQuickConnectPassword),
            TAG_SUBMIT_QC_PASSWORD => Some(Self::SubmitQuickConnectPassword),
            TAG_CANCEL_QC_PASSWORD => Some(Self::CancelQuickConnectPassword),
            TAG_NEW_CONNECT_PROFILE => Some(Self::NewConnectProfile),
            TAG_DUPLICATE_CONNECT_PROFILE => Some(Self::DuplicateConnectProfile),
            TAG_SET_ENV_DEV => Some(Self::SetConnectEnv(EnvTier::Dev)),
            TAG_SET_ENV_STAGING => Some(Self::SetConnectEnv(EnvTier::Staging)),
            TAG_SET_ENV_PROD => Some(Self::SetConnectEnv(EnvTier::Prod)),
            TAG_ENV_FILTER_ALL => Some(Self::SetConnectEnvFilter(ConnectEnvFilter::All)),
            TAG_ENV_FILTER_PINNED => Some(Self::SetConnectEnvFilter(ConnectEnvFilter::Pinned)),
            TAG_ENV_FILTER_DEV => Some(Self::SetConnectEnvFilter(ConnectEnvFilter::Dev)),
            TAG_ENV_FILTER_STAGING => Some(Self::SetConnectEnvFilter(ConnectEnvFilter::Staging)),
            TAG_ENV_FILTER_PROD => Some(Self::SetConnectEnvFilter(ConnectEnvFilter::Prod)),
            TAG_CANCEL_DELETE_PROFILE => Some(Self::CancelDeleteProfile),
            TAG_TOGGLE_SAVE_ON_CONNECT => Some(Self::ToggleSaveOnConnect),
            TAG_CONNECT_LIST_SCROLL_TRACK => Some(Self::ConnectListScrollTrack),
            x if x >= BASE_CLOSE_TAB && x < BASE_CLOSE_TAB + RANGE_LEN => {
                Some(Self::CloseTab((x - BASE_CLOSE_TAB) as usize))
            }
            x if x >= BASE_SELECT_TAB && x < BASE_SELECT_TAB + RANGE_LEN => {
                Some(Self::SelectTab((x - BASE_SELECT_TAB) as usize))
            }
            x if x >= BASE_SELECT_NODE && x < BASE_SELECT_NODE + RANGE_LEN => {
                Some(Self::SelectTreeNode((x - BASE_SELECT_NODE) as usize))
            }
            x if x >= BASE_TOGGLE_FOLDER && x < BASE_TOGGLE_FOLDER + RANGE_LEN => {
                Some(Self::ToggleTreeFolder((x - BASE_TOGGLE_FOLDER) as usize))
            }
            x if x >= BASE_SELECT_SEARCH_HIT && x < BASE_SELECT_SEARCH_HIT + RANGE_LEN => {
                Some(Self::SelectSearchHit((x - BASE_SELECT_SEARCH_HIT) as usize))
            }
            x if x >= BASE_SELECT_RESULT_SET && x < BASE_SELECT_RESULT_SET + RANGE_LEN => {
                Some(Self::SelectResultSet((x - BASE_SELECT_RESULT_SET) as usize))
            }
            x if x >= BASE_SELECT_SAVED_PROFILE && x < BASE_SELECT_SAVED_PROFILE + RANGE_LEN => {
                Some(Self::SelectSavedProfile((x - BASE_SELECT_SAVED_PROFILE) as usize))
            }
            x if x >= BASE_SELECT_DATABASE && x < BASE_SELECT_DATABASE + RANGE_LEN => {
                Some(Self::SelectDatabase((x - BASE_SELECT_DATABASE) as usize))
            }
            x if x >= BASE_FOCUS_SP_PARAM && x < BASE_FOCUS_SP_PARAM + RANGE_LEN => {
                Some(Self::FocusSpParam((x - BASE_FOCUS_SP_PARAM) as usize))
            }
            x if x >= BASE_TOGGLE_SP_PARAM_NULL && x < BASE_TOGGLE_SP_PARAM_NULL + RANGE_LEN => {
                Some(Self::ToggleSpParamNull((x - BASE_TOGGLE_SP_PARAM_NULL) as usize))
            }
            x if x >= BASE_SELECT_DRIFT && x < BASE_SELECT_DRIFT + RANGE_LEN => {
                Some(Self::SelectDriftEntry((x - BASE_SELECT_DRIFT) as usize))
            }
            x if x >= BASE_SORT_RESULT_COL && x < BASE_SORT_RESULT_COL + RANGE_LEN => {
                Some(Self::SortResultCol((x - BASE_SORT_RESULT_COL) as usize))
            }
            x if x >= BASE_SELECT_RESULT_ROW && x < BASE_SELECT_RESULT_ROW + RANGE_LEN => {
                Some(Self::SelectResultRow((x - BASE_SELECT_RESULT_ROW) as usize))
            }
            x if x >= BASE_SELECT_HISTORY && x < BASE_SELECT_HISTORY + RANGE_LEN => {
                Some(Self::SelectHistoryEntry((x - BASE_SELECT_HISTORY) as usize))
            }
            x if x >= BASE_DELETE_PROFILE && x < BASE_DELETE_PROFILE + RANGE_LEN => {
                Some(Self::DeleteSavedProfile((x - BASE_DELETE_PROFILE) as usize))
            }
            x if x >= BASE_SELECT_LANGUAGE && x < BASE_SELECT_LANGUAGE + RANGE_LEN => {
                match Language::from_index((x - BASE_SELECT_LANGUAGE) as usize) {
                    Some(lang) => Some(Self::SelectLanguage(lang)),
                    None => None,
                }
            }
            x if x >= BASE_QUICK_CONNECT_SELECT && x < BASE_QUICK_CONNECT_SELECT + RANGE_LEN => {
                Some(Self::QuickConnectSelect((x - BASE_QUICK_CONNECT_SELECT) as usize))
            }
            x if x >= BASE_TOGGLE_PIN_PROFILE && x < BASE_TOGGLE_PIN_PROFILE + RANGE_LEN => {
                Some(Self::TogglePinProfile((x - BASE_TOGGLE_PIN_PROFILE) as usize))
            }
            x if x >= BASE_ARM_DELETE_PROFILE && x < BASE_ARM_DELETE_PROFILE + RANGE_LEN => {
                Some(Self::ArmDeleteProfile((x - BASE_ARM_DELETE_PROFILE) as usize))
            }
            TAG_COPY_SELECTED_CELL => Some(Self::CopySelectedCell),
            TAG_COPY_ROW_WITH_HEADERS => Some(Self::CopySelectedRowWithHeaders),
            TAG_RESULT_HSCROLL_TRACK => Some(Self::ResultHScrollTrack),
            TAG_RESULT_HSCROLL_LEFT => Some(Self::ResultHScrollLeft),
            TAG_RESULT_HSCROLL_RIGHT => Some(Self::ResultHScrollRight),
            x if x >= BASE_SELECT_RESULT_CELL && x < BASE_SELECT_RESULT_CELL + CELL_RANGE_LEN => {
                let off = (x - BASE_SELECT_RESULT_CELL) as usize;
                Some(Self::SelectResultCell(off / 32, off % 32))
            }
            x if x >= BASE_RESIZE_RESULT_COL && x < BASE_RESIZE_RESULT_COL + RANGE_LEN => {
                Some(Self::ResizeResultCol((x - BASE_RESIZE_RESULT_COL) as usize))
            }
            TAG_TOGGLE_REMEMBER_PASSWORD => Some(Self::ToggleRememberPassword),
            TAG_CLEAR_SAVED_PASSWORD => Some(Self::ClearSavedPassword),
            TAG_TOGGLE_QC_REMEMBER => Some(Self::ToggleQuickConnectRemember),
            TAG_REFRESH_EXPLORER => Some(Self::RefreshExplorer),
            TAG_EXPLORER_QUICK_SELECT => Some(Self::ExplorerQuickSelect),
            TAG_EXPLORER_QUICK_COUNT => Some(Self::ExplorerQuickCount),
            TAG_EXPLORER_COPY_NAME => Some(Self::ExplorerQuickCopyName),
            TAG_EXPLORER_OPEN_SOURCE => Some(Self::ExplorerQuickOpenSource),
            TAG_FOCUS_GRID_FILTER => Some(Self::FocusGridFilter),
            TAG_CLEAR_GRID_FILTER => Some(Self::ClearGridFilter),
            TAG_TOGGLE_AUTO_RECONNECT => Some(Self::ToggleAutoReconnect),
            TAG_SAVE_WORKSPACE => Some(Self::SaveWorkspaceNow),
            TAG_RUN_EST_PLAN => Some(Self::RunEstimatedPlan),
            TAG_RUN_ACT_PLAN => Some(Self::RunActualPlan),
            TAG_SHOW_PLAN_TAB => Some(Self::ShowPlanTab),
            TAG_PLAN_AXIS_COST => Some(Self::SetPlanMetricAxis(PlanMetricAxis::CostPct)),
            TAG_PLAN_AXIS_TIME => Some(Self::SetPlanMetricAxis(PlanMetricAxis::ExclusiveTimeMs)),
            TAG_PLAN_AXIS_READS => Some(Self::SetPlanMetricAxis(PlanMetricAxis::LogicalReads)),
            TAG_PLAN_AXIS_MISMATCH => Some(Self::SetPlanMetricAxis(PlanMetricAxis::RowMismatch)),
            x if x >= BASE_COPY_MISSING_INDEX && x < BASE_COPY_MISSING_INDEX + RANGE_LEN => {
                Some(Self::CopyMissingIndexDdl((x - BASE_COPY_MISSING_INDEX) as usize))
            }
            other => match from_id_ext(other) {
                Some(cmd) => Some(cmd),
                None => from_id_v4(other),
            },
        }
    }
}
