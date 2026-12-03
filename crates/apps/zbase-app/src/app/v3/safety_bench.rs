use super::state::SqlVarEntry;
use crate::app::command::AppCommand;
use crate::app::state::{ActiveOverlay, NoticeBanner, SessionState};
use crate::app::ZBaseApp;
use zbase_core::{DbKind, EnvGuard, EnvTier};
use zbase_dialect::{extract_sql_variables, substitute_sql_variables, BenchmarkStats};
use zero_ui::{StatusTone, UiContext};

impl ZBaseApp {
    pub fn current_env_tier(&self) -> EnvTier {
        match self.session_state {
            SessionState::Ready { env, .. } => env,
            _ => EnvTier::Dev,
        }
    }

    pub fn toggle_read_only_lock(&mut self) {
        self.v2.v3.read_only_lock = !self.v2.v3.read_only_lock;
        let (msg, tone) = if self.v2.v3.read_only_lock {
            ("Read-Only Lock ON: mutating SQL is blocked.", StatusTone::Warning)
        } else {
            ("Read-Write mode enabled.", StatusTone::Info)
        };
        self.notice = Some(NoticeBanner {
            message: msg.into(),
            tone,
        });
    }

    pub fn sync_sql_vars_from_active_tab(&mut self) {
        let sql = self
            .tabs
            .get(self.active_tab)
            .map(|t| t.editor.value.clone())
            .unwrap_or_default();
        let names = extract_sql_variables(&sql);
        let mut next = Vec::with_capacity(names.len());
        for name in names {
            let input = self
                .v2
                .v3
                .sql_vars
                .entries
                .iter()
                .find(|e| e.name == name)
                .map(|e| e.input.clone())
                .unwrap_or_default();
            next.push(SqlVarEntry { name, input });
        }
        self.v2.v3.sql_vars.entries = next;
    }

    pub fn toggle_sql_vars_bar(&mut self) {
        self.v2.v3.sql_vars.open = !self.v2.v3.sql_vars.open;
        self.sync_sql_vars_from_active_tab();
    }

    pub fn focus_sql_var(&mut self, idx: usize, ctx: &mut UiContext) {
        self.prepare_overlay_focus(ctx);
        for (i, entry) in self.v2.v3.sql_vars.entries.iter_mut().enumerate() {
            entry.input.set_focused(i == idx);
        }
        if idx < self.v2.v3.sql_vars.entries.len() {
            ctx.set_focus(Some(AppCommand::FocusSqlVar(idx).to_id()));
        }
    }

    pub fn clear_sql_vars_focus(&mut self) {
        for entry in &mut self.v2.v3.sql_vars.entries {
            entry.input.set_focused(false);
        }
    }

