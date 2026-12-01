use super::command::DrawerKind;
use zbase_catalog::SearchHit;
use zbase_core::{CatalogNode, EnvTier, QueryOutput};
use zero_ui::{StatusTone, TextAreaState, TextInputState};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionState {
    Disconnected,
    Ready { label: String, env: EnvTier },
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RightDrawer {
    None,
    SpInspector,
    DependencyGraph,
    GitDiff,
}

impl RightDrawer {
    pub fn is_open(self) -> bool {
        !matches!(self, Self::None)
    }

    pub fn matches_kind(self, kind: DrawerKind) -> bool {
        matches!(
            (self, kind),
            (Self::SpInspector, DrawerKind::SpInspector)
                | (Self::DependencyGraph, DrawerKind::DependencyGraph)
                | (Self::GitDiff, DrawerKind::GitDiff)
        )
    }

    pub fn toggled(self, kind: DrawerKind) -> Self {
        if self.matches_kind(kind) {
            Self::None
        } else {
            match kind {
                DrawerKind::SpInspector => Self::SpInspector,
                DrawerKind::DependencyGraph => Self::DependencyGraph,
                DrawerKind::GitDiff => Self::GitDiff,
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveOverlay {
    None,
    QuickSearch,
}

pub struct QueryTabState {
    pub title: String,
    pub editor: TextAreaState,
    pub output: Option<QueryOutput>,
    pub scroll_row: usize,
    pub last_error: Option<String>,
}

impl QueryTabState {
    pub fn new(title: impl Into<String>, initial_sql: impl Into<String>) -> Self {
        let sql = initial_sql.into();
        let cursor = sql.len();
        let mut editor = TextAreaState::default();
        editor.value = sql;
        editor.cursor = cursor;
        Self {
            title: title.into(),
            editor,
            output: None,
            scroll_row: 0,
            last_error: None,
        }
    }
}

pub struct ExplorerItem {
    pub node: CatalogNode,
    pub depth: u16,
    pub expanded: bool,
}

#[derive(Default)]
pub struct QuickSearchState {
    pub input: TextInputState,
    pub hits: Vec<SearchHit>,
}

pub struct NoticeBanner {
    pub message: String,
    pub tone: StatusTone,
}
