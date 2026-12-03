use std::collections::{HashMap, HashSet};
use zbase_core::{
    ColumnProfile, ErDiagramModel, ErLayoutMode, ModelLang, ResultDiffReport, ResultSet,
    RoutedErEdge, SqlSafetyReport, TableSchemaInfo,
};
use zbase_dialect::BenchmarkStats;
use zero_ui::{Rect, TextInputState};

#[derive(Default)]
pub struct ProfilerState {
    pub selected_col: usize,
    pub profile: Option<ColumnProfile>,
}

#[derive(Default)]
pub struct ResultDiffState {
    pub baseline: Option<ResultSet>,
    pub baseline_label: String,
    pub report: Option<ResultDiffReport>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum ErDragMode {
    #[default]
    None,
    Pan {
        last_x: f32,
        last_y: f32,
        moved: bool,
    },
    Node {
        idx: usize,
        grab_dx: f32,
        grab_dy: f32,
        moved: bool,
    },
}

pub struct ErDiagramState {
    pub loading: bool,
    pub error: Option<String>,
    pub tables: Vec<TableSchemaInfo>,
    pub model: Option<ErDiagramModel>,
    pub routed_edges: Vec<RoutedErEdge>,
    pub mermaid: String,
    pub layout_mode: ErLayoutMode,
    pub hide_system_tables: bool,
    pub only_related: bool,
    pub snap_to_grid: bool,
    pub expand_all_columns: bool,
    pub fullscreen: bool,
    pub pan_x: f32,
    pub pan_y: f32,
    pub zoom: f32,
    pub viewport_rect: Rect,
    pub search_input: TextInputState,
    pub selected_node: Option<usize>,
    pub expanded_keys: HashSet<String>,
    pub manual_positions: HashMap<String, (f32, f32)>,
    pub drag_mode: ErDragMode,
}

impl Default for ErDiagramState {
    fn default() -> Self {
        Self {
            loading: false,
            error: None,
            tables: Vec::new(),
            model: None,
            routed_edges: Vec::new(),
            mermaid: String::new(),
            layout_mode: ErLayoutMode::Layered,
            hide_system_tables: true,
            only_related: false,
            snap_to_grid: true,
            expand_all_columns: false,
            fullscreen: false,
            pan_x: 24.0,
            pan_y: 24.0,
            zoom: 1.0,
            viewport_rect: Rect::default(),
            search_input: TextInputState::default(),
            selected_node: None,
            expanded_keys: HashSet::new(),
            manual_positions: HashMap::new(),
            drag_mode: ErDragMode::None,
        }
    }
}

#[derive(Default)]
pub struct SafetyConfirmState {
    pub pending_sql: String,
    pub report: Option<SqlSafetyReport>,
    pub estimated_rows: Option<String>,
}

pub struct SqlVarEntry {
    pub name: String,
    pub input: TextInputState,
}

#[derive(Default)]
pub struct SqlVarsBarState {
    pub open: bool,
    pub entries: Vec<SqlVarEntry>,
}

#[derive(Default)]
pub struct BenchmarkState {
    pub running: bool,
    pub runs: usize,
    pub stats: Option<BenchmarkStats>,
    pub error: Option<String>,
}

pub struct CodegenState {
    pub from_result: bool,
    pub lang: ModelLang,
    pub code: String,
}

impl Default for CodegenState {
    fn default() -> Self {
        Self {
            from_result: false,
            lang: ModelLang::CSharp,
            code: String::new(),
        }
    }
}

#[derive(Default)]
pub struct V3UiState {
    pub read_only_lock: bool,
    pub profiler: ProfilerState,
    pub result_diff: ResultDiffState,
    pub er_diagram: ErDiagramState,
    pub safety: SafetyConfirmState,
    pub sql_vars: SqlVarsBarState,
    pub benchmark: BenchmarkState,
    pub codegen: CodegenState,
}
