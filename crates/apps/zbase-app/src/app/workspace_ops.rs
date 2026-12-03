use super::command::AppCommand;
use super::state::{NoticeBanner, QueryExecState, QueryTabState, RightDrawer};
use super::vault_ops::PendingVaultOp;
use super::ZBaseApp;
use crate::platform::config::{load_workspace, save_workspace, TabDraft, WorkspaceDraft};
use zbase_core::{EnvTier, RuntimeSecret};
use zero_ui::{AppEvent, KeyCode, StatusTone, UiContext};

impl ZBaseApp {
    pub fn save_workspace_draft(&self) {
        if !self.workspace_persist_enabled {
            return;
        }
        let draft = WorkspaceDraft {
            active_tab: self.active_tab,
            tabs: self
                .tabs
                .iter()
                .map(|t| TabDraft {
                    title: t.title.clone(),
                    sql: t.editor.value.clone(),
                    bound_profile_id: t.bound_profile_id.clone(),
                    bound_database: t.bound_database.clone(),
                })
                .collect(),
        };
        let _ = save_workspace(&self.workspace_path, &draft);
    }

    pub fn restore_workspace_draft(&mut self) -> bool {
        let Some(draft) = load_workspace(&self.workspace_path) else {
            return false;
        };
        let restored: Vec<QueryTabState> = draft
            .tabs
            .into_iter()
            .map(|t| {
                let mut q = QueryTabState::new(t.title, t.sql);
                q.bound_profile_id = t.bound_profile_id;
                q.bound_database = t.bound_database;
                q
            })
            .collect();
        if restored.is_empty() {
            return false;
        }
        self.tabs = restored;
        self.active_tab = draft.active_tab.min(self.tabs.len().saturating_sub(1));
        true
    }

    pub fn try_auto_reconnect_last(&mut self) -> bool {
        if !self.auto_reconnect_last {
            return false;
        }
        let candidate = self
            .saved_profiles
            .iter()
            .filter(|p| p.env != EnvTier::Prod && p.last_used_at.is_some())
            .max_by_key(|p| p.last_used_at.unwrap_or(0))
            .cloned();
        let Some(profile) = candidate else {
            return false;
        };
        let mut secret = RuntimeSecret::empty();
        if !profile.requires_password() {
            self.pending_vault_op = None;
            self.resolve_ssh_vault_secret(&profile, &mut secret);
            self.connect_with_profile(profile, secret);
            return true;
        }
        if profile.save_password {
            if let Some(pw) = self.load_vault_password(&profile.id) {
                secret.password = Some(pw.clone());
                self.resolve_ssh_vault_secret(&profile, &mut secret);
                self.pending_vault_op = Some(PendingVaultOp {
                    profile_id: profile.id.clone(),
                    apply_vault_change: false,
                    save_password: true,
                    password: Some(pw),
                    reopen_prompt_on_auth_fail: true,
                });
                self.connect_with_profile(profile, secret);
                return true;
            }
        }
        false
    }

    pub(crate) fn new_query_tab(&mut self) {
        let n = self.tabs.len() + 1;
        self.tabs
            .push(QueryTabState::new(format!("Query {n}"), "SELECT 1 AS ok;"));
        self.active_tab = self.tabs.len().saturating_sub(1);
        self.save_workspace_draft();
    }

    pub(crate) fn close_query_tab(&mut self, idx: usize) {
        if self.tabs.len() > 1 && idx < self.tabs.len() {
            let removed = self.tabs.remove(idx);
            if self.active_tab >= self.tabs.len() {
                self.active_tab = self.tabs.len().saturating_sub(1);
            }
            self.cleanup_closed_tab_session(&removed);
            self.save_workspace_draft();
        }
    }

    pub(crate) fn select_query_tab(&mut self, idx: usize) {
        if idx < self.tabs.len() {
            self.active_tab = idx;
            for (i, tab) in self.tabs.iter().enumerate() {
                if i != idx {
                    if let Some(ref vs) = tab.virtual_source {
                        vs.evict_cache();
                    }
                }
            }
            self.save_workspace_draft();
        }
    }

