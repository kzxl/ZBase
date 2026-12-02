use super::command::{ConnectField, DrawerKind};
use zbase_catalog::{HistoryEntry, SearchHit};
use zbase_core::{
    AuthMode, CatalogNode, CatalogNodeKind, ConnectionProfile, DbKind, EnvTier, QueryOutput,
    ResultSet, RuntimeSecret,
};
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
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveOverlay {
    None,
    QuickSearch,
    HistoryModal,
    ConnectModal,
    SettingsModal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultTabView {
    ResultSet(usize),
    Messages,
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
    pub sort_col: Option<(usize, SortDirection)>,
    pub sorted_indices: Option<Vec<usize>>,
    pub selected_row: Option<usize>,
    pub last_executed_sql: String,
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
            sort_col: None,
            sorted_indices: None,
            selected_row: None,
            last_executed_sql: String::new(),
        }
    }

    pub fn reset_result_view_state(&mut self) {
        self.scroll_row = 0;
        self.sort_col = None;
        self.sorted_indices = None;
        self.selected_row = None;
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
        self.scroll_row = 0;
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
            ResultTabView::Messages => None,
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

pub fn compute_result_visible_rows(window_h: f32, editor_rows: usize) -> usize {
    let chrome = 34.0 + 38.0 + 26.0 + 34.0 + 28.0 + 34.0 + 48.0;
    let editor_h = (editor_rows as f32) * 18.0 + 18.0;
    ((window_h - chrome - editor_h) / 26.0)
        .floor()
        .clamp(5.0, 32.0) as usize
}

pub struct ConnectFormState {
    pub db_kind: DbKind,
    pub host: TextInputState,
    pub port: TextInputState,
    pub database: TextInputState,
    pub username: TextInputState,
    pub password: TextInputState,
    pub instance_name: TextInputState,
    pub windows_auth: bool,
    pub trust_cert: bool,
    pub read_only: bool,
    pub env: EnvTier,
    pub focused_field: ConnectField,
    pub testing: bool,
    pub test_status: Option<(bool, String)>,
}

impl Default for ConnectFormState {
    fn default() -> Self {
        let mut form = Self {
            db_kind: DbKind::Mssql,
            host: input_with("127.0.0.1", false),
            port: input_with("1433", false),
            database: input_with("master", false),
            username: input_with("sa", false),
            password: input_with("", true),
            instance_name: input_with("", false),
            windows_auth: false,
            trust_cert: true,
            read_only: false,
            env: EnvTier::Dev,
            focused_field: ConnectField::Host,
            testing: false,
            test_status: None,
        };
        form.focus_field(ConnectField::Host);
        form
    }
}

impl ConnectFormState {
    pub fn focus_field(&mut self, field: ConnectField) {
        self.focused_field = field;
        self.host.set_focused(field == ConnectField::Host);
        self.port.set_focused(field == ConnectField::Port);
        self.database.set_focused(field == ConnectField::Database);
        self.username.set_focused(field == ConnectField::Username);
        self.password.set_focused(field == ConnectField::Password);
        self.instance_name
            .set_focused(field == ConnectField::Instance);
    }

    pub fn clear_all_focus(&mut self) {
        self.host.set_focused(false);
        self.port.set_focused(false);
        self.database.set_focused(false);
        self.username.set_focused(false);
        self.password.set_focused(false);
        self.instance_name.set_focused(false);
    }

    pub fn active_input_mut(&mut self) -> (&mut TextInputState, ConnectField) {
        let f = self.focused_field;
        let state = match f {
            ConnectField::Host => &mut self.host,
            ConnectField::Port => &mut self.port,
            ConnectField::Database => &mut self.database,
            ConnectField::Username => &mut self.username,
            ConnectField::Password => &mut self.password,
            ConnectField::Instance => &mut self.instance_name,
        };
        (state, f)
    }

    pub fn step_field(&mut self, forward: bool) {
        let fields: &[ConnectField] = if self.db_kind == DbKind::Sqlite {
            &[ConnectField::Host]
        } else if self.windows_auth {
            &[
                ConnectField::Host,
                ConnectField::Port,
                ConnectField::Database,
                ConnectField::Instance,
            ]
        } else {
            &[
                ConnectField::Host,
                ConnectField::Port,
                ConnectField::Database,
                ConnectField::Instance,
                ConnectField::Username,
                ConnectField::Password,
            ]
        };
        let pos = fields
            .iter()
            .position(|&f| f == self.focused_field)
            .unwrap_or(0);
        let next = if forward {
            (pos + 1) % fields.len()
        } else {
            (pos + fields.len() - 1) % fields.len()
        };
        self.focus_field(fields[next]);
    }

    pub fn apply_profile(&mut self, profile: &ConnectionProfile) {
        self.db_kind = profile.kind;
        self.host = input_with(&profile.host, false);
        let port_str = if profile.port == 0 {
            "1433".to_string()
        } else {
            profile.port.to_string()
        };
        self.port = input_with(&port_str, false);
        self.database = input_with(&profile.database, false);
        self.instance_name = input_with(profile.instance_name.as_deref().unwrap_or(""), false);
        self.trust_cert = profile.trust_cert;
        self.read_only = profile.read_only;
        self.env = profile.env;
        match &profile.auth {
            AuthMode::WindowsIntegrated => {
                self.windows_auth = true;
            }
            AuthMode::SqlPassword { username } => {
                self.windows_auth = false;
                self.username = input_with(username, false);
            }
            AuthMode::None => {
                self.windows_auth = false;
            }
        }
        self.password = input_with("", true);
        self.testing = false;
        self.test_status = None;
        self.focus_field(ConnectField::Host);
    }

    pub fn build_profile_and_secret(&self) -> (ConnectionProfile, RuntimeSecret) {
        if self.db_kind == DbKind::Sqlite {
            let mut p = ConnectionProfile::sqlite_memory(
                if self.host.value.trim().is_empty() {
                    "local"
                } else {
                    self.host.value.trim()
                },
            );
            p.host = self.host.value.trim().to_string();
            p.env = self.env;
            p.read_only = self.read_only;
            return (p, RuntimeSecret::empty());
        }

        let port = self.port.value.trim().parse::<u16>().unwrap_or(1433);
        let (auth, secret) = if self.windows_auth {
            (AuthMode::WindowsIntegrated, RuntimeSecret::empty())
        } else {
            (
                AuthMode::SqlPassword {
                    username: self.username.value.trim().to_string(),
                },
                RuntimeSecret::with_password(self.password.value.clone()),
            )
        };
        let host = self.host.value.trim().to_string();
        let db = self.database.value.trim().to_string();
        let mut profile = ConnectionProfile::mssql(
            format!("{host}/{db}"),
            host,
            port,
            db,
            self.env,
            auth,
            self.trust_cert,
        );
        profile.read_only = self.read_only;
        if !self.instance_name.value.trim().is_empty() {
            profile.instance_name = Some(self.instance_name.value.trim().to_string());
        }
        (profile, secret)
    }
}

fn input_with(val: &str, password: bool) -> TextInputState {
    let mut s = TextInputState::default();
    s.value = val.to_string();
    s.cursor = s.value.len();
    s.password = password;
    s
}

pub struct NoticeBanner {
    pub message: String,
    pub tone: StatusTone,
}
