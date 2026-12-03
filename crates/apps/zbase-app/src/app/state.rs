use super::command::DrawerKind;
pub use super::connect_state::{ConnectFormState, QuickConnectState};
use std::time::Instant;
use zbase_catalog::{HistoryEntry, SearchHit};
use zbase_core::{
    compute_quick_column_stats, CatalogNode, CatalogNodeKind, ColumnType, EnvTier,
    GridQuickStats, QueryOutput, ResultSet, StagedCellEdit, StagedRowDelete,
};
use zbase_plan::{ExecutionPlanReport, PlanMetricAxis};
use zero_ui::{SortDirection, StatusTone, TextAreaState, TextInputState};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionState {
    Disconnected,
    Connecting { label: String },
    Ready { label: String, env: EnvTier },
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RightDrawer {
    None,
    SpInspector,
    TableSchema,
    DependencyGraph,
    GitDiff,
    DbaMonitor,
}

impl RightDrawer {
    pub fn is_open(self) -> bool {
        !matches!(self, Self::None)
    }

    pub fn matches_kind(self, kind: DrawerKind) -> bool {
        matches!(
            (self, kind),
            (Self::SpInspector, DrawerKind::SpInspector)
                | (Self::TableSchema, DrawerKind::TableSchema)
                | (Self::DependencyGraph, DrawerKind::DependencyGraph)
                | (Self::GitDiff, DrawerKind::GitDiff)
                | (Self::DbaMonitor, DrawerKind::DbaMonitor)
        )
    }

    pub fn toggled(self, kind: DrawerKind) -> Self {
        if self.matches_kind(kind) {
            Self::None
        } else {
            match kind {
                DrawerKind::SpInspector => Self::SpInspector,
                DrawerKind::TableSchema => Self::TableSchema,
                DrawerKind::DependencyGraph => Self::DependencyGraph,
                DrawerKind::GitDiff => Self::GitDiff,
                DrawerKind::DbaMonitor => Self::DbaMonitor,
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveOverlay {
    None,
    QuickSearch,
    QuickConnect,
    HistoryModal,
    ConnectModal,
    SettingsModal,
    SnippetsModal,
    CellInspector,
    CommandPalette,
    RenameTab,
    SqlFileModal,
    SchemaDiffModal,
    ImportDataModal,
    GridEditModal,
    ErDiagramModal,
    SafetyConfirmModal,
    BenchmarkModal,
    CodegenModal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultTabView {
    ResultSet(usize),
    Messages,
    ExecutionPlan,
    Profiler,
    ResultDiff,
}

/// 4-State algebraic query execution lifecycle (`R_UX_MATRIX` / `A3`).
#[derive(Debug, Clone)]
pub enum QueryExecState {
    Idle,
    Executing,
    Ready(QueryOutput),
    Error(String),
}

pub struct QueryTabState {
    pub title: String,
    pub editor: TextAreaState,
    pub exec_state: QueryExecState,
    pub result_view: ResultTabView,
    pub scroll_row: usize,
    pub scroll_col: usize,
    pub sort_col: Option<(usize, SortDirection)>,
    pub sorted_indices: Option<Vec<u32>>,
    pub grid_filter: TextInputState,
    pub filtered_indices: Option<Vec<u32>>,
    pub filter_dirty_at: Option<Instant>,
    pub selected_row: Option<usize>,
    pub selected_cell: Option<(usize, usize)>,
    pub cached_quick_stats: Option<(usize, Option<GridQuickStats>)>,
    pub col_widths: Vec<f32>,
    pub last_executed_sql: String,
    pub execution_plan: Option<ExecutionPlanReport>,
    pub plan_axis: PlanMetricAxis,
    pub bound_profile_id: Option<String>,
    pub bound_database: Option<String>,
    pub staged_edits: Vec<StagedCellEdit>,
    pub staged_deletes: Vec<StagedRowDelete>,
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
            exec_state: QueryExecState::Idle,
            result_view: ResultTabView::ResultSet(0),
            scroll_row: 0,
            scroll_col: 0,
            sort_col: None,
            sorted_indices: None,
            grid_filter: TextInputState::default(),
            filtered_indices: None,
            filter_dirty_at: None,
            selected_row: None,
            selected_cell: None,
            cached_quick_stats: None,
            col_widths: Vec::new(),
            last_executed_sql: String::new(),
            execution_plan: None,
            plan_axis: PlanMetricAxis::default(),
            bound_profile_id: None,
            bound_database: None,
            staged_edits: Vec::new(),
            staged_deletes: Vec::new(),
        }
    }

    pub fn reset_result_view_state(&mut self) {
        self.scroll_row = 0;
        self.scroll_col = 0;
        self.sort_col = None;
        self.sorted_indices = None;
        self.grid_filter.clear();
        self.filtered_indices = None;
        self.filter_dirty_at = None;
        self.selected_row = None;
        self.selected_cell = None;
        self.cached_quick_stats = None;
        self.col_widths = self
            .active_result_set()
            .map(compute_default_col_widths)
            .unwrap_or_default();
    }

    pub fn ensure_col_widths(&mut self) {
        let Some(rs) = self.active_result_set() else {
            return;
        };
        if self.col_widths.len() != rs.column_count() {
            self.col_widths = compute_default_col_widths(rs);
        }
    }

    pub fn toggle_sort_col(&mut self, col_idx: usize) {
        let next = match self.sort_col {
            Some((c, SortDirection::Asc)) if c == col_idx => Some((col_idx, SortDirection::Desc)),
            Some((c, SortDirection::Desc)) if c == col_idx => None,
            _ => Some((col_idx, SortDirection::Asc)),
        };
        self.sort_col = next;
        self.sorted_indices = next.and_then(|(c, dir)| {
            self.active_result_set()
                .map(|rs| rs.sorted_row_indices(c, dir == SortDirection::Asc))
        });
        self.rebuild_grid_view_indices();
    }

    pub fn effective_row_indices(&self) -> Option<&[u32]> {
        self.filtered_indices
            .as_deref()
            .or(self.sorted_indices.as_deref())
    }

    pub fn effective_row_count(&self) -> usize {
        if let Some(ref f) = self.filtered_indices {
            f.len()
        } else {
            self.active_result_set().map(|r| r.row_count()).unwrap_or(0)
        }
    }

    pub fn refresh_selected_cell_stats(&mut self) {
        let Some((_, col_idx)) = self.selected_cell else {
            self.cached_quick_stats = None;
            return;
        };
        let stats = self
            .active_result_set()
            .and_then(|rs| compute_quick_column_stats(rs, col_idx, self.effective_row_indices()));
        self.cached_quick_stats = Some((col_idx, stats));
    }

    pub fn rebuild_grid_view_indices(&mut self) {
        self.scroll_row = 0;
        self.filter_dirty_at = None;
        let needle = self.grid_filter.value.trim().to_ascii_lowercase();
        if needle.is_empty() {
            self.filtered_indices = None;
            self.refresh_selected_cell_stats();
            return;
        }
        let matched: Option<Vec<u32>> = self.active_result_set().map(|rs| {
            if let Some(ref sorted) = self.sorted_indices {
                sorted
                    .iter()
                    .copied()
                    .filter(|&r| rs.row_matches_ascii_ci(r as usize, &needle))
                    .collect()
            } else {
                (0..rs.row_count())
                    .filter(|&r| rs.row_matches_ascii_ci(r, &needle))
                    .map(|r| r as u32)
                    .collect()
            }
        });
        self.filtered_indices = matched;
        self.refresh_selected_cell_stats();
    }

    pub fn output(&self) -> Option<&QueryOutput> {
        match &self.exec_state {
            QueryExecState::Ready(out) => Some(out),
            _ => None,
        }
    }

    pub fn active_result_set(&self) -> Option<&ResultSet> {
        let out = self.output()?;
        match self.result_view {
            ResultTabView::ResultSet(idx) => out.result_sets.get(idx).or_else(|| out.result_sets.first()),
            ResultTabView::Messages
            | ResultTabView::ExecutionPlan
            | ResultTabView::Profiler
            | ResultTabView::ResultDiff => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExplorerKindFilter {
    #[default]
    All,
    Tables,
    Views,
    Procedures,
    Functions,
}

impl ExplorerKindFilter {
    pub fn matches_kind(self, kind: CatalogNodeKind) -> bool {
        match self {
            Self::All => true,
            Self::Tables => matches!(kind, CatalogNodeKind::Table),
            Self::Views => matches!(kind, CatalogNodeKind::View),
            Self::Procedures => matches!(kind, CatalogNodeKind::Procedure),
            Self::Functions => matches!(kind, CatalogNodeKind::Function | CatalogNodeKind::Trigger),
        }
    }
}

pub struct ExplorerItem {
    pub node: CatalogNode,
    pub depth: u16,
    pub expanded: bool,
    pub child_count: usize,
    pub matched_count: usize,
}

pub fn compute_explorer_visible_rows(window_h: f32) -> usize {
    let chrome = 34.0 + 38.0 + 26.0 + 154.0;
    ((window_h - chrome) / 26.0)
        .floor()
        .clamp(5.0, 48.0) as usize
}

#[derive(Default)]
pub struct QuickSearchState {
    pub input: TextInputState,
    pub hits: Vec<SearchHit>,
    pub selected: usize,
}

#[derive(Default)]
pub struct HistoryModalState {
    pub input: TextInputState,
    pub entries: Vec<HistoryEntry>,
    pub selected: usize,
}

pub fn compute_default_col_widths(rs: &ResultSet) -> Vec<f32> {
    let sample_rows = rs.row_count().min(50);
    (0..rs.column_count())
        .map(|col_idx| {
            let schema = &rs.columns[col_idx];
            let mut max_chars = schema.name.chars().count();
            let mut looks_timestamp = false;
            for r in 0..sample_rows {
                let s = rs.format_cell_single_line(r, col_idx, 44);
                let len = s.chars().count();
                if len > max_chars {
                    max_chars = len;
                }
                if !looks_timestamp
                    && matches!(schema.col_type, ColumnType::Text)
                    && len >= 19
                    && s.contains('-')
                    && s.contains(':')
                {
                    looks_timestamp = true;
                }
            }
            let raw = (max_chars as f32) * 7.6 + 26.0;
            match schema.col_type {
                ColumnType::Int64 | ColumnType::Float64 | ColumnType::Bool => {
                    raw.clamp(68.0, 150.0)
                }
                _ if looks_timestamp => raw.clamp(168.0, 210.0),
                _ => raw.clamp(96.0, 280.0),
            }
        })
        .collect()
}

pub fn compute_result_visible_rows(window_h: f32, editor_rows: usize) -> usize {
    let chrome = 34.0 + 38.0 + 26.0 + 34.0 + 28.0 + 34.0 + 82.0;
    let editor_h = (editor_rows as f32) * 18.0 + 18.0;
    ((window_h - chrome - editor_h) / 24.0)
        .floor()
        .clamp(4.0, 30.0) as usize
}

pub struct NoticeBanner {
    pub message: String,
    pub tone: StatusTone,
}
