use crate::app::command::ConnectField;
use crate::app::connect_state::{input_with, ConnectFormState};
use crate::app::state::NoticeBanner;
use crate::app::ZBaseApp;
use zbase_core::{ConnectionProfile, DbKind, RuntimeSecret, SshAuthKind, SshTunnelConfig, SslMode};
use zero_ui::{StatusTone, TextInputState};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SshAuthChoice {
    #[default]
    Agent,
    PrivateKey,
    Password,
}

impl SshAuthChoice {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Agent => "SSH Agent",
            Self::PrivateKey => "Private Key",
            Self::Password => "Password",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Agent => Self::PrivateKey,
            Self::PrivateKey => Self::Password,
            Self::Password => Self::Agent,
        }
    }
}

pub struct SshFormState {
    pub section_open: bool,
    pub enabled: bool,
    pub host: TextInputState,
    pub port: TextInputState,
    pub username: TextInputState,
    pub auth_choice: SshAuthChoice,
    pub key_path: TextInputState,
    pub secret: TextInputState,
    pub save_secret: bool,
    pub secret_stored_unchanged: bool,
}

impl Default for SshFormState {
    fn default() -> Self {
        Self {
            section_open: false,
            enabled: false,
            host: input_with("", false),
            port: input_with("22", false),
            username: input_with("", false),
            auth_choice: SshAuthChoice::Agent,
            key_path: input_with("", false),
            secret: input_with("", true),
            save_secret: false,
            secret_stored_unchanged: false,
        }
    }
}

impl ConnectFormState {
    pub fn sync_v4_from_profile(
        &mut self,
        profile: &ConnectionProfile,
        cached_secret: Option<&RuntimeSecret>,
    ) {
        self.ssl_mode = profile.ssl_mode;
        self.ca_cert_path = input_with(profile.ca_cert_path.as_deref().unwrap_or(""), false);
        match &profile.ssh_tunnel {
            Some(t) => {
                self.ssh.enabled = t.enabled;
                self.ssh.section_open = t.enabled;
                self.ssh.host = input_with(&t.host, false);
                let p = if t.port == 0 { 22 } else { t.port };
                self.ssh.port = input_with(&p.to_string(), false);
                self.ssh.username = input_with(&t.username, false);
                self.ssh.save_secret = t.save_secret;
                match &t.auth {
                    SshAuthKind::Agent => {
                        self.ssh.auth_choice = SshAuthChoice::Agent;
                        self.ssh.key_path = input_with("", false);
                    }
                    SshAuthKind::PrivateKey { key_path } => {
                        self.ssh.auth_choice = SshAuthChoice::PrivateKey;
                        self.ssh.key_path = input_with(key_path, false);
                    }
                    SshAuthKind::Password => {
                        self.ssh.auth_choice = SshAuthChoice::Password;
                        self.ssh.key_path = input_with("", false);
                    }
                }
                let cached_ssh = cached_secret
                    .and_then(|s| s.ssh_secret.as_deref())
                    .filter(|s| !s.is_empty());
                if let Some(sec) = cached_ssh {
                    self.ssh.secret = input_with(sec, true);
                    self.ssh.secret_stored_unchanged = false;
                } else if t.save_secret {
                    self.ssh.secret = input_with("", true);
                    self.ssh.secret_stored_unchanged = true;
                } else {
                    self.ssh.secret = input_with("", true);
                    self.ssh.secret_stored_unchanged = false;
                }
            }
            None => {
                self.ssh = SshFormState::default();
            }
        }
    }