    pub fn resolve_active_sql(&self) -> Option<String> {
        let tab = self.tabs.get(self.active_tab)?;
        let raw = tab
            .editor
            .selected_text()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&tab.editor.value)
            .to_string();
        if self.v2.v3.sql_vars.entries.is_empty() {
            return Some(raw);
        }
        let bindings: Vec<(String, String)> = self
            .v2
            .v3
            .sql_vars
            .entries
            .iter()
            .map(|e| (e.name.clone(), e.input.value.clone()))
            .collect();
        let dialect_mssql = self.active_db_kind == DbKind::Mssql;
        Some(substitute_sql_variables(&raw, &bindings, dialect_mssql))
    }

    pub fn run_query_checked(&mut self, bypass_confirm: bool) {
        if self.v2.v3.sql_vars.open {
            self.sync_sql_vars_from_active_tab();
        }
        let Some(sql) = self.resolve_active_sql() else {
            return;
        };
        self.execute_sql_with_safety(sql, bypass_confirm);
    }

    pub fn execute_sql_with_safety(&mut self, mut sql: String, bypass_confirm: bool) {
        if !self.v2.v3.sql_vars.entries.is_empty() {
            let bindings: Vec<(String, String)> = self
                .v2
                .v3
                .sql_vars
                .entries
                .iter()
                .map(|e| (e.name.clone(), e.input.value.clone()))
                .collect();
            let dialect_mssql = self.active_db_kind == DbKind::Mssql;
            sql = substitute_sql_variables(&sql, &bindings, dialect_mssql);
        }
        if sql.trim().is_empty() {
            self.execute_resolved_sql(sql);
            return;
        }
        let env = self.current_env_tier();
        let read_only = self.v2.v3.read_only_lock;
        let report = EnvGuard::analyze_sql(env, read_only, &sql);
        if read_only && EnvGuard::check_sql(env, true, &sql).is_err() {
            self.notice = Some(NoticeBanner {
                message: "Read-Only Lock is active: mutating SQL is blocked.".into(),
                tone: StatusTone::Danger,
            });
            return;
        }
        if !bypass_confirm && report.requires_confirmation {
            self.v2.v3.safety.pending_sql = sql;
            self.v2.v3.safety.report = Some(report);
            self.v2.v3.safety.estimated_rows = None;
            self.overlay = ActiveOverlay::SafetyConfirmModal;
            return;
        }
        if matches!(self.overlay, ActiveOverlay::SafetyConfirmModal) {
            self.overlay = ActiveOverlay::None;
        }
        self.execute_resolved_sql(sql);
    }

    pub fn confirm_safe_run(&mut self) {
        let sql = self.v2.v3.safety.pending_sql.clone();
        if sql.trim().is_empty() {
            self.overlay = ActiveOverlay::None;
            return;
        }
        if self.v2.v3.read_only_lock
            && EnvGuard::check_sql(self.current_env_tier(), true, &sql).is_err()
        {
            self.overlay = ActiveOverlay::None;
            self.notice = Some(NoticeBanner {
                message: "Read-Only Lock is active: mutating SQL is blocked.".into(),
                tone: StatusTone::Danger,
            });
            return;
        }
        self.overlay = ActiveOverlay::None;
        self.execute_resolved_sql(sql);
    }

    pub fn estimate_safety_impact(&mut self) {
        let preview_sql = self
            .v2
            .v3
            .safety
            .report
            .as_ref()
            .and_then(|r| r.impact_preview_sql.clone());
        let Some(preview_sql) = preview_sql else {
            self.v2.v3.safety.estimated_rows = Some("N/A".into());
            return;
        };
        if !self.engine.has_worker() {
            let est = match self.engine.execute_sql_sync(&preview_sql) {
                Ok(out) => {
                    let val = out
                        .result_sets
                        .first()
                        .filter(|rs| rs.row_count() > 0 && rs.column_count() > 0)
                        .map(|rs| rs.format_cell_single_line(0, 0, 48))
                        .unwrap_or_else(|| "0".into());
                    format!("~{val} row(s)")
                }
                Err(err) => format!("Err: {err}"),
            };
            self.v2.v3.safety.estimated_rows = Some(est);
        } else {
            self.v2.v3.safety.estimated_rows = Some(format!("Preview SQL: {preview_sql}"));
        }
    }

    pub fn run_benchmark(&mut self, runs: usize) {
        if self.v2.v3.sql_vars.open {
            self.sync_sql_vars_from_active_tab();
        }
        let Some(sql) = self.resolve_active_sql() else {
            return;
        };
        if sql.trim().is_empty() {
            self.notice = Some(NoticeBanner {
                message: "Enter SQL query before running benchmark.".into(),
                tone: StatusTone::Info,
            });
            return;
        }
        let runs = runs.clamp(1, 20);
        self.overlay = ActiveOverlay::BenchmarkModal;
        self.v2.v3.benchmark.runs = runs;
        self.v2.v3.benchmark.error = None;
        if self.engine.has_worker() {
            self.v2.v3.benchmark.running = true;
            self.engine.dispatch_benchmark(sql, runs);
        } else {
            let res = self
                .engine
                .benchmark_demo_sync(&sql, runs)
                .map_err(|e| e.to_string());
            self.on_benchmark_done(res);
        }
    }

    pub fn on_benchmark_done(&mut self, res: Result<BenchmarkStats, String>) {
        self.v2.v3.benchmark.running = false;
        match res {
            Ok(stats) => {
                self.v2.v3.benchmark.stats = Some(stats);
                self.v2.v3.benchmark.error = None;
            }
            Err(err) => {
                self.v2.v3.benchmark.error = Some(err);
            }
        }
    }
}
