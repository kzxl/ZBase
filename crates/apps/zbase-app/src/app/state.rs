use super::command::DrawerKind;
pub use super::connect_state::{ConnectFormState, QuickConnectState};
use crate::engine::virtual_worker::{
    spawn_spilled_filter, spawn_spilled_quick_stats, spawn_spilled_sort, VirtualComputeKind,
    VirtualComputeResult,
};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::Instant;
use zbase_catalog::{HistoryEntry, SearchHit};
use zbase_core::{
    compute_quick_column_stats, CatalogNode, CatalogNodeKind, ColumnSchema, ColumnType, EnvTier,
    GridQuickStats, QueryOutput, ResultSet, StagedCellEdit, StagedRowDelete, VirtualGridSource,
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
    AiAssistant,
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
                | (Self::AiAssistant, DrawerKind::AiAssistant)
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
                DrawerKind::AiAssistant => Self::AiAssistant,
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
    DataDiffModal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultTabView {
    ResultSet(usize),
    Messages,
    ExecutionPlan,
    Profiler,
    ResultDiff,
    DocTree,
}

/// 4-State algebraic query execution lifecycle (`R_UX_MATRIX` / `A3`).
#[derive(Debug, Clone)]
pub enum QueryExecState {
    Idle,
    Executing,
    Ready(QueryOutput),
    Error(String),
}

/// Compact 4B/row (`u32`) or 8B/row (`u64`) global index list, halving RAM below 4.29B rows.
#[derive(Debug, Clone)]
pub enum CompactRowIndex {
    U32(Vec<u32>),
    U64(Vec<u64>),
}

impl CompactRowIndex {
    pub fn from_u64_vec(v: Vec<u64>) -> Self {
        if v.last().is_none_or(|&max_v| max_v <= u64::from(u32::MAX))
            && v.iter().all(|&x| x <= u64::from(u32::MAX))
        {
            Self::U32(v.into_iter().map(|x| x as u32).collect())
        } else {
            Self::U64(v)
        }
    }

    #[inline]
    pub fn len(&self) -> u64 {
        match self {
            Self::U32(v) => v.len() as u64,
            Self::U64(v) => v.len() as u64,
        }
    }

    #[inline]
    pub fn get(&self, idx: usize) -> Option<u64> {
        match self {
            Self::U32(v) => v.get(idx).copied().map(u64::from),
            Self::U64(v) => v.get(idx).copied(),
        }
    }

    pub fn to_u64_vec(&self) -> Vec<u64> {
        match self {
            Self::U32(v) => v.iter().copied().map(u64::from).collect(),
            Self::U64(v) => v.clone(),
        }
    }
}

static NEXT_TAB_ID: AtomicU64 = AtomicU64::new(1);

pub struct QueryTabState {
    pub tab_id: u64,
    pub tx_state: crate::app::v4::tx_ops::TxState,
    pub title: String,
    pub editor: TextAreaState,
    pub exec_state: QueryExecState,
    pub result_view: ResultTabView,
    pub scroll_row: u64,
    pub scroll_col: usize,
    pub sort_col: Option<(usize, SortDirection)>,
    pub sorted_indices: Option<Vec<u32>>,
    pub grid_filter: TextInputState,
    pub filtered_indices: Option<Vec<u32>>,
    pub filter_dirty_at: Option<Instant>,
    pub selected_row: Option<u64>,
    pub selected_cell: Option<(u64, usize)>,
    pub cached_quick_stats: Option<(usize, Option<GridQuickStats>)>,
    pub col_widths: Vec<f32>,
    pub last_executed_sql: String,
    pub execution_plan: Option<ExecutionPlanReport>,
    pub plan_axis: PlanMetricAxis,
    pub bound_profile_id: Option<String>,
    pub bound_database: Option<String>,
    pub staged_edits: Vec<StagedCellEdit>,
    pub staged_deletes: Vec<StagedRowDelete>,
    pub virtual_source: Option<VirtualGridSource>,
    pub virtual_streaming: bool,
    pub virtual_busy_label: Option<String>,
    pub virtual_filtered_rows: Option<CompactRowIndex>,
    pub virtual_sorted_rows: Option<CompactRowIndex>,
    pub virtual_op_seq: u64,
    pub virtual_cancel: Option<Arc<AtomicBool>>,
    pub virtual_compute_rx: Option<Receiver<VirtualComputeResult>>,
    pub go_to_row_open: bool,
    pub go_to_row_input: TextInputState,
    pub editor_history: crate::app::v4::editor_ext::EditorHistory,
    pub highlight_cache: crate::app::v4::editor_ext::EditorHighlightCache,
    pub error_lines: Vec<usize>,
    pub editor_scroll_x: usize,
    pub grid_col_prefs: crate::app::v4::grid_ext::GridColumnPrefs,
    pub doc_tree: crate::app::v4::doc_tree_ops::DocTreeState,
}

impl QueryTabState {
    pub fn new(title: impl Into<String>, initial_sql: impl Into<String>) -> Self {
        let sql = initial_sql.into();
        let cursor = sql.len();
        let mut editor = TextAreaState::default();
        editor.value = sql;
        editor.cursor = cursor;
        let mut highlight_cache = crate::app::v4::editor_ext::EditorHighlightCache::default();
        highlight_cache.ensure(&editor.value, zbase_dialect::SqlDialectKind::Sqlite);
        Self {
            tab_id: NEXT_TAB_ID.fetch_add(1, Ordering::Relaxed),
            tx_state: crate::app::v4::tx_ops::TxState::AutoCommit,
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
            virtual_source: None,
            virtual_streaming: false,
            virtual_busy_label: None,
            virtual_filtered_rows: None,
            virtual_sorted_rows: None,
            virtual_op_seq: 0,
            virtual_cancel: None,
            virtual_compute_rx: None,
            go_to_row_open: false,
            go_to_row_input: TextInputState::default(),
            editor_history: crate::app::v4::editor_ext::EditorHistory::default(),
            highlight_cache,
            error_lines: Vec::new(),
            editor_scroll_x: 0,
            grid_col_prefs: crate::app::v4::grid_ext::GridColumnPrefs::default(),
            doc_tree: crate::app::v4::doc_tree_ops::DocTreeState::default(),
        }
    }

    pub fn reset_result_view_state(&mut self) {
        if let Some(ref c) = self.virtual_cancel {
            c.store(true, Ordering::Relaxed);
        }
        self.virtual_cancel = None;
        self.virtual_compute_rx = None;
        self.virtual_busy_label = None;
        self.virtual_filtered_rows = None;
        self.virtual_sorted_rows = None;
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
        self.go_to_row_open = false;
        self.go_to_row_input.clear();
        self.refresh_default_col_widths();
    }

    pub fn refresh_default_col_widths(&mut self) {
        if let Some(ref vs) = self.virtual_source {
            let cols = vs.columns();
            if self.col_widths.len() != cols.len() {
                self.col_widths = compute_virtual_col_widths(vs, &cols);
            }
            return;
        }
        self.col_widths = self
            .active_result_set()
            .map(compute_default_col_widths)
            .unwrap_or_default();
    }

    pub fn ensure_col_widths(&mut self) {
        if let Some(ref vs) = self.virtual_source {
            let cols = vs.columns();
            if self.col_widths.len() != cols.len() {
                self.col_widths = compute_virtual_col_widths(vs, &cols);
            }
            return;
        }
        let Some(rs) = self.active_result_set() else {
            return;
        };
        if self.col_widths.len() != rs.column_count() {
            self.col_widths = compute_default_col_widths(rs);
        }
    }

    pub fn active_columns(&self) -> Vec<ColumnSchema> {
        if let Some(ref vs) = self.virtual_source {
            return vs.columns();
        }
        self.active_result_set()
            .map(|r| r.columns.clone())
            .unwrap_or_default()
    }

    pub fn toggle_sort_col_with_waker(&mut self, col_idx: usize, waker: zero_ui::UiWaker) {
        let next = match self.sort_col {
            Some((c, SortDirection::Asc)) if c == col_idx => Some((col_idx, SortDirection::Desc)),
            Some((c, SortDirection::Desc)) if c == col_idx => None,
            _ => Some((col_idx, SortDirection::Asc)),
        };
        self.sort_col = next;
        match &self.virtual_source {
            Some(VirtualGridSource::Spilled(store)) => {
                if let Some(ref c) = self.virtual_cancel {
                    c.store(true, Ordering::Relaxed);
                }
                if let Some((c, dir)) = next {
                    let store_c = Arc::clone(store);
                    self.virtual_op_seq = self.virtual_op_seq.wrapping_add(1);
                    let seq = self.virtual_op_seq;
                    let cancel = Arc::new(AtomicBool::new(false));
                    let (tx, rx) = std::sync::mpsc::channel();
                    self.virtual_cancel = Some(Arc::clone(&cancel));
                    self.virtual_compute_rx = Some(rx);
                    self.virtual_busy_label = Some("Sorting spilled dataset...".into());
                    spawn_spilled_sort(store_c, c, dir == SortDirection::Asc, seq, cancel, tx, waker);
                } else {
                    self.virtual_sorted_rows = None;
                    self.virtual_busy_label = None;
                }
                self.scroll_row = 0;
                return;
            }
            Some(VirtualGridSource::RemotePaged(store)) => {
                if let Ok(mut guard) = store.lock() {
                    guard.sort = next.map(|(c, d)| (c, d == SortDirection::Asc));
                    guard.clear_pages_for_requery();
                }
                self.scroll_row = 0;
                return;
            }
            Some(VirtualGridSource::InMemory(rs)) => {
                self.sorted_indices = next.map(|(c, dir)| rs.sorted_row_indices(c, dir == SortDirection::Asc));
                self.rebuild_grid_view_indices();
                return;
            }
            None => {}
        }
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

    pub fn effective_virtual_indices(&self) -> Option<&CompactRowIndex> {
        self.virtual_filtered_rows
            .as_ref()
            .or(self.virtual_sorted_rows.as_ref())
    }

    pub fn total_source_rows_u64(&self) -> u64 {
        if let Some(ref vs) = self.virtual_source {
            return vs.total_rows();
        }
        self.active_result_set().map_or(0, |r| r.row_count() as u64)
    }

    pub fn effective_row_count_u64(&self) -> u64 {
        if self.virtual_source.is_some() {
            if let Some(ref f) = self.virtual_filtered_rows {
                return f.len();
            }
            if let Some(ref s) = self.virtual_sorted_rows {
                return s.len();
            }
            if let Some(ref f) = self.filtered_indices {
                return f.len() as u64;
            }
            return self.total_source_rows_u64();
        }
        if let Some(ref f) = self.filtered_indices {
            f.len() as u64
        } else {
            self.active_result_set().map_or(0, |r| r.row_count() as u64)
        }
    }

    pub fn effective_row_count(&self) -> usize {
        usize::try_from(self.effective_row_count_u64()).unwrap_or(usize::MAX)
    }

    pub fn map_display_to_actual_row(&self, display_row: u64) -> Option<u64> {
        let total = self.total_source_rows_u64();
        if total == 0 {
            return None;
        }
        if let Some(indices) = self.effective_virtual_indices() {
            return indices
                .get(display_row as usize)
                .map(|r| r.min(total - 1));
        }
        if let Some(indices) = self.effective_row_indices() {
            return indices
                .get(display_row as usize)
                .copied()
                .map(|r| u64::from(r).min(total - 1));
        }
        Some(display_row.min(total - 1))
    }

    pub fn refresh_selected_cell_stats(&mut self) {
        self.refresh_selected_cell_stats_with_waker(zero_ui::UiWaker::default());
    }

    pub fn refresh_selected_cell_stats_with_waker(&mut self, waker: zero_ui::UiWaker) {
        let Some((_, col_idx)) = self.selected_cell else {
            self.cached_quick_stats = None;
            return;
        };
        if let Some(VirtualGridSource::Spilled(ref store)) = self.virtual_source {
            if let Some(ref c) = self.virtual_cancel {
                c.store(true, Ordering::Relaxed);
            }
            let store_c = Arc::clone(store);
            let rows = self.effective_virtual_indices().map(CompactRowIndex::to_u64_vec);
            self.virtual_op_seq = self.virtual_op_seq.wrapping_add(1);
            let seq = self.virtual_op_seq;
            let cancel = Arc::new(AtomicBool::new(false));
            let (tx, rx) = std::sync::mpsc::channel();
            self.virtual_cancel = Some(Arc::clone(&cancel));
            self.virtual_compute_rx = Some(rx);
            spawn_spilled_quick_stats(store_c, col_idx, rows, seq, cancel, tx, waker);
            return;
        }
        if let Some(VirtualGridSource::RemotePaged(_)) = self.virtual_source {
            self.cached_quick_stats = Some((col_idx, None));
            return;
        }
        let stats = if let Some(VirtualGridSource::InMemory(ref rs)) = self.virtual_source {
            compute_quick_column_stats(rs, col_idx, self.effective_row_indices())
        } else {
            self.active_result_set()
                .and_then(|rs| compute_quick_column_stats(rs, col_idx, self.effective_row_indices()))
        };
        self.cached_quick_stats = Some((col_idx, stats));
    }

    pub fn poll_virtual_compute(&mut self) -> bool {
        let Some(ref rx) = self.virtual_compute_rx else {
            return false;
        };
        let mut latest: Option<VirtualComputeResult> = None;
        while let Ok(msg) = rx.try_recv() {
            latest = Some(msg);
        }
        let Some(msg) = latest else {
            return false;
        };
        if msg.op_seq != self.virtual_op_seq {
            return false;
        }
        self.virtual_busy_label = None;
        match msg.kind {
            VirtualComputeKind::Filter {
                filtered_rows,
                quick_stats,
            } => {
                self.virtual_filtered_rows = filtered_rows.map(CompactRowIndex::from_u64_vec);
                if let Some(qs) = quick_stats {
                    self.cached_quick_stats = Some(qs);
                }
            }
            VirtualComputeKind::Sort { sorted_rows } => {
                self.virtual_sorted_rows = sorted_rows.map(CompactRowIndex::from_u64_vec);
            }
        }
        true
    }

    pub fn rebuild_grid_view_indices(&mut self) {
        self.rebuild_grid_view_indices_with_waker(zero_ui::UiWaker::default());
    }

    pub fn rebuild_grid_view_indices_with_waker(&mut self, waker: zero_ui::UiWaker) {
        self.scroll_row = 0;
        self.filter_dirty_at = None;
        let needle = self.grid_filter.value.trim().to_ascii_lowercase();

        match &self.virtual_source {
            Some(VirtualGridSource::Spilled(store)) => {
                if let Some(ref c) = self.virtual_cancel {
                    c.store(true, Ordering::Relaxed);
                }
                if needle.is_empty() {
                    self.virtual_filtered_rows = None;
                    self.virtual_busy_label = None;
                    self.refresh_selected_cell_stats_with_waker(waker);
                    return;
                }
                let store_c = Arc::clone(store);
                let sel_col = self.selected_cell.map(|(_, c)| c);
                self.virtual_op_seq = self.virtual_op_seq.wrapping_add(1);
                let seq = self.virtual_op_seq;
                let cancel = Arc::new(AtomicBool::new(false));
                let (tx, rx) = std::sync::mpsc::channel();
                self.virtual_cancel = Some(Arc::clone(&cancel));
                self.virtual_compute_rx = Some(rx);
                self.virtual_busy_label = Some("Filtering spilled dataset...".into());
                spawn_spilled_filter(store_c, needle, sel_col, seq, cancel, tx, waker);
                return;
            }
            Some(VirtualGridSource::RemotePaged(store)) => {
                if let Ok(mut guard) = store.lock() {
                    guard.filter_text = self.grid_filter.value.trim().to_string();
                    guard.clear_pages_for_requery();
                }
                return;
            }
            Some(VirtualGridSource::InMemory(rs)) => {
                if needle.is_empty() {
                    self.filtered_indices = None;
                } else {
                    let matched: Vec<u32> = if let Some(ref sorted) = self.sorted_indices {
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
                    };
                    self.filtered_indices = Some(matched);
                }
                self.refresh_selected_cell_stats();
                return;
            }
            None => {}
        }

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
            ResultTabView::DocTree => out.result_sets.first(),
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

pub fn compute_virtual_col_widths(vs: &VirtualGridSource, cols: &[ColumnSchema]) -> Vec<f32> {
    let sample_rows = vs.total_rows().min(25);
    (0..cols.len())
        .map(|col_idx| {
            let schema = &cols[col_idx];
            let mut max_chars = schema.name.chars().count();
            let mut looks_timestamp = false;
            for r in 0..sample_rows {
                if let zbase_core::CellDisplay::Loaded { text: s, .. } =
                    vs.cell_single_line(r, col_idx, 44)
                {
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
    let chrome = 34.0 + 38.0 + 26.0 + 34.0 + 36.0 + 28.0 + 34.0 + 82.0;
    let editor_h = (editor_rows as f32) * 18.0 + 18.0;
    ((window_h - chrome - editor_h) / 24.0)
        .floor()
        .clamp(4.0, 30.0) as usize
}

pub struct NoticeBanner {
    pub message: String,
    pub tone: StatusTone,
}
