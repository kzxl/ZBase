use super::command::{AppCommand, ConnectField};
use super::connect_state::{PasswordState, CM_VISIBLE_CAP};
use super::state::{ActiveOverlay, NoticeBanner, SessionState};
use super::vault_ops::PendingVaultOp;
use super::ZBaseApp;
use std::time::{SystemTime, UNIX_EPOCH};
use zbase_core::{save_profiles, ConnectionProfile, EnvTier, RuntimeSecret};
use zero_ui::{scroll_offset_from_pointer, AppEvent, KeyCode, Rect, StatusTone, UiContext};

impl ZBaseApp {
    pub(crate) fn persist_profiles(&mut self) -> bool {
        match save_profiles(&self.profiles_path, &self.saved_profiles) {
            Ok(()) => true,
            Err(err) => {
                self.notice = Some(NoticeBanner {
                    message: format!("Failed to save connections: {err}"),
                    tone: StatusTone::Danger,
                });
                false
            }
        }
    }

    pub(crate) fn upsert_saved_profile(&mut self, profile: ConnectionProfile) -> bool {
        if let Some(existing) = self.saved_profiles.iter_mut().find(|p| p.id == profile.id) {
            *existing = profile;
        } else {
            self.saved_profiles.push(profile);
        }
        self.persist_profiles()
    }

    pub(crate) fn touch_profile_last_used(&mut self, profile_id: &str) {
        if let Some(p) = self.saved_profiles.iter_mut().find(|p| p.id == profile_id) {
            p.last_used_at = Some(now_unix_secs());
            self.persist_profiles();
        }
    }

    fn build_form_profile_and_secret(&self) -> (ConnectionProfile, RuntimeSecret) {
        let existing_ids: Vec<&str> = self.saved_profiles.iter().map(|p| p.id.as_str()).collect();
        let existing_meta = self.connect_form.editing_profile_id.as_deref().and_then(|id| {
            self.saved_profiles
                .iter()
                .find(|p| p.id == id)
                .map(|p| (p.pinned, p.last_used_at))
        });
        self.connect_form
            .build_profile_and_secret_with_ids(&existing_ids, existing_meta)
    }

    pub(crate) fn connect_with_profile(
        &mut self,
        profile: ConnectionProfile,
        secret: RuntimeSecret,
    ) {
        if secret.password.as_deref().is_some_and(|pw| !pw.is_empty())
            || secret.ssh_secret.as_deref().is_some_and(|s| !s.is_empty())
        {
            self.session_secrets.insert(profile.id.clone(), secret.clone());
        }
        self.v2.v4.active_profile = Some(profile.clone());
        let label = format!("{} ({})", profile.name, profile.kind.as_str().to_uppercase());
        self.overlay = ActiveOverlay::None;
        self.connect_form.clear_all_focus();
        self.connect_form.test_status = None;
        self.connect_form.pending_delete = None;
        self.quick_connect.input.set_focused(false);
        self.quick_connect.password_input.set_focused(false);
        self.quick_connect.password_prompt = None;

        if !self.engine.has_worker() {
            self.engine.start_worker(None);
        }
        self.session_state = SessionState::Connecting {
            label: label.clone(),
        };
        self.engine.dispatch_connect(profile, secret);
        self.notice = Some(NoticeBanner {
            message: format!("Connecting to {label}..."),
            tone: StatusTone::Info,
        });
    }

    pub(crate) fn submit_connect(&mut self, ctx: &mut UiContext) {
        let (mut profile, form_secret) = self.build_form_profile_and_secret();
        let Ok((secret, from_vault)) = self.resolve_form_secret(&profile, form_secret) else {
            ctx.set_focus(Some(
                AppCommand::FocusConnectField(ConnectField::Password).to_id(),
            ));
            return;
        };
        let desired_remember = self.connect_form.remember_password;
        let prev_saved = self
            .saved_profiles
            .iter()
            .find(|p| p.id == profile.id)
            .is_some_and(|p| p.save_password);
        profile.save_password = profile.requires_password() && prev_saved;
        if !profile.requires_password() && self.connect_form.save_on_connect {
            let _ = self.secret_vault().remove(&profile.id);
        }
        if self.connect_form.save_on_connect {
            self.connect_form.editing_profile_id = Some(profile.id.clone());
            self.persist_ssh_vault_secret(&profile, &secret);
            self.upsert_saved_profile(profile.clone());
        }
        self.pending_vault_op = if profile.requires_password() {
            Some(PendingVaultOp {
                profile_id: profile.id.clone(),
                apply_vault_change: self.connect_form.save_on_connect,
                save_password: desired_remember,
                password: secret.password.clone(),
                reopen_prompt_on_auth_fail: from_vault && self.connect_form.save_on_connect,
            })
        } else {
            None
        };
        self.connect_with_profile(profile, secret);
    }

