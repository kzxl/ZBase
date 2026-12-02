use super::command::AppCommand;
use super::connect_state::{ConnectEnvFilter, QC_VISIBLE_CAP};
use super::state::ActiveOverlay;
use super::ZBaseApp;
use zbase_core::{AuthMode, ConnectionProfile, RuntimeSecret};
use zero_ui::{AppEvent, KeyCode, UiContext};

impl ZBaseApp {
    pub(crate) fn filtered_profile_indices(
        &self,
        query: &str,
        env_filter: ConnectEnvFilter,
    ) -> Vec<usize> {
        let needle = query.trim().to_ascii_lowercase();
        let mut indices: Vec<usize> = self
            .saved_profiles
            .iter()
            .enumerate()
            .filter(|(_, p)| env_filter.matches(p) && profile_matches_query(p, &needle))
            .map(|(i, _)| i)
            .collect();

        indices.sort_by(|&a, &b| {
            let pa = &self.saved_profiles[a];
            let pb = &self.saved_profiles[b];
            pb.pinned
                .cmp(&pa.pinned)
                .then_with(|| pb.last_used_at.unwrap_or(0).cmp(&pa.last_used_at.unwrap_or(0)))
                .then_with(|| cmp_ascii_ci(&pa.name, &pb.name))
                .then_with(|| a.cmp(&b))
        });
        indices
    }

    pub(crate) fn toggle_quick_connect(&mut self, ctx: &mut UiContext) {
        if matches!(self.overlay, ActiveOverlay::QuickConnect) {
            self.overlay = ActiveOverlay::None;
            self.quick_connect.input.set_focused(false);
            self.quick_connect.password_input.set_focused(false);
            self.quick_connect.password_prompt = None;
            ctx.set_focus(None);
            return;
        }
        self.unfocus_workspace_inputs();
        self.quick_connect.selected = 0;
        self.quick_connect.scroll = 0;
        self.quick_connect.password_prompt = None;
        self.quick_connect.password_input.clear();
        self.quick_connect.password_input.set_focused(false);
        self.overlay = ActiveOverlay::QuickConnect;
        self.quick_connect.input.set_focused(true);
        ctx.set_focus(Some(AppCommand::FocusQuickConnectInput.to_id()));
    }

    pub(crate) fn quick_connect_prev(&mut self) {
        self.quick_connect.selected = self.quick_connect.selected.saturating_sub(1);
        if self.quick_connect.selected < self.quick_connect.scroll {
            self.quick_connect.scroll = self.quick_connect.selected;
        }
    }

    pub(crate) fn quick_connect_next(&mut self) {
        let len = self
            .filtered_profile_indices(&self.quick_connect.input.value, ConnectEnvFilter::All)
            .len();
        if len > 0 && self.quick_connect.selected + 1 < len {
            self.quick_connect.selected += 1;
            if self.quick_connect.selected >= self.quick_connect.scroll + QC_VISIBLE_CAP {
                self.quick_connect.scroll = self.quick_connect.selected + 1 - QC_VISIBLE_CAP;
            }
        }
    }

    pub(crate) fn quick_connect_confirm(&mut self, ctx: &mut UiContext) {
        if self.quick_connect.password_prompt.is_some() {
            self.submit_quick_connect_password(ctx);
            return;
        }
        let filtered =
            self.filtered_profile_indices(&self.quick_connect.input.value, ConnectEnvFilter::All);
        if let Some(&idx) = filtered.get(self.quick_connect.selected) {
            self.quick_connect_select(idx, ctx);
        } else if self.saved_profiles.is_empty() {
            self.new_connect_profile(ctx);
        }
    }

    pub(crate) fn quick_connect_select(&mut self, profile_idx: usize, ctx: &mut UiContext) {
        let Some(profile) = self.saved_profiles.get(profile_idx).cloned() else {
            return;
        };
        let cached = self.session_secrets.get(&profile.id).cloned();
        let has_cached = cached
            .as_ref()
            .and_then(|s| s.password.as_deref())
            .is_some_and(|pw| !pw.is_empty());
        if has_cached {
            self.pending_vault_op = if profile.requires_password() {
                Some(super::vault_ops::PendingVaultOp {
                    profile_id: profile.id.clone(),
                    apply_vault_change: false,
                    save_password: profile.save_password,
                    password: None,
                    reopen_prompt_on_auth_fail: true,
                })
            } else {
                None
            };
            self.connect_with_profile(profile, cached.unwrap_or_else(RuntimeSecret::empty));
            return;
        }
        if profile.requires_password() && profile.save_password {
            if let Some(pw) = self.load_vault_password(&profile.id) {
                self.pending_vault_op = Some(super::vault_ops::PendingVaultOp {
                    profile_id: profile.id.clone(),
                    apply_vault_change: true,
                    save_password: true,
                    password: Some(pw.clone()),
                    reopen_prompt_on_auth_fail: true,
                });
                self.connect_with_profile(profile, RuntimeSecret::with_password(pw));
                return;
            }
        }
        if profile.requires_password() {
            self.quick_connect.password_prompt = Some(profile_idx);
            self.quick_connect.password_input.clear();
            self.quick_connect.password_input.password = true;
            self.quick_connect.remember_password =
                profile.save_password || profile.env != zbase_core::EnvTier::Prod;
            self.quick_connect.input.set_focused(false);
            self.quick_connect.password_input.set_focused(true);
            ctx.set_focus(Some(AppCommand::FocusQuickConnectPassword.to_id()));
            return;
        }
        self.pending_vault_op = None;
        self.connect_with_profile(profile, RuntimeSecret::empty());
    }

