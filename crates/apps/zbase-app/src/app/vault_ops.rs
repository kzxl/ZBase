use super::command::{AppCommand, ConnectField};
use super::connect_state::{ConnectEnvFilter, PasswordState, QC_VISIBLE_CAP};
use super::state::{ActiveOverlay, NoticeBanner};
use super::ZBaseApp;
use zbase_core::{ConnectionProfile, EnvTier, FileSecretVault, RuntimeSecret};
use zero_ui::{StatusTone, UiContext};

#[derive(Debug, Clone)]
pub struct PendingVaultOp {
    pub profile_id: String,
    pub apply_vault_change: bool,
    pub save_password: bool,
    pub password: Option<String>,
    pub reopen_prompt_on_auth_fail: bool,
}

impl ZBaseApp {
    pub(crate) fn secret_vault(&self) -> FileSecretVault {
        FileSecretVault::new(self.vault_path.clone())
    }

    pub(crate) fn load_vault_password(&mut self, profile_id: &str) -> Option<String> {
        match self.secret_vault().get(profile_id) {
            Ok(pw) => pw.filter(|s| !s.is_empty()),
            Err(err) => {
                self.notice = Some(NoticeBanner {
                    message: format!("Could not unlock saved password: {err}"),
                    tone: StatusTone::Warning,
                });
                None
            }
        }
    }

    pub(crate) fn resolve_form_secret(
        &mut self,
        profile: &ConnectionProfile,
        mut form_secret: RuntimeSecret,
    ) -> Result<(RuntimeSecret, bool), ()> {
        let ssh_sec = form_secret.ssh_secret.take();
        let (mut out, from_vault) = if !profile.requires_password() {
            (RuntimeSecret::empty(), false)
        } else if self.connect_form.password_state == PasswordState::StoredUnchanged {
            if let Some(pw) = self.load_vault_password(&profile.id) {
                (RuntimeSecret::with_password(pw), true)
            } else {
                self.connect_form.password_state = PasswordState::Empty;
                self.connect_form.stored_binding = None;
                self.connect_form.focus_field(ConnectField::Password);
                self.notice = Some(NoticeBanner {
                    message: "Saved password unavailable; please re-enter password.".into(),
                    tone: StatusTone::Warning,
                });
                return Err(());
            }
        } else {
            (form_secret, false)
        };
        out.ssh_secret = ssh_sec;
        self.resolve_ssh_vault_secret(profile, &mut out);
        Ok((out, from_vault))
    }

    pub(crate) fn reveal_stored_password(&mut self) {
        let Some(profile_id) = self.connect_form.editing_profile_id.clone() else {
            return;
        };
        if let Some(pw) = self.load_vault_password(&profile_id) {
            self.connect_form.password.value = pw;
            self.connect_form.password.cursor = self.connect_form.password.value.len();
            self.connect_form.password.password = false;
            self.connect_form.password_state = PasswordState::Edited;
        } else {
            self.connect_form.password_state = PasswordState::Empty;
            self.connect_form.stored_binding = None;
            self.connect_form.password.password = true;
            self.notice = Some(NoticeBanner {
                message: "Saved password unavailable; please re-enter password.".into(),
                tone: StatusTone::Warning,
            });
        }
    }

    pub(crate) fn save_form_vault_secret(
        &mut self,
        profile: &mut ConnectionProfile,
        secret: &RuntimeSecret,
    ) -> bool {
        let vault = self.secret_vault();
        if !profile.requires_password() || !self.connect_form.remember_password {
            let _ = vault.remove(&profile.id);
            profile.save_password = false;
            if !profile.requires_password()
                || secret.password.as_deref().is_none_or(str::is_empty)
            {
                self.session_secrets.remove(&profile.id);
            }
            return true;
        }
        if self.connect_form.password_state == PasswordState::StoredUnchanged {
            profile.save_password = vault.contains(&profile.id);
            return true;
        }
        let Some(pw) = secret.password.as_deref().filter(|s| !s.is_empty()) else {
            let _ = vault.remove(&profile.id);
            self.session_secrets.remove(&profile.id);
            profile.save_password = false;
            return true;
        };
        match vault.set(&profile.id, pw) {
            Ok(()) => {
                profile.save_password = true;
                let user = self.connect_form.username.value.trim().to_string();
                let host = self.connect_form.host.value.trim().to_string();
                self.connect_form.password.clear();
                self.connect_form.password.password = true;
                self.connect_form.password_state = PasswordState::StoredUnchanged;
                self.connect_form.stored_binding = Some((host, user));
                true
            }
            Err(err) => {
                profile.save_password = false;
                self.notice = Some(NoticeBanner {
                    message: format!("Saved profile, but vault write failed: {err}"),
                    tone: StatusTone::Warning,
                });
                false
            }
        }
    }