    pub(crate) fn test_connect(&mut self) {
        let (profile, form_secret) = self.build_form_profile_and_secret();
        let Ok((secret, _)) = self.resolve_form_secret(&profile, form_secret) else {
            return;
        };
        self.connect_form.test_status = None;
        if self.engine.has_worker() {
            self.connect_form.testing = true;
            self.engine.dispatch_test_connection(profile, secret);
        } else {
            self.connect_form.testing = false;
            let res = self.engine.test_connection_sync(&profile, &secret);
            self.connect_form.test_status = Some(res);
        }
    }

    pub(crate) fn save_connect_profile(&mut self) {
        let (mut profile, secret) = self.build_form_profile_and_secret();
        let name = profile.name.clone();
        self.connect_form.editing_profile_id = Some(profile.id.clone());
        let vault_ok = self.save_form_vault_secret(&mut profile, &secret);
        self.persist_ssh_vault_secret(&profile, &secret);
        if (profile.requires_password() && secret.password.as_deref().is_some_and(|pw| !pw.is_empty()))
            || secret.ssh_secret.as_deref().is_some_and(|s| !s.is_empty())
        {
            self.session_secrets.insert(profile.id.clone(), secret);
        }
        let profile_ok = self.upsert_saved_profile(profile);
        if vault_ok && profile_ok {
            self.notice = Some(NoticeBanner {
                message: format!("Saved connection profile: {name}"),
                tone: StatusTone::Success,
            });
        }
    }

    pub(crate) fn delete_saved_profile(&mut self, idx: usize) {
        if idx >= self.saved_profiles.len() {
            return;
        }
        let removed = self.saved_profiles.remove(idx);
        self.session_secrets.remove(&removed.id);
        let _ = self.secret_vault().remove(&removed.id);
        self.remove_ssh_vault_secret(&removed.id);
        if self.connect_form.editing_profile_id.as_deref() == Some(removed.id.as_str()) {
            self.connect_form.editing_profile_id = None;
            self.connect_form.password.clear();
            self.connect_form.password.password = true;
            self.connect_form.password_state = PasswordState::Empty;
            self.connect_form.stored_binding = None;
        }
        self.connect_form.pending_delete = None;
        let max_scroll = self.saved_profiles.len().saturating_sub(CM_VISIBLE_CAP);
        self.connect_form.list_scroll = self.connect_form.list_scroll.min(max_scroll);
        if self.persist_profiles() {
            self.notice = Some(NoticeBanner {
                message: format!("Removed profile: {}", removed.name),
                tone: StatusTone::Info,
            });
        }
    }

    pub(crate) fn open_connect_modal(&mut self, ctx: &mut UiContext) {
        self.unfocus_workspace_inputs();
        self.connect_form.testing = false;
        self.connect_form.pending_delete = None;
        self.overlay = ActiveOverlay::ConnectModal;
        self.connect_form.focus_field(ConnectField::Host);
        ctx.set_focus(Some(AppCommand::FocusConnectField(ConnectField::Host).to_id()));
    }

    pub(crate) fn new_connect_profile(&mut self, ctx: &mut UiContext) {
        if !matches!(self.overlay, ActiveOverlay::ConnectModal) {
            self.unfocus_workspace_inputs();
            self.overlay = ActiveOverlay::ConnectModal;
        }
        self.connect_form.reset_new();
        ctx.set_focus(Some(AppCommand::FocusConnectField(ConnectField::Name).to_id()));
    }

    pub(crate) fn duplicate_connect_profile(&mut self, ctx: &mut UiContext) {
        self.connect_form.editing_profile_id = None;
        self.connect_form.pending_delete = None;
        self.connect_form.test_status = None;
        self.connect_form.password.clear();
        self.connect_form.password_state = PasswordState::Empty;
        self.connect_form.stored_binding = None;
        self.connect_form.remember_touched = false;
        self.connect_form.remember_password = self.connect_form.env != EnvTier::Prod;
        let cur_name = self.connect_form.name.value.trim().to_string();
        let next_name = if cur_name.is_empty() {
            String::new()
        } else {
            format!("{cur_name} (Copy)")
        };
        self.connect_form.name.value = next_name;
        self.connect_form.name.cursor = self.connect_form.name.value.len();
        self.connect_form.focus_field(ConnectField::Name);
        ctx.set_focus(Some(AppCommand::FocusConnectField(ConnectField::Name).to_id()));
    }

