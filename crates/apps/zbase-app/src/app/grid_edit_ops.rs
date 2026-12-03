use super::command::AppCommand;
use super::state::{ActiveOverlay, NoticeBanner};
use super::ZBaseApp;
use zbase_core::{build_staged_dml_sql, DbKind, StagedCellEdit, StagedRowDelete};
use zero_ui::{StatusTone, UiContext};

impl ZBaseApp {
    pub(crate) fn open_grid_edit_modal(&mut self, ctx: &mut UiContext) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let Some(rs) = tab.active_result_set() else {
            self.notice = Some(NoticeBanner {
                message: "No active result set to edit.".into(),
                tone: StatusTone::Warning,
            });
            return;
        };
        let Some((row_idx_u64, col_idx)) = tab.selected_cell else {
            self.notice = Some(NoticeBanner {
                message: "Select a grid cell first.".into(),
                tone: StatusTone::Warning,
            });
            return;
        };
        let Ok(row_idx) = usize::try_from(row_idx_u64) else {
            return;
        };
        if row_idx >= rs.row_count() || col_idx >= rs.column_count() {
            return;
        }
        let col_name = rs.columns[col_idx].name.clone();
        let existing_edit = tab
            .staged_edits
            .iter()
            .find(|e| e.row_idx == row_idx && e.col_idx == col_idx)
            .cloned();
        let (set_null, current_val) = match existing_edit {
            Some(e) => match e.new_value {
                Some(v) => (false, v),
                None => (true, String::new()),
            },
            None if rs.is_null(row_idx, col_idx) => (true, String::new()),
            None => (false, rs.format_cell(row_idx, col_idx).into_owned()),
        };

        self.prepare_overlay_focus(ctx);
        self.v2.grid_edit.row_idx = row_idx;
        self.v2.grid_edit.col_idx = col_idx;
        self.v2.grid_edit.col_name = col_name;
        self.v2.grid_edit.set_null = set_null;
        self.v2.grid_edit.value_input.value = current_val;
        self.v2.grid_edit.value_input.cursor = self.v2.grid_edit.value_input.value.len();
        self.v2.grid_edit.value_input.set_focused(!set_null);
        self.overlay = ActiveOverlay::GridEditModal;
        ctx.set_focus(Some(AppCommand::FocusGridEditValue.to_id()));
    }

    pub(crate) fn submit_grid_edit_modal(&mut self, ctx: &mut UiContext) {
        let row_idx = self.v2.grid_edit.row_idx;
        let col_idx = self.v2.grid_edit.col_idx;
        let col_name = self.v2.grid_edit.col_name.clone();
        let new_value = if self.v2.grid_edit.set_null {
            None
        } else {
            Some(self.v2.grid_edit.value_input.value.clone())
        };
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            if let Some(slot) = tab
                .staged_edits
                .iter_mut()
                .find(|e| e.row_idx == row_idx && e.col_idx == col_idx)
            {
                slot.new_value = new_value;
            } else {
                tab.staged_edits.push(StagedCellEdit {
                    row_idx,
                    col_idx,
                    col_name,
                    new_value,
                });
            }
        }
        self.overlay = ActiveOverlay::None;
        self.prepare_overlay_focus(ctx);
        self.notice = Some(NoticeBanner {
            message: format!("Staged edit for row {}.", row_idx + 1),
            tone: StatusTone::Info,
        });
    }

    pub(crate) fn stage_delete_selected_row(&mut self) {
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let row_idx = self
            .v2
            .context_row
            .or_else(|| tab.selected_row.and_then(|r| usize::try_from(r).ok()))
            .or_else(|| tab.selected_cell.and_then(|(r, _)| usize::try_from(r).ok()));
        let Some(row_idx) = row_idx else {
            self.notice = Some(NoticeBanner {
                message: "Select a row first.".into(),
                tone: StatusTone::Warning,
            });
            return;
        };
        if let Some(pos) = tab.staged_deletes.iter().position(|d| d.row_idx == row_idx) {
            tab.staged_deletes.remove(pos);
        } else {
            tab.staged_deletes.push(StagedRowDelete { row_idx });
        }
    }

    pub(crate) fn clear_staged_grid_edits(&mut self) {
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.staged_edits.clear();
            tab.staged_deletes.clear();
        }
    }

    pub(crate) fn preview_staged_dml(&mut self) {
        let Some(ref schema) = self.drawer.table_schema else {
            self.notice = Some(NoticeBanner {
                message: "Inspect the target table first so primary keys are known.".into(),
                tone: StatusTone::Warning,
            });
            return;
        };
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let Some(rs) = tab.active_result_set() else {
            return;
        };
        let is_mssql = self.active_db_kind == DbKind::Mssql;
        match build_staged_dml_sql(schema, rs, &tab.staged_edits, &tab.staged_deletes, is_mssql) {
            Ok(sql) => {
                let title = format!("{}_staged_dml.sql", schema.name);
                self.open_or_replace_tab(title, sql);
                self.notice = Some(NoticeBanner {
                    message: "Generated dry-run transactional DML script for review.".into(),
                    tone: StatusTone::Success,
                });
            }
            Err(err) => {
                self.notice = Some(NoticeBanner {
                    message: err.to_string(),
                    tone: StatusTone::Danger,
                });
            }
        }
    }
}
