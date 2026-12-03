use super::editor_ext::extract_error_lines;
use crate::app::state::{
    compute_virtual_col_widths, NoticeBanner, QueryExecState, QueryTabState, ResultTabView,
};
use crate::app::ZBaseApp;
use crate::engine::query_pool::TxOpKind;
use zbase_core::{DbKind, MessageSeverity, QueryOutput, VirtualGridSource};
use zero_ui::StatusTone;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TxState {
    #[default]
    AutoCommit,
    ManualIdle,
    ManualOpen {
        statements: usize,
    },
}

impl TxState {
    pub fn is_manual(self) -> bool {
        !matches!(self, Self::AutoCommit)
    }

    pub fn is_open(self) -> bool {
        matches!(self, Self::ManualOpen { .. })
    }
}

impl ZBaseApp {
    pub(crate) fn toggle_active_tx_mode(&mut self) {
        if self.active_db_kind == DbKind::Mongo {
            self.notice = Some(NoticeBanner {
                message: "Manual SQL transactions are not supported on MongoDB.".into(),
                tone: StatusTone::Info,
            });
            return;
        }
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        match tab.tx_state {
            TxState::AutoCommit => {
                tab.tx_state = TxState::ManualIdle;
                self.notice = Some(NoticeBanner {
                    message: "Manual TX mode enabled (next query opens a transaction).".into(),
                    tone: StatusTone::Info,
                });
            }
            TxState::ManualIdle => {
                tab.tx_state = TxState::AutoCommit;
                self.notice = Some(NoticeBanner {
                    message: "Auto-Commit mode enabled.".into(),
                    tone: StatusTone::Info,
                });
            }
            TxState::ManualOpen { .. } => {
                self.notice = Some(NoticeBanner {
                    message: "Commit or Rollback the open transaction before switching to Auto-Commit.".into(),
                    tone: StatusTone::Warning,
                });
            }
        }
    }

    pub(crate) fn run_active_tx_op(&mut self, op: TxOpKind) {
        if self.active_db_kind == DbKind::Mongo {
            return;
        }
        let tab_idx = self.active_tab;
        let Some(tab) = self.tabs.get(tab_idx) else {
            return;
        };
        if !tab.tx_state.is_manual() {
            self.notice = Some(NoticeBanner {
                message: "Enable Manual TX mode first.".into(),
                tone: StatusTone::Info,
            });
            return;
        }
        let tab_id = tab.tab_id;
        if self.engine.has_worker() && self.engine.dispatch_pool_tx_op(tab_id, op) {
            return;
        }
        let sql = op.sql_for(self.active_db_kind);
        let res = if self.engine.has_worker() {
            let override_target = self.resolve_tab_override_target(tab_idx);
            self.engine
                .dispatch_execute_with_target(tab_idx, sql.to_string(), None, override_target);
            Ok(())
        } else {
            self.engine.execute_sql_sync(sql).map(|_| ())
        };
        self.apply_tx_ack(tab_id, op, res.map_err(|e| e.to_string()));
    }

    pub(crate) fn apply_tx_ack(&mut self, tab_id: u64, op: TxOpKind, result: Result<(), String>) {
        let Some(tab) = self.tabs.iter_mut().find(|t| t.tab_id == tab_id) else {
            return;
        };
        match result {
            Ok(()) => {
                match op {
                    TxOpKind::Begin => {
                        if !tab.tx_state.is_open() {
                            tab.tx_state = TxState::ManualOpen { statements: 0 };
                        }
                        self.notice = Some(NoticeBanner {
                            message: format!("Opened transaction on {}.", tab.title),
                            tone: StatusTone::Warning,
                        });
                    }
                    TxOpKind::Commit => {
                        tab.tx_state = TxState::ManualIdle;
                        self.notice = Some(NoticeBanner {
                            message: format!("Committed transaction on {}.", tab.title),
                            tone: StatusTone::Success,
                        });
                    }
                    TxOpKind::Rollback => {
                        tab.tx_state = TxState::ManualIdle;
                        self.notice = Some(NoticeBanner {
                            message: format!("Rolled back transaction on {}.", tab.title),
                            tone: StatusTone::Info,
                        });
                    }
                }
            }
            Err(err) => {
                self.notice = Some(NoticeBanner {
                    message: format!("Transaction {op:?} failed: {err}"),
                    tone: StatusTone::Danger,
                });
            }
        }
    }

    pub(crate) fn cleanup_closed_tab_session(&mut self, closed: &QueryTabState) {
        let had_open_tx = closed.tx_state.is_open();
        self.engine.close_pool_tab(closed.tab_id);
        if had_open_tx {
            if !self.engine.has_worker() {
                let _ = self
                    .engine
                    .execute_sql_sync(TxOpKind::Rollback.sql_for(self.active_db_kind));
            }
            self.notice = Some(NoticeBanner {
                message: format!("Rolled back open transaction on closed tab '{}'.", closed.title),
                tone: StatusTone::Warning,
            });
        }
    }