    pub(crate) fn commit_pending_vault_on_connected(&mut self, connected_profile_id: &str) {
        let Some(op) = self.pending_vault_op.take() else {
            return;
        };
        if !op.apply_vault_change || op.profile_id != connected_profile_id {
            return;
        }
        let vault = self.secret_vault();
        let mut changed = false;
        if op.save_password {
            if let Some(pw) = op.password.as_deref().filter(|s| !s.is_empty()) {
                match vault.set(&op.profile_id, pw) {
                    Ok(()) => {
                        if let Some(p) = self
                            .saved_profiles
                            .iter_mut()
                            .find(|p| p.id == op.profile_id)
                        {
                            if !p.save_password {
                                p.save_password = true;
                                changed = true;
                            }
                        }
                        if self.connect_form.editing_profile_id.as_deref()
                            == Some(op.profile_id.as_str())
                        {
                            let host = self.connect_form.host.value.trim().to_string();
                            let user = self.connect_form.username.value.trim().to_string();
                            self.connect_form.password.clear();
                            self.connect_form.password.password = true;
                            self.connect_form.password_state = PasswordState::StoredUnchanged;
                            self.connect_form.stored_binding = Some((host, user));
                        }
                    }
                    Err(err) => {
                        self.notice = Some(NoticeBanner {
                            message: format!("Connected, but failed to save password: {err}"),
                            tone: StatusTone::Warning,
                        });
                    }
                }
            }
        } else {
            let _ = vault.remove(&op.profile_id);
            if let Some(p) = self
                .saved_profiles
                .iter_mut()
                .find(|p| p.id == op.profile_id)
            {
                if p.save_password {
                    p.save_password = false;
                    changed = true;
                }
            }
        }
        if changed {
            self.persist_profiles();
        }
    }

    pub(crate) fn handle_connect_failed_vault(&mut self, error: &str) {
        let Some(op) = self.pending_vault_op.take() else {
            return;
        };
        self.session_secrets.remove(&op.profile_id);
        if !op.reopen_prompt_on_auth_fail || !is_auth_failure(error) {
            return;
        }
        let Some(idx) = self
            .saved_profiles
            .iter()
            .position(|p| p.id == op.profile_id)
        else {
            return;
        };
        let remember =
            self.saved_profiles[idx].save_password || self.saved_profiles[idx].env != EnvTier::Prod;
        self.unfocus_workspace_inputs();
        self.quick_connect.input.clear();
        let filtered = self.filtered_profile_indices("", ConnectEnvFilter::All);
        let pos = filtered.iter().position(|&i| i == idx).unwrap_or(0);
        self.quick_connect.selected = pos;
        self.quick_connect.scroll = pos.saturating_sub(QC_VISIBLE_CAP - 1);
        self.quick_connect.password_prompt = Some(idx);
        self.quick_connect.password_input.clear();
        self.quick_connect.password_input.password = true;
        self.quick_connect.remember_password = remember;
        self.quick_connect.input.set_focused(false);
        self.quick_connect.password_input.set_focused(true);
        self.overlay = ActiveOverlay::QuickConnect;
    }

    pub(crate) fn toggle_connect_remember(&mut self) {
        self.connect_form.remember_password = !self.connect_form.remember_password;
        self.connect_form.remember_touched = true;
    }

    pub(crate) fn clear_saved_form_password(&mut self, ctx: &mut UiContext) {
        self.connect_form.password.clear();
        self.connect_form.password.password = true;
        self.connect_form.password_state = PasswordState::Empty;
        self.connect_form.stored_binding = None;
        self.connect_form.focus_field(ConnectField::Password);
        ctx.set_focus(Some(
            AppCommand::FocusConnectField(ConnectField::Password).to_id(),
        ));
    }

    pub(crate) fn toggle_connect_password_mask(&mut self) {
        if self.connect_form.password.password
            && self.connect_form.password_state == PasswordState::StoredUnchanged
        {
            self.reveal_stored_password();
        } else {
            self.connect_form.password.password = !self.connect_form.password.password;
        }
    }

    pub(crate) fn on_connect_field_edited(&mut self, field: ConnectField) {
        if field == ConnectField::Filter {
            self.connect_form.list_scroll = 0;
        } else if field == ConnectField::SshSecret {
            self.connect_form.ssh.secret_stored_unchanged = false;
        } else if field == ConnectField::Password
            && self.connect_form.password_state == PasswordState::StoredUnchanged
        {
            self.connect_form.password_state = PasswordState::Edited;
            self.connect_form.stored_binding = None;
        } else if matches!(field, ConnectField::Host | ConnectField::Username) {
            let h = self.connect_form.host.value.trim();
            let u = self.connect_form.username.value.trim();
            let mismatch = self
                .connect_form
                .stored_binding
                .as_ref()
                .is_some_and(|(bh, bu)| bh != h || bu != u);
            if mismatch {
                self.connect_form.password.clear();
                self.connect_form.password.password = true;
                self.connect_form.password_state = PasswordState::Empty;
                self.connect_form.stored_binding = None;
            }
        }
    }
}

fn is_auth_failure(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    lower.contains("18456")
        || lower.contains("login failed")
        || lower.contains("authentication")
}