    pub(crate) fn submit_quick_connect_password(&mut self, ctx: &mut UiContext) {
        let Some(idx) = self.quick_connect.password_prompt else {
            return;
        };
        let Some(profile) = self.saved_profiles.get(idx).cloned() else {
            return;
        };
        let pw = self.quick_connect.password_input.value.clone();
        self.pending_vault_op = Some(super::vault_ops::PendingVaultOp {
            profile_id: profile.id.clone(),
            apply_vault_change: true,
            save_password: self.quick_connect.remember_password,
            password: Some(pw.clone()),
            reopen_prompt_on_auth_fail: false,
        });
        let secret = RuntimeSecret::with_password(pw);
        ctx.set_focus(None);
        self.connect_with_profile(profile, secret);
    }

    pub(crate) fn cancel_quick_connect_password(&mut self, ctx: &mut UiContext) {
        self.quick_connect.password_prompt = None;
        self.quick_connect.password_input.clear();
        self.quick_connect.password_input.set_focused(false);
        self.quick_connect.input.set_focused(true);
        ctx.set_focus(Some(AppCommand::FocusQuickConnectInput.to_id()));
    }

    pub(crate) fn handle_quick_connect_event(
        &mut self,
        event: &AppEvent,
        ctx: &mut UiContext,
    ) -> bool {
        match event {
            AppEvent::KeyPress(KeyCode::Escape) => {
                if self.quick_connect.password_prompt.is_some() {
                    self.dispatch(AppCommand::CancelQuickConnectPassword, ctx);
                } else {
                    self.dispatch(AppCommand::CloseOverlay, ctx);
                }
                return true;
            }
            AppEvent::KeyPress(KeyCode::ArrowDown)
                if self.quick_connect.password_prompt.is_none() =>
            {
                self.dispatch(AppCommand::QuickConnectNext, ctx);
                return true;
            }
            AppEvent::KeyPress(KeyCode::ArrowUp)
                if self.quick_connect.password_prompt.is_none() =>
            {
                self.dispatch(AppCommand::QuickConnectPrev, ctx);
                return true;
            }
            AppEvent::KeyPress(KeyCode::Enter) => {
                self.dispatch(AppCommand::QuickConnectConfirm, ctx);
                return true;
            }
            _ => {}
        }
        if self.quick_connect.password_prompt.is_some() && self.quick_connect.password_input.focused
        {
            if self.quick_connect.password_input.handle_event_for_action(
                AppCommand::FocusQuickConnectPassword.to_id(),
                event,
                ctx.modifiers,
            ) {
                return true;
            }
        } else if self.quick_connect.input.focused
            && self.quick_connect.input.handle_event_for_action(
                AppCommand::FocusQuickConnectInput.to_id(),
                event,
                ctx.modifiers,
            )
        {
            self.quick_connect.selected = 0;
            self.quick_connect.scroll = 0;
            self.quick_connect.password_prompt = None;
            return true;
        }
        false
    }
}

fn profile_matches_query(p: &ConnectionProfile, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    contains_ascii_ci(&p.name, needle)
        || contains_ascii_ci(&p.host, needle)
        || contains_ascii_ci(&p.database, needle)
        || contains_ascii_ci(p.kind.as_str(), needle)
        || contains_ascii_ci(p.env.as_str(), needle)
        || p.instance_name
            .as_deref()
            .is_some_and(|i| contains_ascii_ci(i, needle))
        || match &p.auth {
            AuthMode::SqlPassword { username } => contains_ascii_ci(username, needle),
            AuthMode::WindowsIntegrated => contains_ascii_ci("sspi", needle),
            AuthMode::None => false,
        }
}

fn contains_ascii_ci(haystack: &str, needle_lower: &str) -> bool {
    let h = haystack.as_bytes();
    let n = needle_lower.as_bytes();
    if n.is_empty() {
        return true;
    }
    if n.len() > h.len() {
        return false;
    }
    h.windows(n.len())
        .any(|w| w.iter().zip(n).all(|(a, b)| a.to_ascii_lowercase() == *b))
}

fn cmp_ascii_ci(a: &str, b: &str) -> std::cmp::Ordering {
    let mut ia = a.bytes().map(|c| c.to_ascii_lowercase());
    let mut ib = b.bytes().map(|c| c.to_ascii_lowercase());
    loop {
        match (ia.next(), ib.next()) {
            (Some(ca), Some(cb)) => match ca.cmp(&cb) {
                std::cmp::Ordering::Equal => continue,
                ord => return ord,
            },
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (None, None) => return std::cmp::Ordering::Equal,
        }
    }
}