    pub(crate) fn dispatch_workspace_command(&mut self, cmd: AppCommand, ctx: &mut UiContext) {
        match cmd {
            AppCommand::RefreshExplorer => self.refresh_explorer(),
            AppCommand::ExplorerQuickSelect => self.explorer_quick_select(),
            AppCommand::ExplorerQuickCount => self.explorer_quick_count(),
            AppCommand::ExplorerQuickCopyName => self.explorer_quick_copy_name(),
            AppCommand::ExplorerQuickOpenSource => self.explorer_quick_open_source(),
            AppCommand::FocusGridFilter => {
                self.unfocus_workspace_inputs();
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    tab.grid_filter.set_focused(true);
                }
                ctx.set_focus(Some(AppCommand::FocusGridFilter.to_id()));
            }
            AppCommand::ClearGridFilter => {
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    tab.grid_filter.clear();
                    tab.rebuild_grid_view_indices();
                }
            }
            AppCommand::ToggleAutoReconnect => {
                self.auto_reconnect_last = !self.auto_reconnect_last;
                self.save_persisted_config();
            }
            AppCommand::SaveWorkspaceNow => {
                let draft = WorkspaceDraft {
                    active_tab: self.active_tab,
                    tabs: self
                        .tabs
                        .iter()
                        .map(|t| TabDraft {
                            title: t.title.clone(),
                            sql: t.editor.value.clone(),
                            bound_profile_id: t.bound_profile_id.clone(),
                            bound_database: t.bound_database.clone(),
                        })
                        .collect(),
                };
                match save_workspace(&self.workspace_path, &draft) {
                    Ok(()) => {
                        self.notice = Some(NoticeBanner {
                            message: format!("Saved {} workspace tab(s).", self.tabs.len()),
                            tone: StatusTone::Success,
                        });
                    }
                    Err(err) => {
                        self.notice = Some(NoticeBanner {
                            message: format!("Failed to save workspace: {err}"),
                            tone: StatusTone::Danger,
                        });
                    }
                }
            }
            _ => {}
        }
    }

    pub(crate) fn handle_go_to_row_event(
        &mut self,
        event: &AppEvent,
        ctx: &mut UiContext,
    ) -> bool {
        let is_open_focused = self
            .tabs
            .get(self.active_tab)
            .is_some_and(|t| t.go_to_row_open && t.go_to_row_input.focused);
        if !is_open_focused {
            return false;
        }
        if matches!(event, AppEvent::KeyPress(KeyCode::Escape)) {
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                tab.go_to_row_open = false;
                tab.go_to_row_input.set_focused(false);
                ctx.set_focus(None);
            }
            return true;
        }
        if matches!(event, AppEvent::KeyPress(KeyCode::Enter)) {
            let vis_rows = super::state::compute_result_visible_rows(
                ctx.window_size.1,
                self.editor_rows,
            );
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                let raw: String = tab
                    .go_to_row_input
                    .value
                    .chars()
                    .filter(|c| c.is_ascii_digit())
                    .collect();
                let total = tab.effective_row_count_u64();
                if total > 0 {
                    if let Ok(one_based) = raw.parse::<u64>() {
                        let clamped = one_based.clamp(1, total);
                        let zero_based = clamped - 1;
                        let max_scroll = total.saturating_sub(vis_rows as u64);
                        tab.scroll_row = zero_based.min(max_scroll);
                        tab.selected_row = tab
                            .map_display_to_actual_row(zero_based)
                            .or(Some(zero_based));
                        tab.selected_cell = None;
                    }
                }
                tab.go_to_row_open = false;
                tab.go_to_row_input.set_focused(false);
                ctx.set_focus(None);
            }
            self.ensure_visible_remote_pages(vis_rows);
            return true;
        }
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            return tab.go_to_row_input.handle_event_for_action(
                AppCommand::FocusGoToRowInput.to_id(),
                event,
                ctx.modifiers,
            );
        }
        false
    }

    pub(crate) fn handle_grid_filter_event(
        &mut self,
        event: &AppEvent,
        ctx: &mut UiContext,
    ) -> bool {
        let waker = self.engine.get_waker().unwrap_or_default();
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return false;
        };
        if !tab.grid_filter.focused {
            return false;
        }
        if let AppEvent::KeyPress(KeyCode::Escape) = event {
            if !tab.grid_filter.value.is_empty() {
                tab.grid_filter.clear();
                tab.rebuild_grid_view_indices_with_waker(waker);
            } else {
                tab.grid_filter.set_focused(false);
                ctx.set_focus(None);
            }
            let vis_rows = super::state::compute_result_visible_rows(
                ctx.window_size.1,
                self.editor_rows,
            );
            self.ensure_visible_remote_pages(vis_rows);
            return true;
        }
        if tab.grid_filter.handle_event_for_action(
            AppCommand::FocusGridFilter.to_id(),
            event,
            ctx.modifiers,
        ) {
            let row_count = tab.total_source_rows_u64();
            let commit_now =
                row_count <= 25_000 || matches!(event, AppEvent::KeyPress(KeyCode::Enter));
            if commit_now {
                tab.rebuild_grid_view_indices_with_waker(waker);
                let vis_rows = super::state::compute_result_visible_rows(
                    ctx.window_size.1,
                    self.editor_rows,
                );
                self.ensure_visible_remote_pages(vis_rows);
            } else {
                tab.filter_dirty_at = Some(std::time::Instant::now());
            }
            return true;
        }
        false
    }

    pub(crate) fn open_explorer_sp_source(&mut self, schema: &str, name: &str) {
        self.selected_sp_key = format!("{schema}.{name}");
        self.right_drawer = RightDrawer::SpInspector;
        self.refresh_drawer_sp();
        self.refresh_drawer_deps();
        self.open_sp_source_to_tab();
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.exec_state = QueryExecState::Idle;
        }
    }
}
