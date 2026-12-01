use zero_ui::ActionId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawerKind {
    SpInspector,
    DependencyGraph,
    GitDiff,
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

const BASE_CLOSE_TAB: u64 = 1_000;
const BASE_SELECT_TAB: u64 = 2_000;
const BASE_SELECT_NODE: u64 = 3_000;
const BASE_TOGGLE_FOLDER: u64 = 4_000;
const BASE_SELECT_SEARCH_HIT: u64 = 5_000;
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
            Self::ToggleRightDrawer(DrawerKind::DependencyGraph) => TAG_DRAWER_DEP,
            Self::ToggleRightDrawer(DrawerKind::GitDiff) => TAG_DRAWER_GIT,
            Self::CloseTab(idx) => BASE_CLOSE_TAB + (idx as u64),
            Self::SelectTab(idx) => BASE_SELECT_TAB + (idx as u64),
            Self::SelectTreeNode(idx) => BASE_SELECT_NODE + (idx as u64),
            Self::ToggleTreeFolder(idx) => BASE_TOGGLE_FOLDER + (idx as u64),
            Self::SelectSearchHit(idx) => BASE_SELECT_SEARCH_HIT + (idx as u64),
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
            TAG_DRAWER_DEP => Some(Self::ToggleRightDrawer(DrawerKind::DependencyGraph)),
            TAG_DRAWER_GIT => Some(Self::ToggleRightDrawer(DrawerKind::GitDiff)),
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
            _ => None,
        }
    }
}