    pub(crate) fn select_saved_profile(&mut self, idx: usize, ctx: &mut UiContext) {
        let Some(profile) = self.saved_profiles.get(idx).cloned() else {
            return;
        };
        let cached = self.session_secrets.get(&profile.id).cloned();
        self.connect_form.apply_profile(&profile, cached.as_ref());
        let focused = self.connect_form.focused_field;
        ctx.set_focus(Some(AppCommand::FocusConnectField(focused).to_id()));
    }

    pub(crate) fn toggle_pin_profile(&mut self, idx: usize) {
        let Some(p) = self.saved_profiles.get_mut(idx) else {
            return;
        };
        p.pinned = !p.pinned;
        self.persist_profiles();
    }

    pub(crate) fn dispatch_connect_command(
        &mut self,
        cmd: AppCommand,
        ctx: &mut UiContext,
    ) -> bool {
        if !matches!(cmd, AppCommand::ToggleConnectKindPicker) {
            self.connect_form.kind_picker_open = false;
        }
        match cmd {
            AppCommand::OpenConnectModal => self.open_connect_modal(ctx),
            AppCommand::ToggleQuickConnect => self.toggle_quick_connect(ctx),
            AppCommand::FocusQuickConnectInput => {
                self.quick_connect.password_input.set_focused(false);
                self.quick_connect.input.set_focused(true);
                ctx.set_focus(Some(AppCommand::FocusQuickConnectInput.to_id()));
            }
            AppCommand::QuickConnectPrev => self.quick_connect_prev(),
            AppCommand::QuickConnectNext => self.quick_connect_next(),
            AppCommand::QuickConnectConfirm => self.quick_connect_confirm(ctx),
            AppCommand::QuickConnectSelect(idx) => self.quick_connect_select(idx, ctx),
            AppCommand::FocusQuickConnectPassword => {
                self.quick_connect.input.set_focused(false);
                self.quick_connect.password_input.set_focused(true);
                ctx.set_focus(Some(AppCommand::FocusQuickConnectPassword.to_id()));
            }
            AppCommand::SubmitQuickConnectPassword => self.submit_quick_connect_password(ctx),
            AppCommand::CancelQuickConnectPassword => self.cancel_quick_connect_password(ctx),
            AppCommand::NewConnectProfile => self.new_connect_profile(ctx),
            AppCommand::DuplicateConnectProfile => self.duplicate_connect_profile(ctx),
            AppCommand::SetConnectEnv(env) => {
                self.connect_form.env = env;
                if !self.connect_form.remember_touched {
                    self.connect_form.remember_password = env != EnvTier::Prod;
                }
            }
            AppCommand::SetConnectEnvFilter(f) => {
                self.connect_form.env_filter = f;
                self.connect_form.list_scroll = 0;
            }
            AppCommand::TogglePinProfile(idx) => self.toggle_pin_profile(idx),
            AppCommand::ArmDeleteProfile(idx) => self.connect_form.pending_delete = Some(idx),
            AppCommand::CancelDeleteProfile => self.connect_form.pending_delete = None,
            AppCommand::ToggleSaveOnConnect => {
                self.connect_form.save_on_connect = !self.connect_form.save_on_connect;
            }
            AppCommand::ToggleRememberPassword => self.toggle_connect_remember(),
            AppCommand::ClearSavedPassword => self.clear_saved_form_password(ctx),
            AppCommand::ToggleQuickConnectRemember => {
                self.quick_connect.remember_password = !self.quick_connect.remember_password;
            }
            AppCommand::TestConnect => self.test_connect(),
            AppCommand::SaveConnectProfile => self.save_connect_profile(),
            AppCommand::DeleteSavedProfile(idx) => self.delete_saved_profile(idx),
            AppCommand::ToggleConnectPasswordMask => self.toggle_connect_password_mask(),
            AppCommand::ConnectNextField => {
                self.connect_form.step_field(true);
                let field = self.connect_form.focused_field;
                ctx.set_focus(Some(AppCommand::FocusConnectField(field).to_id()));
            }
            AppCommand::ConnectPrevField => {
                self.connect_form.step_field(false);
                let field = self.connect_form.focused_field;
                ctx.set_focus(Some(AppCommand::FocusConnectField(field).to_id()));
            }
            AppCommand::SelectConnectKind(kind) => self.connect_form.select_kind(kind),
            AppCommand::ToggleConnectKindPicker => {
                self.connect_form.kind_picker_open = !self.connect_form.kind_picker_open;
            }
            AppCommand::ToggleConnectWindowsAuth => {
                self.connect_form.windows_auth = !self.connect_form.windows_auth;
            }
            AppCommand::ToggleConnectTrustCert => {
                self.connect_form.trust_cert = !self.connect_form.trust_cert;
            }
            AppCommand::ToggleConnectReadOnly => {
                self.connect_form.read_only = !self.connect_form.read_only;
            }
            AppCommand::CycleConnectEnv => {
                self.connect_form.env = match self.connect_form.env {
                    EnvTier::Dev => EnvTier::Staging,
                    EnvTier::Staging => EnvTier::Prod,
                    EnvTier::Prod => EnvTier::Dev,
                };
                if !self.connect_form.remember_touched {
                    self.connect_form.remember_password =
                        self.connect_form.env != EnvTier::Prod;
                }
            }
            AppCommand::FocusConnectField(field) => {
                self.connect_form.focus_field(field);
                ctx.set_focus(Some(AppCommand::FocusConnectField(field).to_id()));
            }
            AppCommand::SelectSavedProfile(idx) => self.select_saved_profile(idx, ctx),
            AppCommand::SubmitConnect => self.submit_connect(ctx),
            AppCommand::ConnectListScrollTrack => {}
            _ => return false,
        }
        true
    }

