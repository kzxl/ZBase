use zbase_core::SchemaDiffReport;
use zero_ui::TextInputState;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContextMenuTarget {
    ExplorerNode(usize),
    ResultCell { row: usize, col: usize },
    ResultRow(usize),
    ResultColumn(usize),
    QueryTab(usize),
    SqlEditor,
}

#[derive(Debug, Clone)]
pub struct ContextMenuState {
    pub target: ContextMenuTarget,
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellFormatKind {
    Plain,
    Json,
    Xml,
}

#[derive(Debug, Clone)]
pub struct CellInspectorState {
    pub col_name: String,
    pub raw_value: String,
    pub formatted_lines: Vec<String>,
    pub kind: CellFormatKind,
}

#[derive(Default)]
pub struct CommandPaletteState {
    pub input: TextInputState,
    pub selected: usize,
    pub filtered_indices: Vec<usize>,
}

#[derive(Default)]
pub struct FindReplaceState {
    pub open: bool,
    pub show_replace: bool,
    pub find_input: TextInputState,
    pub replace_input: TextInputState,
    pub match_count: usize,
    pub active_match: usize,
}

#[derive(Default)]
pub struct TabRenameState {
    pub tab_idx: usize,
    pub input: TextInputState,
}

#[derive(Default)]
pub struct SqlFileModalState {
    pub save_mode: bool,
    pub path_input: TextInputState,
    pub recent_files: Vec<String>,
}

#[derive(Default)]
pub struct SchemaDiffModalState {
    pub selected_target_idx: usize,
    pub loading: bool,
    pub error: Option<String>,
    pub report: Option<SchemaDiffReport>,
}

#[derive(Default)]
pub struct ImportDataModalState {
    pub path_input: TextInputState,
    pub table_input: TextInputState,
}

#[derive(Default)]
pub struct GridEditModalState {
    pub row_idx: usize,
    pub col_idx: usize,
    pub col_name: String,
    pub set_null: bool,
    pub value_input: TextInputState,
}

#[derive(Default)]
pub struct V2UiState {
    pub context_menu: Option<ContextMenuState>,
    pub cell_inspector: Option<CellInspectorState>,
    pub palette: CommandPaletteState,
    pub find_replace: FindReplaceState,
    pub rename_tab: TabRenameState,
    pub sql_file: SqlFileModalState,
    pub schema_diff: SchemaDiffModalState,
    pub import_modal: ImportDataModalState,
    pub grid_edit: GridEditModalState,
    pub settings_git_dir: TextInputState,
    pub armed_kill_session: Option<String>,
    pub context_col: Option<usize>,
    pub context_row: Option<usize>,
    pub context_tab: Option<usize>,
    pub v3: crate::app::v3::state::V3UiState,
    pub v4: crate::app::v4::state::V4UiState,
}
