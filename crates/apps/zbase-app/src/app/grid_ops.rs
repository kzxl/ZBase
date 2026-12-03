use super::state::{compute_default_col_widths, NoticeBanner, QueryTabState};
use super::ZBaseApp;
use zbase_core::ColumnSchema;
use zero_ui::{Rect, StatusTone};

pub use zero_ui::virtual_gutter_width as dynamic_gutter_width;
pub(crate) use zero_ui::widgets::{DEFAULT_MAX_COL_W as MAX_COL_W, DEFAULT_MIN_COL_W as MIN_COL_W};

pub(crate) const GRID_ROW_H: f32 = 24.0;

pub fn effective_col_widths_for_cols(cols: &[ColumnSchema], tab: &QueryTabState) -> Vec<f32> {
    if tab.col_widths.len() == cols.len() {
        return tab.col_widths.clone();
    }
    if let Some(ref vs) = tab.virtual_source {
        return super::state::compute_virtual_col_widths(vs, cols);
    }
    if let Some(rs) = tab.active_result_set() {
        return compute_default_col_widths(rs);
    }
    cols.iter().map(|_| 120.0).collect()
}

impl ZBaseApp {
    pub(crate) fn result_grid_viewport_width(&self, window_w: f32) -> f32 {
        let drawer = if self.right_drawer.is_open() {
            self.drawer_width + 6.0
        } else {
            0.0
        };
        (window_w - self.sidebar_width - drawer - 28.0).max(200.0)
    }

    #[cfg(test)]
    pub(crate) fn visible_col_range_for_cols(
        &self,
        cols: &[ColumnSchema],
        tab: &QueryTabState,
        window_w: f32,
        has_vscroll: bool,
    ) -> (usize, usize) {
        let widths = effective_col_widths_for_cols(cols, tab);
        let gutter_w = dynamic_gutter_width(tab.effective_row_count_u64());
        zero_ui::virtual_visible_col_range(
            &widths,
            tab.scroll_col,
            self.result_grid_viewport_width(window_w),
            gutter_w,
            zero_ui::widgets::DEFAULT_VIRTUAL_VSCROLL_W,
            has_vscroll,
        )
    }

    pub(crate) fn select_result_row(&mut self, vis_row: usize) -> Option<u64> {
        let tab = self.tabs.get_mut(self.active_tab)?;
        let vis_total = tab.effective_row_count_u64();
        let source_total = tab.total_source_rows_u64();
        if vis_total == 0 || source_total == 0 {
            return None;
        }
        let display_row = (tab.scroll_row.saturating_add(vis_row as u64)).min(vis_total - 1);
        let actual_row = tab
            .map_display_to_actual_row(display_row)
            .unwrap_or(display_row)
            .min(source_total - 1);
        tab.selected_row = Some(actual_row);
        tab.selected_cell = None;
        tab.cached_quick_stats = None;
        Some(actual_row)
    }

    pub(crate) fn select_result_cell(&mut self, vis_row: usize, vis_col: usize) {
        let waker = self.engine.get_waker().unwrap_or_default();
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let vis_total = tab.effective_row_count_u64();
        let source_total = tab.total_source_rows_u64();
        let total_cols = tab.active_columns().len();
        if vis_total == 0 || source_total == 0 || total_cols == 0 {
            return;
        }
        let display_row = (tab.scroll_row.saturating_add(vis_row as u64)).min(vis_total - 1);
        let actual_row = tab
            .map_display_to_actual_row(display_row)
            .unwrap_or(display_row)
            .min(source_total - 1);
        let order = super::v4::grid_ext::effective_column_order(total_cols, &tab.grid_col_prefs);
        let disp_idx = (tab.scroll_col + vis_col).min(order.len().saturating_sub(1));
        let col_idx = order.get(disp_idx).copied().unwrap_or(disp_idx);
        let needs_stats = tab
            .cached_quick_stats
            .as_ref()
            .is_none_or(|(cached_col, _)| *cached_col != col_idx);
        tab.selected_row = Some(actual_row);
        tab.selected_cell = Some((actual_row, col_idx));
        if needs_stats {
            tab.refresh_selected_cell_stats_with_waker(waker);
        }
    }

