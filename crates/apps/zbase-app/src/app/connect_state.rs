use super::command::ConnectField;
use super::v4::connect_ext::SshFormState;
use zbase_core::{AuthMode, ConnectionProfile, DbKind, EnvTier, RuntimeSecret, SslMode};
use zero_ui::TextInputState;

pub const QC_VISIBLE_CAP: usize = 7;
pub const CM_VISIBLE_CAP: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PasswordState {
    #[default]
    Empty,
    StoredUnchanged,
    Edited,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConnectEnvFilter {
    #[default]
    All,
    Pinned,
    Dev,
    Staging,
    Prod,
}

impl ConnectEnvFilter {
    pub fn matches(self, p: &ConnectionProfile) -> bool {
        match self {
            Self::All => true,
            Self::Pinned => p.pinned,
            Self::Dev => p.env == EnvTier::Dev,
            Self::Staging => p.env == EnvTier::Staging,
            Self::Prod => p.env == EnvTier::Prod,
        }
    }
}

pub struct QuickConnectState {
    pub input: TextInputState,
    pub selected: usize,
    pub scroll: usize,
    pub password_prompt: Option<usize>,
    pub password_input: TextInputState,
    pub remember_password: bool,
}

impl Default for QuickConnectState {
    fn default() -> Self {
        Self {
            input: TextInputState::default(),
            selected: 0,
            scroll: 0,
            password_prompt: None,
            password_input: input_with("", true),
            remember_password: true,
        }
    }
}

pub struct ConnectFormState {
    pub editing_profile_id: Option<String>,
    pub name: TextInputState,
    pub filter: TextInputState,
    pub env_filter: ConnectEnvFilter,
    pub list_scroll: usize,
    pub pending_delete: Option<usize>,
    pub save_on_connect: bool,
    pub remember_password: bool,
    pub remember_touched: bool,
    pub password_state: PasswordState,
    pub stored_binding: Option<(String, String)>,
    pub db_kind: DbKind,
    pub kind_picker_open: bool,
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
    pub ssl_mode: SslMode,
    pub ca_cert_path: TextInputState,
    pub ssh: SshFormState,
}

impl Default for ConnectFormState {
    fn default() -> Self {
        let mut form = Self {
            editing_profile_id: None,
            name: input_with("", false),
            filter: input_with("", false),
            env_filter: ConnectEnvFilter::All,
            list_scroll: 0,
            pending_delete: None,
            save_on_connect: true,
            remember_password: true,
            remember_touched: false,
            password_state: PasswordState::Empty,
            stored_binding: None,
            db_kind: DbKind::Mssql,
            kind_picker_open: false,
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
            ssl_mode: SslMode::Prefer,
            ca_cert_path: input_with("", false),
            ssh: SshFormState::default(),
        };
        form.focus_field(ConnectField::Host);
        form
    }
}

impl ConnectFormState {
    pub fn focus_field(&mut self, field: ConnectField) {
        self.kind_picker_open = false;
        self.focused_field = field;
        self.name.set_focused(field == ConnectField::Name);
        self.filter.set_focused(field == ConnectField::Filter);
        self.host.set_focused(field == ConnectField::Host);
        self.port.set_focused(field == ConnectField::Port);
        self.database.set_focused(field == ConnectField::Database);
        self.username.set_focused(field == ConnectField::Username);
        self.password.set_focused(field == ConnectField::Password);
        self.instance_name
            .set_focused(field == ConnectField::Instance);
        self.focus_v4_fields(field);
    }

    pub fn clear_all_focus(&mut self) {
        self.kind_picker_open = false;
        self.name.set_focused(false);
        self.filter.set_focused(false);
        self.host.set_focused(false);
        self.port.set_focused(false);
        self.database.set_focused(false);
        self.username.set_focused(false);
        self.password.set_focused(false);
        self.instance_name.set_focused(false);
        self.clear_v4_focus();
    }

    pub fn active_input_mut(&mut self) -> (&mut TextInputState, ConnectField) {
        let f = self.focused_field;
        let state = match f {
            ConnectField::Name => &mut self.name,
            ConnectField::Filter => &mut self.filter,
            ConnectField::Host => &mut self.host,
            ConnectField::Port => &mut self.port,
            ConnectField::Database => &mut self.database,
            ConnectField::Username => &mut self.username,
            ConnectField::Password => &mut self.password,
            ConnectField::Instance => &mut self.instance_name,
            ConnectField::CaCert => &mut self.ca_cert_path,
            ConnectField::SshHost => &mut self.ssh.host,
            ConnectField::SshPort => &mut self.ssh.port,
            ConnectField::SshUser => &mut self.ssh.username,
            ConnectField::SshKeyPath => &mut self.ssh.key_path,
            ConnectField::SshSecret => &mut self.ssh.secret,
        };
        (state, f)
    }

    pub fn select_kind(&mut self, kind: DbKind) {
        self.kind_picker_open = false;
        self.db_kind = kind;
        if kind != DbKind::Mssql {
            self.windows_auth = false;
        }
        if kind == DbKind::Sqlite {
            if self.host.value == "127.0.0.1" {
                set_input_text(&mut self.host, ":memory:");
            }
            return;
        }
        if self.host.value == ":memory:" {
            set_input_text(&mut self.host, "127.0.0.1");
        }
        if matches!(self.port.value.as_str(), "" | "0" | "1433" | "5432" | "3306" | "27017") {
            set_input_text(&mut self.port, &kind.default_port().to_string());
        }
        if matches!(self.database.value.as_str(), "" | "master" | "postgres" | "mysql" | "test" | "main") {
            let db = match kind {
                DbKind::Mssql => "master",
                DbKind::Postgres => "postgres",
                DbKind::Mysql => "mysql",
                DbKind::Mongo => "test",
                DbKind::Sqlite => "main",
            };
            set_input_text(&mut self.database, db);
        }
        if matches!(self.username.value.as_str(), "" | "sa" | "postgres" | "root") {
            let user = match kind {
                DbKind::Mssql => "sa",
                DbKind::Postgres => "postgres",
                DbKind::Mysql => "root",
                DbKind::Mongo | DbKind::Sqlite => "",
            };
            set_input_text(&mut self.username, user);
        }
    }

    pub fn step_field(&mut self, forward: bool) {
        use ConnectField as F;
        let fields: &[ConnectField] = if self.db_kind == DbKind::Sqlite {
            &[F::Name, F::Host]
        } else if self.db_kind == DbKind::Mssql && self.windows_auth {
            &[F::Name, F::Host, F::Port, F::Database, F::Instance]
        } else if matches!(self.db_kind, DbKind::Mssql | DbKind::Mongo) {
            &[F::Name, F::Host, F::Port, F::Database, F::Instance, F::Username, F::Password]
        } else {
            &[F::Name, F::Host, F::Port, F::Database, F::Username, F::Password]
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

    pub fn apply_profile(
        &mut self,
        profile: &ConnectionProfile,
        cached_secret: Option<&RuntimeSecret>,
    ) {
        self.editing_profile_id = Some(profile.id.clone());
        self.name = input_with(&profile.name, false);
        self.pending_delete = None;
        self.db_kind = profile.kind;
        self.host = input_with(&profile.host, false);
        let port_str = if profile.port == 0 {
            profile.kind.default_port().to_string()
        } else {
            profile.port.to_string()
        };
        self.port = input_with(&port_str, false);
        self.database = input_with(&profile.database, false);
        self.instance_name = input_with(profile.instance_name.as_deref().unwrap_or(""), false);
        self.trust_cert = profile.trust_cert;
        self.read_only = profile.read_only;
        self.env = profile.env;
        let mut resolved_user = String::new();
        match &profile.auth {
            AuthMode::WindowsIntegrated => {
                self.windows_auth = true;
                self.username = input_with("", false);
            }
            AuthMode::SqlPassword { username } => {
                self.windows_auth = false;
                resolved_user = username.clone();
                self.username = input_with(username, false);
            }
            AuthMode::None => {
                self.windows_auth = false;
                self.username = input_with("", false);
            }
        }
        self.remember_password = profile.save_password;
        self.remember_touched = true;
        let cached_pw = cached_secret
            .and_then(|s| s.password.as_deref())
            .filter(|pw| !pw.is_empty());
        if let Some(pw) = cached_pw {
            self.password = input_with(pw, true);
            self.password_state = PasswordState::Edited;
            self.stored_binding = Some((profile.host.clone(), resolved_user));
        } else if profile.requires_password() && profile.save_password {
            self.password = input_with("", true);
            self.password_state = PasswordState::StoredUnchanged;
            self.stored_binding = Some((profile.host.clone(), resolved_user));
        } else {
            self.password = input_with("", true);
            self.password_state = PasswordState::Empty;
            self.stored_binding = None;
        }
        self.testing = false;
        self.test_status = None;
        self.sync_v4_from_profile(profile, cached_secret);
        if profile.requires_password() && self.password_state == PasswordState::Empty {
            self.focus_field(ConnectField::Password);
        } else {
            self.focus_field(ConnectField::Host);
        }
    }

    pub fn reset_new(&mut self) {
        let filter = self.filter.clone();
        let env_filter = self.env_filter;
        let list_scroll = self.list_scroll;
        let save_on_connect = self.save_on_connect;
        *self = Self::default();
        self.filter = filter;
        self.env_filter = env_filter;
        self.list_scroll = list_scroll;
        self.save_on_connect = save_on_connect;
        self.focus_field(ConnectField::Name);
    }

    #[cfg(test)]
    pub fn build_profile_and_secret(&self) -> (ConnectionProfile, RuntimeSecret) {
        self.build_profile_and_secret_with_ids(&[], None)
    }

    pub fn build_profile_and_secret_with_ids(
        &self,
        existing_ids: &[&str],
        existing_meta: Option<(bool, Option<u64>)>,
    ) -> (ConnectionProfile, RuntimeSecret) {
        let (pinned, last_used_at) = existing_meta.unwrap_or((false, None));
        let custom_name = self.name.value.trim();

        if self.db_kind == DbKind::Sqlite {
            let host = self.host.value.trim();
            let display = if !custom_name.is_empty() {
                custom_name
            } else if host.is_empty() {
                "local"
            } else {
                host
            };
            let mut p = ConnectionProfile::sqlite_memory(display);
            p.host = host.to_string();
            p.env = self.env;
            p.read_only = self.read_only;
            p.pinned = pinned;
            p.last_used_at = last_used_at;
            p.id = self.editing_profile_id.clone().unwrap_or_else(|| {
                ConnectionProfile::make_unique_id(
                    DbKind::Sqlite,
                    if host.is_empty() { display } else { host },
                    0,
                    "main",
                    None,
                    "",
                    existing_ids,
                )
            });
            return (p, RuntimeSecret::empty());
        }

        let port = self
            .port
            .value
            .trim()
            .parse::<u16>()
            .unwrap_or_else(|_| self.db_kind.default_port());
        let user_trimmed = self.username.value.trim().to_string();
        let win_auth = self.db_kind == DbKind::Mssql && self.windows_auth;
        let (auth, secret) = if win_auth {
            (AuthMode::WindowsIntegrated, RuntimeSecret::empty())
        } else if self.db_kind == DbKind::Mongo && user_trimmed.is_empty() {
            (AuthMode::None, RuntimeSecret::empty())
        } else {
            let sec = if self.password_state != PasswordState::StoredUnchanged
                && !self.password.value.is_empty()
            {
                RuntimeSecret::with_password(self.password.value.clone())
            } else {
                RuntimeSecret::empty()
            };
            (
                AuthMode::SqlPassword {
                    username: user_trimmed.clone(),
                },
                sec,
            )
        };
        let host = self.host.value.trim().to_string();
        let db = self.database.value.trim().to_string();
        let display_name = if custom_name.is_empty() {
            format!("{host}/{db}")
        } else {
            custom_name.to_string()
        };
        let inst = self.instance_name.value.trim();
        let inst_opt = if inst.is_empty() {
            None
        } else {
            Some(inst.to_string())
        };
        let mut profile = ConnectionProfile::mssql(
            display_name,
            host.clone(),
            port,
            db.clone(),
            self.env,
            auth,
            self.trust_cert,
        );
        profile.kind = self.db_kind;
        profile.read_only = self.read_only;
        profile.instance_name = inst_opt.clone();
        profile.pinned = pinned;
        profile.last_used_at = last_used_at;
        profile.save_password = profile.requires_password() && self.remember_password;
        let auth_user = if win_auth { "sspi" } else { user_trimmed.as_str() };
        profile.id = self.editing_profile_id.clone().unwrap_or_else(|| {
            ConnectionProfile::make_unique_id(
                self.db_kind, &host, port, &db, inst_opt.as_deref(), auth_user, existing_ids,
            )
        });
        let mut secret = secret;
        self.apply_v4_to_profile_and_secret(&mut profile, &mut secret);
        (profile, secret)
    }
}

pub(crate) fn input_with(val: &str, password: bool) -> TextInputState {
    let mut s = TextInputState::default();
    s.value = val.to_string();
    s.cursor = s.value.len();
    s.password = password;
    s
}

fn set_input_text(state: &mut TextInputState, val: &str) {
    state.value = val.to_string();
    state.cursor = state.value.len();
}
