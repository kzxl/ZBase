use super::command::AppCommand;
use super::state::{ActiveOverlay, NoticeBanner};
use super::ZBaseApp;
use std::path::PathBuf;
use zbase_core::{
    export_xlsx_file, import_file_to_insert_sql, project_result_set, ConnectionProfile, DbKind,
    RuntimeSecret, SchemaDiffReport,
};
use zero_ui::{StatusTone, UiContext};

impl ZBaseApp {
    pub(crate) fn export_active_xlsx(&mut self) {
        if self.try_export_virtual(zbase_core::VirtualExportFormat::Xlsx, "xlsx", "XLSX") {
            return;
        }
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let Some(rs) = tab.active_result_set() else {
            self.notice = Some(NoticeBanner {
                message: "No active result set to export.".into(),
                tone: StatusTone::Warning,
            });
            return;
        };
        let projected;
        let target_rs = if let Some(indices) = tab.effective_row_indices() {
            projected = project_result_set(rs, indices);
            &projected
        } else {
            rs
        };
        let stem: String = tab
            .title
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let path = self.export_dir.join(format!("{stem}_export.xlsx"));
        match export_xlsx_file(target_rs, &path) {
            Ok(count) => {
                self.notice = Some(NoticeBanner {
                    message: format!("Exported {count} row(s) to {}", path.display()),
                    tone: StatusTone::Success,
                });
            }
            Err(err) => {
                self.notice = Some(NoticeBanner {
                    message: format!("XLSX export failed: {err}"),
                    tone: StatusTone::Danger,
                });
            }
        }
    }

    pub(crate) fn open_import_modal(&mut self, ctx: &mut UiContext) {
        self.prepare_overlay_focus(ctx);
        if self.v2.import_modal.table_input.value.trim().is_empty() {
            let default_tbl = self
                .drawer
                .table_schema
                .as_ref()
                .map(|t| t.key())
                .unwrap_or_else(|| "dbo.ImportedRows".into());
            self.v2.import_modal.table_input.value = default_tbl;
            self.v2.import_modal.table_input.cursor = self.v2.import_modal.table_input.value.len();
        }
        self.v2.import_modal.path_input.set_focused(true);
        self.overlay = ActiveOverlay::ImportDataModal;
        ctx.set_focus(Some(AppCommand::FocusImportPath.to_id()));
    }

    pub(crate) fn submit_import_data(&mut self, ctx: &mut UiContext) {
        let path_raw = self.v2.import_modal.path_input.value.trim().to_string();
        let table = self.v2.import_modal.table_input.value.trim().to_string();
        if path_raw.is_empty() || table.is_empty() {
            self.notice = Some(NoticeBanner {
                message: "Specify both file path and target table.".into(),
                tone: StatusTone::Warning,
            });
            return;
        }
        let is_mssql = self.active_db_kind == DbKind::Mssql;
        match import_file_to_insert_sql(&PathBuf::from(&path_raw), &table, is_mssql) {
            Ok((sql, count)) => {
                let title = format!("import_{}.sql", table.rsplit('.').next().unwrap_or("data"));
                self.open_or_replace_tab(title, sql);
                self.overlay = ActiveOverlay::None;
                self.prepare_overlay_focus(ctx);
                self.notice = Some(NoticeBanner {
                    message: format!("Generated {count} INSERT row(s) for {table}."),
                    tone: StatusTone::Success,
                });
            }
            Err(err) => {
                self.notice = Some(NoticeBanner {
                    message: format!("Import failed: {err}"),
                    tone: StatusTone::Danger,
                });
            }
        }
    }

    pub(crate) fn open_schema_diff_modal(&mut self, ctx: &mut UiContext) {
        self.prepare_overlay_focus(ctx);
        if self.v2.schema_diff.selected_target_idx >= self.saved_profiles.len() {
            self.v2.schema_diff.selected_target_idx = 0;
        }
        self.v2.schema_diff.error = None;
        self.overlay = ActiveOverlay::SchemaDiffModal;
    }

    pub(crate) fn select_diff_target_profile(&mut self, idx: usize) {
        if idx < self.saved_profiles.len() {
            self.v2.schema_diff.selected_target_idx = idx;
            self.v2.schema_diff.error = None;
        }
    }

    pub(crate) fn run_schema_diff(&mut self) {
        let is_mssql = self.active_db_kind == DbKind::Mssql;
        if let Some(target) = self
            .saved_profiles
            .get(self.v2.schema_diff.selected_target_idx)
            .cloned()
        {
            if self.engine.has_worker() {
                let pw = self
                    .session_secrets
                    .get(&target.id)
                    .cloned()
                    .or_else(|| {
                        if target.save_password {
                            self.load_vault_password(&target.id)
                                .map(RuntimeSecret::with_password)
                        } else {
                            None
                        }
                    })
                    .unwrap_or_else(RuntimeSecret::empty);
                self.v2.schema_diff.loading = true;
                self.v2.schema_diff.error = None;
                self.engine.dispatch_compare_profiles(target, pw, is_mssql);
                return;
            }
        }

        // Sync fallback against active demo session (useful in offline/headless mode).
        match self.engine.compare_demo_schemas_sync(is_mssql) {
            Ok(report) => {
                self.v2.schema_diff.loading = false;
                self.v2.schema_diff.error = None;
                self.v2.schema_diff.report = Some(report);
            }
            Err(err) => {
                self.v2.schema_diff.loading = false;
                self.v2.schema_diff.error = Some(err.to_string());
            }
        }
    }

