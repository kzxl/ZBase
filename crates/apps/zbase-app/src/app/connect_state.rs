use super::command::ConnectField;
use zbase_core::{AuthMode, ConnectionProfile, DbKind, EnvTier, RuntimeSecret};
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
        self.name.set_focused(field == ConnectField::Name);
        self.filter.set_focused(field == ConnectField::Filter);
        self.host.set_focused(field == ConnectField::Host);
        self.port.set_focused(field == ConnectField::Port);
        self.database.set_focused(field == ConnectField::Database);
        self.username.set_focused(field == ConnectField::Username);
        self.password.set_focused(field == ConnectField::Password);
        self.instance_name
            .set_focused(field == ConnectField::Instance);
    }

    pub fn clear_all_focus(&mut self) {
        self.name.set_focused(false);
        self.filter.set_focused(false);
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
            ConnectField::Name => &mut self.name,
            ConnectField::Filter => &mut self.filter,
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
            &[ConnectField::Name, ConnectField::Host]
        } else if self.windows_auth {
            &[
                ConnectField::Name,
                ConnectField::Host,
                ConnectField::Port,
                ConnectField::Database,
                ConnectField::Instance,
            ]
        } else {
            &[
                ConnectField::Name,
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

        let port = self.port.value.trim().parse::<u16>().unwrap_or(1433);
        let user_trimmed = self.username.value.trim().to_string();
        let (auth, secret) = if self.windows_auth {
            (AuthMode::WindowsIntegrated, RuntimeSecret::empty())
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
        profile.read_only = self.read_only;
        profile.instance_name = inst_opt.clone();
        profile.pinned = pinned;
        profile.last_used_at = last_used_at;
        profile.save_password =
            self.db_kind != DbKind::Sqlite && !self.windows_auth && self.remember_password;
        let auth_user = if self.windows_auth {
            "sspi"
        } else {
            user_trimmed.as_str()
        };
        profile.id = self.editing_profile_id.clone().unwrap_or_else(|| {
            ConnectionProfile::make_unique_id(
                self.db_kind,
                &host,
                port,
                &db,
                inst_opt.as_deref(),
                auth_user,
                existing_ids,
            )
        });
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