    pub(crate) fn copy_selected_cell(&mut self) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        if let Some(ref vs) = tab.virtual_source {
            let total = vs.total_rows();
            let cols = vs.columns();
            if total == 0 || cols.is_empty() {
                self.notice = Some(NoticeBanner {
                    message: "Result set has 0 rows.".into(),
                    tone: StatusTone::Warning,
                });
                return;
            }
            let (row_idx, col_idx) = match tab.selected_cell {
                Some((r, c)) => (r.min(total - 1), c.min(cols.len() - 1)),
                None => (tab.selected_row.unwrap_or(0).min(total - 1), 0),
            };
            let text = match vs.cell_single_line(row_idx, col_idx, 16) {
                zbase_core::CellDisplay::Loaded { is_null: true, .. } => "NULL".to_string(),
                zbase_core::CellDisplay::Loaded { is_null: false, .. } => {
                    vs.cell_full(row_idx, col_idx).unwrap_or_default()
                }
                zbase_core::CellDisplay::Loading => {
                    self.notice = Some(NoticeBanner {
                        message: "Row page is still loading.".into(),
                        tone: StatusTone::Info,
                    });
                    return;
                }
            };
            let col_name = cols.get(col_idx).map(|c| c.name.as_str()).unwrap_or("col");
            let _ = zero_ui::clipboard::set_text(&text);
            self.notice = Some(NoticeBanner {
                message: format!("Copied cell (R{}, {})", row_idx + 1, col_name),
                tone: StatusTone::Success,
            });
            return;
        }
        let Some(rs) = tab.active_result_set() else {
            self.notice = Some(NoticeBanner {
                message: "No active result set to copy.".into(),
                tone: StatusTone::Warning,
            });
            return;
        };
        if rs.row_count() == 0 || rs.column_count() == 0 {
            self.notice = Some(NoticeBanner {
                message: "Result set has 0 rows.".into(),
                tone: StatusTone::Warning,
            });
            return;
        }
        let (row_idx, col_idx) = match tab.selected_cell {
            Some((r, c)) => (
                usize::try_from(r)
                    .unwrap_or(usize::MAX)
                    .min(rs.row_count().saturating_sub(1)),
                c.min(rs.column_count().saturating_sub(1)),
            ),
            None => (
                usize::try_from(tab.selected_row.unwrap_or(0))
                    .unwrap_or(usize::MAX)
                    .min(rs.row_count().saturating_sub(1)),
                0,
            ),
        };
        let text = if rs.is_null(row_idx, col_idx) {
            "NULL".to_string()
        } else {
            rs.format_cell(row_idx, col_idx).into_owned()
        };
        let col_name = rs
            .columns
            .get(col_idx)
            .map(|c| c.name.as_str())
            .unwrap_or("col");
        let _ = zero_ui::clipboard::set_text(&text);
        self.notice = Some(NoticeBanner {
            message: format!("Copied cell (R{}, {})", row_idx + 1, col_name),
            tone: StatusTone::Success,
        });
    }

    pub(crate) fn copy_selected_row_with_headers(&mut self) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        if let Some(ref vs) = tab.virtual_source {
            let total = vs.total_rows();
            if total == 0 {
                self.notice = Some(NoticeBanner {
                    message: "Result set has 0 rows.".into(),
                    tone: StatusTone::Warning,
                });
                return;
            }
            let row_idx = tab.selected_row.unwrap_or(0).min(total - 1);
            let Some(row_tsv) = vs.row_tsv(row_idx) else {
                self.notice = Some(NoticeBanner {
                    message: "Row page is still loading.".into(),
                    tone: StatusTone::Info,
                });
                return;
            };
            let cols = vs.columns();
            let header: String = cols
                .iter()
                .map(|c| c.name.as_str())
                .collect::<Vec<_>>()
                .join("\t");
            let tsv = format!("{header}\n{row_tsv}");
            let _ = zero_ui::clipboard::set_text(&tsv);
            self.notice = Some(NoticeBanner {
                message: format!("Copied row {} with headers", row_idx + 1),
                tone: StatusTone::Success,
            });
            return;
        }
        let Some(rs) = tab.active_result_set() else {
            self.notice = Some(NoticeBanner {
                message: "No active result set to copy.".into(),
                tone: StatusTone::Warning,
            });
            return;
        };
        if rs.row_count() == 0 {
            self.notice = Some(NoticeBanner {
                message: "Result set has 0 rows.".into(),
                tone: StatusTone::Warning,
            });
            return;
        }
        let row_idx = usize::try_from(tab.selected_row.unwrap_or(0))
            .unwrap_or(usize::MAX)
            .min(rs.row_count().saturating_sub(1));
        let tsv = rs.format_row_tsv_with_headers(row_idx);
        let _ = zero_ui::clipboard::set_text(&tsv);
        self.notice = Some(NoticeBanner {
            message: format!("Copied row {} with headers", row_idx + 1),
            tone: StatusTone::Success,
        });
    }

    pub(crate) fn scroll_result_h(&mut self, delta: isize) {
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let max_col = tab.active_columns().len().saturating_sub(1);
        if delta < 0 {
            tab.scroll_col = tab.scroll_col.saturating_sub(delta.unsigned_abs());
        } else {
            tab.scroll_col = (tab.scroll_col + delta as usize).min(max_col);
        }
    }

    pub(crate) fn drag_result_h_scroll(&mut self, x: f32, rect: Rect) {
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let max_col = tab.active_columns().len().saturating_sub(1);
        if max_col == 0 || rect.w <= 1.0 {
            return;
        }
        let ratio = ((x - rect.x) / rect.w).clamp(0.0, 1.0);
        tab.scroll_col = (ratio * max_col as f32).round() as usize;
    }

    pub(crate) fn drag_resize_result_col(&mut self, disp_col: usize, x: f32) {
        let sidebar_w = self.sidebar_width;
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        tab.ensure_col_widths();
        let total_cols = tab.col_widths.len();
        let order = super::v4::grid_ext::effective_column_order(total_cols, &tab.grid_col_prefs);
        if disp_col < tab.scroll_col || disp_col >= order.len() {
            return;
        }
        let real_col = order[disp_col];
        let widths_before: f32 = order[tab.scroll_col..disp_col]
            .iter()
            .filter_map(|&c| tab.col_widths.get(c))
            .sum();
        let gutter_w = dynamic_gutter_width(tab.effective_row_count_u64());
        let col_left_x = sidebar_w + 6.0 + 10.0 + 1.0 + gutter_w + widths_before;
        tab.col_widths[real_col] = (x - col_left_x).clamp(MIN_COL_W, MAX_COL_W);
    }
}