    pub(crate) fn on_schema_diff_ready(&mut self, res: Result<SchemaDiffReport, String>) {
        self.v2.schema_diff.loading = false;
        match res {
            Ok(report) => {
                self.v2.schema_diff.error = None;
                self.v2.schema_diff.report = Some(report);
            }
            Err(err) => {
                self.v2.schema_diff.error = Some(err);
            }
        }
    }

    pub(crate) fn open_diff_migration_tab(&mut self, ctx: &mut UiContext) {
        let Some(sql) = self
            .v2
            .schema_diff
            .report
            .as_ref()
            .map(|r| r.migration_sql.clone())
        else {
            return;
        };
        self.open_or_replace_tab("schema_migration.sql".to_string(), sql);
        self.overlay = ActiveOverlay::None;
        self.prepare_overlay_focus(ctx);
    }

    pub(crate) fn apply_settings_git_dir(&mut self, _ctx: &mut UiContext) {
        let trimmed = self.v2.settings_git_dir.value.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        self.git_repo_dir = PathBuf::from(&trimmed);
        self.save_persisted_config();
        self.refresh_git_drifts();
        self.notice = Some(NoticeBanner {
            message: format!("Git workspace directory set to {trimmed}"),
            tone: StatusTone::Success,
        });
    }

    pub(crate) fn arm_or_confirm_kill_session(&mut self, idx: usize) {
        let Some(sess_id) = self
            .drawer
            .dba_monitor
            .as_ref()
            .and_then(|snap| snap.active_sessions.get(idx))
            .map(|s| s.session_id.clone())
        else {
            return;
        };
        if self.v2.armed_kill_session.as_deref() != Some(sess_id.as_str()) {
            self.v2.armed_kill_session = Some(sess_id.clone());
            self.notice = Some(NoticeBanner {
                message: format!("Click 'Confirm Kill' to terminate session #{sess_id}."),
                tone: StatusTone::Warning,
            });
            return;
        }
        self.v2.armed_kill_session = None;
        if self.engine.has_worker() {
            self.engine.dispatch_kill_session(sess_id);
        } else {
            let res = self.engine.kill_session_sync(&sess_id).map_err(|e| e.to_string());
            self.on_session_killed(sess_id, res);
        }
    }

    pub(crate) fn on_session_killed(&mut self, _session_id: String, res: Result<String, String>) {
        match res {
            Ok(msg) => {
                self.notice = Some(NoticeBanner {
                    message: msg,
                    tone: StatusTone::Success,
                });
                self.refresh_dba_monitor();
            }
            Err(err) => {
                self.notice = Some(NoticeBanner {
                    message: err,
                    tone: StatusTone::Danger,
                });
            }
        }
    }

    pub(crate) fn bind_tab_to_current_db(&mut self, tab_idx: usize) {
        let Some(prof_id) = self.active_profile_id.clone().or_else(|| Some("active".into())) else {
            return;
        };
        let db = self.active_db.clone();
        if let Some(tab) = self.tabs.get_mut(tab_idx) {
            tab.bound_profile_id = Some(prof_id);
            tab.bound_database = Some(db.clone());
        }
        self.save_workspace_draft();
        self.notice = Some(NoticeBanner {
            message: format!("Pinned tab {} to database '{db}'.", tab_idx + 1),
            tone: StatusTone::Info,
        });
    }

    pub(crate) fn clear_tab_db_binding(&mut self, tab_idx: usize) {
        if let Some(tab) = self.tabs.get_mut(tab_idx) {
            tab.bound_profile_id = None;
            tab.bound_database = None;
        }
        self.save_workspace_draft();
    }

    pub(crate) fn resolve_tab_override_target(
        &mut self,
        tab_idx: usize,
    ) -> Option<(ConnectionProfile, RuntimeSecret)> {
        let tab = self.tabs.get(tab_idx)?;
        let bound_db = tab.bound_database.as_deref()?.trim().to_string();
        if bound_db.is_empty() {
            return None;
        }
        let bound_prof_id = tab.bound_profile_id.clone();
        if bound_prof_id.as_deref() == self.active_profile_id.as_deref() && bound_db == self.active_db {
            return None;
        }
        let prof = bound_prof_id
            .as_deref()
            .and_then(|pid| self.saved_profiles.iter().find(|p| p.id == pid))
            .or_else(|| {
                self.active_profile_id
                    .as_deref()
                    .and_then(|pid| self.saved_profiles.iter().find(|p| p.id == pid))
            })?
            .clone();
        let mut target = prof.clone();
        target.database = bound_db;
        let cached = self.session_secrets.get(&prof.id).cloned();
        let secret = cached
            .or_else(|| {
                if prof.save_password {
                    self.load_vault_password(&prof.id)
                        .map(RuntimeSecret::with_password)
                } else {
                    None
                }
            })
            .unwrap_or_else(RuntimeSecret::empty);
        Some((target, secret))
    }
}