    pub(crate) fn tab_idx_by_id(&self, tab_id: u64) -> Option<usize> {
        self.tabs.iter().position(|t| t.tab_id == tab_id)
    }

    pub(crate) fn apply_query_done(&mut self, tab_idx: usize, output: QueryOutput) {
        let rows = output.result_sets.first().map(|r| r.row_count()).unwrap_or(0);
        let elapsed = output.elapsed_ms;
        let mut ran_sql = String::new();
        if let Some(tab) = self.tabs.get_mut(tab_idx) {
            ran_sql = tab.last_executed_sql.clone();
            tab.virtual_source = None;
            tab.virtual_streaming = false;
            tab.virtual_busy_label = None;
            tab.error_lines.clear();
            for m in &output.messages {
                if m.severity == MessageSeverity::Error {
                    for ln in extract_error_lines(&m.text) {
                        if !tab.error_lines.contains(&ln) {
                            tab.error_lines.push(ln);
                        }
                    }
                }
            }
            tab.result_view = if output.result_sets.is_empty() {
                ResultTabView::Messages
            } else {
                ResultTabView::ResultSet(0)
            };
            tab.exec_state = QueryExecState::Ready(output);
            tab.reset_result_view_state();
        }
        self.engine
            .record_history(&self.active_db, &ran_sql, elapsed, rows, None);
        self.notice = Some(NoticeBanner {
            message: format!("Query completed: {rows} row(s) in {elapsed} ms"),
            tone: StatusTone::Success,
        });
    }

    pub(crate) fn apply_stream_progress(
        &mut self,
        tab_idx: usize,
        source: VirtualGridSource,
        elapsed_ms: u64,
    ) {
        let total = source.total_rows();
        if let Some(tab) = self.tabs.get_mut(tab_idx) {
            let cols = source.columns();
            if tab.col_widths.len() != cols.len() {
                tab.col_widths = compute_virtual_col_widths(&source, &cols);
            }
            tab.result_view = ResultTabView::ResultSet(0);
            tab.virtual_source = Some(source);
            tab.virtual_streaming = true;
            tab.virtual_busy_label = Some(format!(
                "Streaming {} rows ({} ms)...",
                crate::ui::result_grid::bars::format_u64_commas(total),
                elapsed_ms
            ));
        }
    }

    pub(crate) fn apply_stream_finished(
        &mut self,
        tab_idx: usize,
        source: Option<VirtualGridSource>,
        output: QueryOutput,
    ) {
        let elapsed = output.elapsed_ms;
        let total = source
            .as_ref()
            .map(VirtualGridSource::total_rows)
            .unwrap_or_else(|| {
                output
                    .result_sets
                    .first()
                    .map(|r| r.row_count() as u64)
                    .unwrap_or(0)
            });
        let mut ran_sql = String::new();
        let waker = self.engine.get_waker().unwrap_or_default();
        let mut needs_refilter = false;
        if let Some(tab) = self.tabs.get_mut(tab_idx) {
            ran_sql = tab.last_executed_sql.clone();
            tab.virtual_streaming = false;
            tab.virtual_busy_label = None;
            if let Some(src) = source {
                let cols = src.columns();
                if tab.col_widths.len() != cols.len() {
                    tab.col_widths = compute_virtual_col_widths(&src, &cols);
                }
                tab.virtual_source = Some(src);
                needs_refilter = !tab.grid_filter.value.trim().is_empty() || tab.sort_col.is_some();
            } else {
                tab.virtual_source = None;
            }
            tab.result_view = if tab.virtual_source.is_some() || !output.result_sets.is_empty() {
                ResultTabView::ResultSet(0)
            } else {
                ResultTabView::Messages
            };
            tab.exec_state = QueryExecState::Ready(output);
            if !needs_refilter {
                tab.reset_result_view_state();
            } else {
                tab.rebuild_grid_view_indices_with_waker(waker);
            }
        }
        let hist_rows = usize::try_from(total).unwrap_or(usize::MAX);
        self.engine
            .record_history(&self.active_db, &ran_sql, elapsed, hist_rows, None);
        self.notice = Some(NoticeBanner {
            message: format!(
                "Query completed: {} row(s) in {elapsed} ms",
                crate::ui::result_grid::bars::format_u64_commas(total)
            ),
            tone: StatusTone::Success,
        });
    }

    pub(crate) fn apply_query_failed(&mut self, tab_idx: usize, error: String) {
        let mut ran_sql = String::new();
        if let Some(tab) = self.tabs.get_mut(tab_idx) {
            ran_sql = tab.last_executed_sql.clone();
            tab.virtual_streaming = false;
            tab.virtual_busy_label = None;
            tab.error_lines = extract_error_lines(&error);
            tab.exec_state = QueryExecState::Error(error.clone());
        }
        self.engine
            .record_history(&self.active_db, &ran_sql, 0, 0, Some(&error));
        self.notice = Some(NoticeBanner {
            message: error,
            tone: StatusTone::Danger,
        });
    }
}
