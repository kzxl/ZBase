use super::command::AppCommand;
use super::state::{NoticeBanner, QueryExecState, ResultTabView};
use super::ZBaseApp;
use zbase_core::QueryOutput;
use zbase_plan::ExecutionPlanReport;
use zero_ui::StatusTone;

impl ZBaseApp {
    pub(crate) fn dispatch_plan_command(&mut self, cmd: AppCommand) {
        match cmd {
            AppCommand::RunEstimatedPlan => self.trigger_explain_plan(false),
            AppCommand::RunActualPlan => self.trigger_explain_plan(true),
            AppCommand::ShowPlanTab => {
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    tab.result_view = ResultTabView::ExecutionPlan;
                }
            }
            AppCommand::SetPlanMetricAxis(axis) => {
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    tab.plan_axis = axis;
                }
            }
            AppCommand::CopyMissingIndexDdl(idx) => self.copy_missing_index_ddl(idx),
            _ => {}
        }
    }

    pub fn trigger_explain_plan(&mut self, actual: bool) {
        let tab_idx = self.active_tab;
        let Some(tab) = self.tabs.get_mut(tab_idx) else {
            return;
        };
        let sql = tab
            .editor
            .selected_text()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&tab.editor.value)
            .to_string();
        if sql.trim().is_empty() {
            return;
        }
        tab.last_executed_sql = sql.clone();
        let tab_id = tab.tab_id;
        let has_ready_results = matches!(tab.exec_state, QueryExecState::Ready(_));
        if actual || !has_ready_results {
            tab.exec_state = QueryExecState::Executing;
        }

        if self.engine.has_worker() {
            if !actual && has_ready_results {
                self.notice = Some(NoticeBanner {
                    message: "Analyzing estimated execution plan...".into(),
                    tone: StatusTone::Info,
                });
            }
            if !self.engine.dispatch_pool_plan(tab_id, sql.clone(), actual) {
                self.engine.dispatch_explain_plan(tab_idx, sql, actual);
            }
        } else {
            let res = self
                .engine
                .explain_plan_sync(&sql, actual)
                .map_err(|e| e.to_string());
            self.on_plan_done(tab_idx, actual, res);
        }
    }

    pub(crate) fn on_plan_done(
        &mut self,
        tab_idx: usize,
        actual: bool,
        result: Result<(QueryOutput, ExecutionPlanReport), String>,
    ) {
        match result {
            Ok((output, report)) => {
                let rows = output.result_sets.first().map(|r| r.row_count()).unwrap_or(0);
                let elapsed = output.elapsed_ms;
                let nodes = report.nodes.len();
                let findings = report.diagnostics.len();
                let indexes = report.missing_indexes.len();
                let mut ran_sql = String::new();

                if let Some(tab) = self.tabs.get_mut(tab_idx) {
                    ran_sql = tab.last_executed_sql.clone();
                    tab.execution_plan = Some(report);
                    tab.result_view = ResultTabView::ExecutionPlan;
                    if !output.result_sets.is_empty() {
                        tab.virtual_source = None;
                        tab.exec_state = QueryExecState::Ready(output);
                        tab.reset_result_view_state();
                    } else if let QueryExecState::Ready(ref mut existing) = tab.exec_state {
                        if !output.messages.is_empty() {
                            existing.messages = output.messages;
                        }
                    } else {
                        tab.exec_state = QueryExecState::Ready(output);
                        tab.reset_result_view_state();
                    }
                }

                if actual {
                    self.engine
                        .record_history(&self.active_db, &ran_sql, elapsed, rows, None);
                }
                let kind_label = if actual { "Actual" } else { "Estimated" };
                self.notice = Some(NoticeBanner {
                    message: format!(
                        "{kind_label} plan ready: {nodes} op(s), {findings} finding(s), {indexes} missing index(es)"
                    ),
                    tone: if findings > 0 {
                        StatusTone::Warning
                    } else {
                        StatusTone::Success
                    },
                });
            }
            Err(err) => {
                let mut ran_sql = String::new();
                if let Some(tab) = self.tabs.get_mut(tab_idx) {
                    ran_sql = tab.last_executed_sql.clone();
                    if actual || !matches!(tab.exec_state, QueryExecState::Ready(_)) {
                        tab.exec_state = QueryExecState::Error(err.clone());
                    }
                }
                if actual {
                    self.engine
                        .record_history(&self.active_db, &ran_sql, 0, 0, Some(&err));
                }
                self.notice = Some(NoticeBanner {
                    message: err,
                    tone: StatusTone::Danger,
                });
            }
        }
    }

    pub(crate) fn copy_missing_index_ddl(&mut self, idx: usize) {
        let Some(ddl) = self
            .tabs
            .get(self.active_tab)
            .and_then(|t| t.execution_plan.as_ref())
            .and_then(|p| p.missing_indexes.get(idx))
            .map(|m| m.create_ddl.clone())
        else {
            return;
        };
        let _ = zero_ui::clipboard::set_text(&ddl);
        self.notice = Some(NoticeBanner {
            message: "Copied CREATE INDEX DDL to clipboard.".into(),
            tone: StatusTone::Success,
        });
    }
}