    pub fn apply_v4_to_profile_and_secret(
        &self,
        profile: &mut ConnectionProfile,
        secret: &mut RuntimeSecret,
    ) {
        if profile.kind == DbKind::Sqlite {
            profile.ssl_mode = SslMode::Disable;
            profile.ca_cert_path = None;
            profile.ssh_tunnel = None;
            return;
        }
        profile.ssl_mode = self.ssl_mode;
        let ca = self.ca_cert_path.value.trim();
        profile.ca_cert_path = (!ca.is_empty()).then(|| ca.to_string());

        if self.ssh.enabled || !self.ssh.host.value.trim().is_empty() {
            let port = self.ssh.port.value.trim().parse::<u16>().unwrap_or(22);
            let auth = match self.ssh.auth_choice {
                SshAuthChoice::Agent => SshAuthKind::Agent,
                SshAuthChoice::PrivateKey => SshAuthKind::PrivateKey {
                    key_path: self.ssh.key_path.value.trim().to_string(),
                },
                SshAuthChoice::Password => SshAuthKind::Password,
            };
            profile.ssh_tunnel = Some(SshTunnelConfig {
                enabled: self.ssh.enabled,
                host: self.ssh.host.value.trim().to_string(),
                port,
                username: self.ssh.username.value.trim().to_string(),
                auth,
                save_secret: self.ssh.save_secret,
            });
            if !self.ssh.secret_stored_unchanged && !self.ssh.secret.value.is_empty() {
                secret.ssh_secret = Some(self.ssh.secret.value.clone());
            }
        } else {
            profile.ssh_tunnel = None;
        }
    }

    pub fn focus_v4_fields(&mut self, field: ConnectField) {
        self.ca_cert_path.set_focused(field == ConnectField::CaCert);
        self.ssh.host.set_focused(field == ConnectField::SshHost);
        self.ssh.port.set_focused(field == ConnectField::SshPort);
        self.ssh.username.set_focused(field == ConnectField::SshUser);
        self.ssh
            .key_path
            .set_focused(field == ConnectField::SshKeyPath);
        self.ssh.secret.set_focused(field == ConnectField::SshSecret);
    }

    pub fn clear_v4_focus(&mut self) {
        self.ca_cert_path.set_focused(false);
        self.ssh.host.set_focused(false);
        self.ssh.port.set_focused(false);
        self.ssh.username.set_focused(false);
        self.ssh.key_path.set_focused(false);
        self.ssh.secret.set_focused(false);
    }
}

pub fn ssh_vault_key(profile_id: &str) -> String {
    format!("ssh:{profile_id}")
}

impl ZBaseApp {
    pub(crate) fn resolve_ssh_vault_secret(
        &mut self,
        profile: &ConnectionProfile,
        secret: &mut RuntimeSecret,
    ) {
        let Some(ref tunnel) = profile.ssh_tunnel else {
            return;
        };
        if !tunnel.enabled {
            return;
        }
        if secret
            .ssh_secret
            .as_deref()
            .is_some_and(|s| !s.is_empty())
        {
            return;
        }
        if self.connect_form.ssh.secret_stored_unchanged || tunnel.save_secret {
            let key = ssh_vault_key(&profile.id);
            if let Ok(Some(val)) = self.secret_vault().get(&key) {
                if !val.is_empty() {
                    secret.ssh_secret = Some(val);
                }
            }
        }
    }

    pub(crate) fn persist_ssh_vault_secret(
        &mut self,
        profile: &ConnectionProfile,
        secret: &RuntimeSecret,
    ) {
        let key = ssh_vault_key(&profile.id);
        let vault = self.secret_vault();
        let should_save = profile
            .ssh_tunnel
            .as_ref()
            .is_some_and(|t| t.enabled && t.save_secret);
        if !should_save {
            let _ = vault.remove(&key);
            return;
        }
        if self.connect_form.ssh.secret_stored_unchanged {
            return;
        }
        if let Some(sec) = secret.ssh_secret.as_deref().filter(|s| !s.is_empty()) {
            if let Err(err) = vault.set(&key, sec) {
                self.notice = Some(NoticeBanner {
                    message: format!("SSH secret vault save failed: {err}"),
                    tone: StatusTone::Warning,
                });
            }
        }
    }

    pub(crate) fn remove_ssh_vault_secret(&self, profile_id: &str) {
        let _ = self.secret_vault().remove(&ssh_vault_key(profile_id));
    }
}
