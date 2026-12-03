use crate::app::state::{NoticeBanner, QueryTabState, ResultTabView};
use crate::app::ZBaseApp;
use zbase_core::{diff_result_sets, profile_column, ResultSet};
use zero_ui::StatusTone;

pub(crate) fn current_tab_result_set(tab: &QueryTabState) -> Option<&ResultSet> {
    let out = tab.output()?;
    match tab.result_view {
        ResultTabView::ResultSet(idx) => out.result_sets.get(idx).or_else(|| out.result_sets.first()),
        _ => out.result_sets.first(),
    }
}

impl ZBaseApp {
    pub fn open_column_profiler(&mut self, col_idx: Option<usize>) {
        if self.try_profile_virtual_column(col_idx) {
            return;
        }
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let Some(rs) = current_tab_result_set(tab) else {
            self.notice = Some(NoticeBanner {
                message: "Run a query with tabular results first.".into(),
                tone: StatusTone::Info,
            });
            return;
        };
        let max_col = rs.column_count().saturating_sub(1);
        let target_col = col_idx
            .or_else(|| tab.selected_cell.map(|(_, c)| c))
            .unwrap_or(self.v2.v3.profiler.selected_col)
            .min(max_col);
        let profile = profile_column(rs, target_col, tab.effective_row_indices());
        self.v2.v3.profiler.selected_col = target_col;
        self.v2.v3.profiler.profile = profile;
        tab.result_view = ResultTabView::Profiler;
    }

    pub fn select_profile_column(&mut self, col_idx: usize) {
        self.open_column_profiler(Some(col_idx));
    }

    pub fn pin_result_as_baseline(&mut self) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let Some(rs) = current_tab_result_set(tab) else {
            self.notice = Some(NoticeBanner {
                message: "No result set available to pin.".into(),
                tone: StatusTone::Info,
            });
            return;
        };
        let label = format!("{} ({} rows)", tab.title, rs.row_count());
        self.v2.v3.result_diff.baseline = Some(rs.clone());
        self.v2.v3.result_diff.baseline_label = label.clone();
        self.v2.v3.result_diff.report = None;
        self.notice = Some(NoticeBanner {
            message: format!("Pinned baseline: {label}"),
            tone: StatusTone::Success,
        });
    }

    pub fn compare_with_baseline(&mut self) {
        let Some(ref baseline) = self.v2.v3.result_diff.baseline else {
            self.notice = Some(NoticeBanner {
                message: "Pin a baseline result set first.".into(),
                tone: StatusTone::Info,
            });
            return;
        };
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let Some(current) = current_tab_result_set(tab) else {
            self.notice = Some(NoticeBanner {
                message: "No current result set to compare.".into(),
                tone: StatusTone::Info,
            });
            return;
        };
        let report = diff_result_sets(baseline, current);
        let summary = format!(
            "Result diff: +{} ~{} -{} ({} unchanged)",
            report.added, report.modified, report.removed, report.unchanged
        );
        self.v2.v3.result_diff.report = Some(report);
        tab.result_view = ResultTabView::ResultDiff;
        self.notice = Some(NoticeBanner {
            message: summary,
            tone: StatusTone::Info,
        });
    }

    pub fn clear_result_baseline(&mut self) {
        self.v2.v3.result_diff.baseline = None;
        self.v2.v3.result_diff.baseline_label.clear();
        self.v2.v3.result_diff.report = None;
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            if tab.result_view == ResultTabView::ResultDiff {
                tab.result_view = ResultTabView::ResultSet(0);
            }
        }
    }
}