    pub(crate) fn drag_connect_list_scroll(&mut self, y: f32, rect: Rect) {
        let total = self
            .filtered_profile_indices(
                &self.connect_form.filter.value,
                self.connect_form.env_filter,
            )
            .len();
        let row_h = 42.0;
        let max_scroll = total.saturating_sub(CM_VISIBLE_CAP);
        let offset =
            scroll_offset_from_pointer(y, rect, CM_VISIBLE_CAP as f32 * row_h, total as f32 * row_h);
        self.connect_form.list_scroll = ((offset / row_h).round() as usize).min(max_scroll);
    }

    pub(crate) fn handle_connect_modal_event(
        &mut self,
        event: &AppEvent,
        ctx: &mut UiContext,
    ) -> bool {
        match event {
            AppEvent::KeyPress(KeyCode::Escape) => {
                if self.connect_form.kind_picker_open {
                    self.connect_form.kind_picker_open = false;
                    return true;
                }
                self.dispatch(AppCommand::CloseOverlay, ctx);
                return true;
            }
            AppEvent::KeyPress(KeyCode::Enter) => {
                if self.connect_form.focused_field == ConnectField::Filter {
                    let first = self
                        .filtered_profile_indices(
                            &self.connect_form.filter.value,
                            self.connect_form.env_filter,
                        )
                        .first()
                        .copied();
                    if let Some(idx) = first {
                        self.select_saved_profile(idx, ctx);
                    }
                } else {
                    self.dispatch(AppCommand::SubmitConnect, ctx);
                }
                return true;
            }
            AppEvent::KeyPress(KeyCode::Tab) => {
                let cmd = if ctx.modifiers.shift {
                    AppCommand::ConnectPrevField
                } else {
                    AppCommand::ConnectNextField
                };
                self.dispatch(cmd, ctx);
                return true;
            }
            AppEvent::MouseWheel { delta_y, .. } => {
                let total = self
                    .filtered_profile_indices(
                        &self.connect_form.filter.value,
                        self.connect_form.env_filter,
                    )
                    .len();
                let max_scroll = total.saturating_sub(CM_VISIBLE_CAP);
                if *delta_y < 0.0 {
                    self.connect_form.list_scroll =
                        (self.connect_form.list_scroll + 1).min(max_scroll);
                } else if *delta_y > 0.0 {
                    self.connect_form.list_scroll =
                        self.connect_form.list_scroll.saturating_sub(1);
                }
                return true;
            }
            _ => {}
        }
        let (input, field) = self.connect_form.active_input_mut();
        let action = AppCommand::FocusConnectField(field).to_id();
        if input.handle_event_for_action(action, event, ctx.modifiers) {
            self.on_connect_field_edited(field);
            return true;
        }
        false
    }

    pub(crate) fn unfocus_workspace_inputs(&mut self) {
        self.quick_search.input.set_focused(false);
        self.quick_connect.input.set_focused(false);
        self.quick_connect.password_input.set_focused(false);
        self.history.input.set_focused(false);
        self.explorer_filter.set_focused(false);
        self.drawer.clear_param_focus();
        self.connect_form.clear_all_focus();
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.editor.set_focused(false);
            tab.grid_filter.set_focused(false);
        }
        self.db_picker_open = false;
    }
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
