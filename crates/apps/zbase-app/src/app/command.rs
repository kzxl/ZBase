use super::state::ExplorerKindFilter;
use crate::platform::config::Language;
use zbase_core::DbKind;
use zero_ui::ActionId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawerKind {
    SpInspector,
    TableSchema,
    DependencyGraph,
    GitDiff,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectField {
    Host,
    Port,
    Database,
    Username,
    Password,
    Instance,
}

/// Single bijective command enum mapping every UI interaction and hotkey (`A1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppCommand {
    RunQuery,
    NewTab,
    CloseTab(usize),
    SelectTab(usize),
    FocusEditor,
    SelectTreeNode(usize),
    ToggleTreeFolder(usize),
    ToggleRightDrawer(DrawerKind),
    ToggleQuickSearch,
    FocusSearchInput,
    SelectSearchHit(usize),
    OpenConnectModal,
    SubmitConnect,
    SelectConnectKind(DbKind),
    ToggleConnectWindowsAuth,
    ToggleConnectTrustCert,
    ToggleConnectReadOnly,
    CycleConnectEnv,
    FocusConnectField(ConnectField),
    InsertSpExecToTab,
    SelectResultSet(usize),
    ShowMessagesTab,
    ExportActiveCsv,
    SelectSavedProfile(usize),
    GitPullToWorkspace,
    CloseOverlay,
    ToggleTheme,
    ToggleLanguage,
    ToggleDryRun,
    DismissNotice,
    SidebarSplit,
    DrawerSplit,
    WindowDrag,
    WindowMinimize,
    WindowMaximize,
    WindowClose,
    ResultScrollTrack,
    EditorSplit,
    FocusExplorerFilter,
    ClearExplorerFilter,
    ToggleDbPicker,
    ToggleConnectPasswordMask,
    QuickSearchPrev,
    QuickSearchNext,
    QuickSearchConfirm,
    ConnectNextField,
    ConnectPrevField,
    SelectDatabase(usize),
    OpenSpSourceToTab,
    FocusSpParam(usize),
    ToggleSpParamNull(usize),
    SelectDriftEntry(usize),
    ExportActiveJson,
    CopySelectedRow,
    SortResultCol(usize),
    SelectResultRow(usize),
    CopySchemaColumns,
    GenerateSelectFromSchema,
    ToggleHistoryModal,
    FocusHistoryInput,
    HistoryPrev,
    HistoryNext,
    HistoryConfirm,
    ClearHistory,
    TestConnect,
    SaveConnectProfile,
    SelectHistoryEntry(usize),
    DeleteSavedProfile(usize),
    ToggleSettingsModal,
    SelectLanguage(Language),
    SetTheme(bool),
    SetExplorerKindFilter(ExplorerKindFilter),
    ExpandAllFolders,
    CollapseAllFolders,
    ExplorerScrollTrack,
}

