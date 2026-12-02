use zbase_core::{
    ColumnProfile, ErDiagramModel, ModelLang, ResultDiffReport, ResultSet, SqlSafetyReport,
    TableSchemaInfo,
};
use zbase_dialect::BenchmarkStats;
use zero_ui::TextInputState;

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

#[derive(Default)]
pub struct ErDiagramState {
    pub loading: bool,
    pub error: Option<String>,
    pub tables: Vec<TableSchemaInfo>,
    pub model: Option<ErDiagramModel>,
    pub mermaid: String,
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