const TAG_RUN_QUERY: u64 = 1;
const TAG_NEW_TAB: u64 = 2;
const TAG_FOCUS_EDITOR: u64 = 3;
const TAG_TOGGLE_QUICK_SEARCH: u64 = 4;
const TAG_FOCUS_SEARCH_INPUT: u64 = 5;
const TAG_CLOSE_OVERLAY: u64 = 6;
const TAG_TOGGLE_THEME: u64 = 7;
const TAG_TOGGLE_LANGUAGE: u64 = 8;
const TAG_TOGGLE_DRY_RUN: u64 = 9;
const TAG_DISMISS_NOTICE: u64 = 10;
const TAG_SIDEBAR_SPLIT: u64 = 11;
const TAG_DRAWER_SPLIT: u64 = 12;
const TAG_WINDOW_DRAG: u64 = 13;
const TAG_WINDOW_MIN: u64 = 14;
const TAG_WINDOW_MAX: u64 = 15;
const TAG_WINDOW_CLOSE: u64 = 16;
const TAG_RESULT_SCROLL_TRACK: u64 = 17;
const TAG_DRAWER_SP: u64 = 18;
const TAG_DRAWER_DEP: u64 = 19;
const TAG_DRAWER_GIT: u64 = 20;
const TAG_OPEN_CONNECT: u64 = 21;
const TAG_SUBMIT_CONNECT: u64 = 22;
const TAG_CONNECT_KIND_MSSQL: u64 = 23;
const TAG_CONNECT_KIND_SQLITE: u64 = 24;
const TAG_CONNECT_KIND_PG: u64 = 25;
const TAG_CONNECT_KIND_MYSQL: u64 = 26;
const TAG_CONNECT_WIN_AUTH: u64 = 27;
const TAG_CONNECT_TRUST_CERT: u64 = 28;
const TAG_CONNECT_READ_ONLY: u64 = 29;
const TAG_CONNECT_CYCLE_ENV: u64 = 30;
const TAG_CONNECT_FIELD_HOST: u64 = 31;
const TAG_CONNECT_FIELD_PORT: u64 = 32;
const TAG_CONNECT_FIELD_DB: u64 = 33;
const TAG_CONNECT_FIELD_USER: u64 = 34;
const TAG_CONNECT_FIELD_PASS: u64 = 35;
const TAG_CONNECT_FIELD_INST: u64 = 36;
const TAG_INSERT_SP_EXEC: u64 = 37;
const TAG_SHOW_MESSAGES_TAB: u64 = 38;
const TAG_EXPORT_ACTIVE_CSV: u64 = 39;
const TAG_GIT_PULL_WORKSPACE: u64 = 40;
const TAG_EDITOR_SPLIT: u64 = 41;
const TAG_FOCUS_EXPLORER_FILTER: u64 = 42;
const TAG_CLEAR_EXPLORER_FILTER: u64 = 43;
const TAG_TOGGLE_DB_PICKER: u64 = 44;
const TAG_CONNECT_PASS_MASK: u64 = 45;
const TAG_QS_PREV: u64 = 46;
const TAG_QS_NEXT: u64 = 47;
const TAG_QS_CONFIRM: u64 = 48;
const TAG_CONNECT_NEXT_FIELD: u64 = 49;
const TAG_CONNECT_PREV_FIELD: u64 = 50;
const TAG_OPEN_SP_SOURCE: u64 = 51;
const TAG_EXPORT_ACTIVE_JSON: u64 = 52;
const TAG_COPY_SELECTED_ROW: u64 = 53;
const TAG_DRAWER_SCHEMA: u64 = 54;
const TAG_COPY_SCHEMA_COLUMNS: u64 = 55;
const TAG_GEN_SELECT_SCHEMA: u64 = 56;
const TAG_TOGGLE_HISTORY: u64 = 57;
const TAG_FOCUS_HISTORY_INPUT: u64 = 58;
const TAG_HISTORY_PREV: u64 = 59;
const TAG_HISTORY_NEXT: u64 = 60;
const TAG_HISTORY_CONFIRM: u64 = 61;
const TAG_CLEAR_HISTORY: u64 = 62;
const TAG_TEST_CONNECT: u64 = 63;
const TAG_SAVE_CONNECT_PROFILE: u64 = 64;
const TAG_TOGGLE_SETTINGS: u64 = 65;
const TAG_THEME_DARK: u64 = 68;
const TAG_THEME_LIGHT: u64 = 69;
const TAG_EXPLORER_FILTER_ALL: u64 = 70;
const TAG_EXPLORER_FILTER_TABLES: u64 = 71;
const TAG_EXPLORER_FILTER_VIEWS: u64 = 72;
const TAG_EXPLORER_FILTER_SPS: u64 = 73;
const TAG_EXPLORER_FILTER_FNS: u64 = 74;
const TAG_EXPLORER_EXPAND_ALL: u64 = 75;
const TAG_EXPLORER_COLLAPSE_ALL: u64 = 76;
const TAG_EXPLORER_SCROLL_TRACK: u64 = 77;

const BASE_CLOSE_TAB: u64 = 1_000;
const BASE_SELECT_TAB: u64 = 2_000;
const BASE_SELECT_NODE: u64 = 3_000;
const BASE_TOGGLE_FOLDER: u64 = 4_000;
const BASE_SELECT_SEARCH_HIT: u64 = 5_000;
const BASE_SELECT_RESULT_SET: u64 = 6_000;
const BASE_SELECT_SAVED_PROFILE: u64 = 7_000;
const BASE_SELECT_DATABASE: u64 = 8_000;
const BASE_FOCUS_SP_PARAM: u64 = 9_000;
const BASE_TOGGLE_SP_PARAM_NULL: u64 = 10_000;
const BASE_SELECT_DRIFT: u64 = 11_000;
const BASE_SORT_RESULT_COL: u64 = 12_000;
const BASE_SELECT_RESULT_ROW: u64 = 13_000;
const BASE_SELECT_HISTORY: u64 = 14_000;
const BASE_DELETE_PROFILE: u64 = 15_000;
const BASE_SELECT_LANGUAGE: u64 = 16_000;
const RANGE_LEN: u64 = 1_000;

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
            Self::ToggleConnectWindowsAuth => TAG_CONNECT_WIN_AUTH,
            Self::ToggleConnectTrustCert => TAG_CONNECT_TRUST_CERT,
            Self::ToggleConnectReadOnly => TAG_CONNECT_READ_ONLY,
            Self::CycleConnectEnv => TAG_CONNECT_CYCLE_ENV,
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
            Self::SelectResultRow(idx) => BASE_SELECT_RESULT_ROW + (idx as u64),
            Self::SelectHistoryEntry(idx) => BASE_SELECT_HISTORY + (idx as u64),
            Self::DeleteSavedProfile(idx) => BASE_DELETE_PROFILE + (idx as u64),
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
            TAG_CONNECT_WIN_AUTH => Some(Self::ToggleConnectWindowsAuth),
            TAG_CONNECT_TRUST_CERT => Some(Self::ToggleConnectTrustCert),
            TAG_CONNECT_READ_ONLY => Some(Self::ToggleConnectReadOnly),
            TAG_CONNECT_CYCLE_ENV => Some(Self::CycleConnectEnv),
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
            _ => None,
        }
    }
}
