use super::command::AppCommand;
use super::state::{ActiveOverlay, NoticeBanner};
use super::v2_state::{CellFormatKind, CellInspectorState, ContextMenuState, ContextMenuTarget};
use super::ZBaseApp;
use zbase_core::{
    export_markdown, export_sql_insert, format_tsv_rows, CatalogNodeKind, DbKind,
};
use zbase_dialect::pretty_format_xml;
use zero_ui::{ActionId, SortDirection, StatusTone, UiContext};

impl ZBaseApp {
    pub(crate) fn handle_right_click(
        &mut self,
        action: Option<ActionId>,
        x: f32,
        y: f32,
        _ctx: &mut UiContext,
    ) {
        self.db_picker_open = false;
        let Some(cmd) = action.and_then(AppCommand::from_id) else {
            self.v2.context_menu = None;
            return;
        };

        let target = match cmd {
            AppCommand::SelectTreeNode(idx) => {
                self.select_explorer_node_metadata_only(idx);
                Some(ContextMenuTarget::ExplorerNode(idx))
            }
            AppCommand::SelectResultCell(vis_r, vis_c) => {
                self.select_result_cell(vis_r, vis_c);
                self.tabs
                    .get(self.active_tab)
                    .and_then(|t| t.selected_cell)
                    .map(|(row, col)| {
                        self.v2.context_row = Some(row);
                        self.v2.context_col = Some(col);
                        ContextMenuTarget::ResultCell { row, col }
                    })
            }
            AppCommand::SelectResultRow(actual_idx) => {
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    tab.selected_row = Some(actual_idx);
                    tab.selected_cell = None;
                }
                self.v2.context_row = Some(actual_idx);
                Some(ContextMenuTarget::ResultRow(actual_idx))
            }
            AppCommand::SortResultCol(col_idx) => {
                self.v2.context_col = Some(col_idx);
                Some(ContextMenuTarget::ResultColumn(col_idx))
            }
            AppCommand::SelectTab(tab_idx) => {
                self.v2.context_tab = Some(tab_idx);
                Some(ContextMenuTarget::QueryTab(tab_idx))
            }
            AppCommand::FocusEditor => {
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    tab.editor.set_focused(true);
                }
                Some(ContextMenuTarget::SqlEditor)
            }
            _ => None,
        };

        self.v2.context_menu = target.map(|t| ContextMenuState { target: t, x, y });
    }

    fn select_explorer_node_metadata_only(&mut self, idx: usize) {
        self.selected_node = Some(idx);
        let Some(item) = self.explorer.get(idx) else {
            return;
        };
        let label = item.node.label.clone();
        let schema = item
            .node
            .badge
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "dbo".into());
        match item.node.kind {
            CatalogNodeKind::Table | CatalogNodeKind::View => {
                self.inspect_table(&schema, &label);
            }
            CatalogNodeKind::Procedure | CatalogNodeKind::Function | CatalogNodeKind::Trigger => {
                self.selected_sp_key = format!("{schema}.{label}");
                self.refresh_drawer_sp();
                self.refresh_drawer_deps();
            }
            _ => {}
        }
    }

    pub(crate) fn open_selected_cell_inspector(&mut self) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let Some(rs) = tab.active_result_set() else {
            self.notice = Some(NoticeBanner {
                message: "Select a cell first.".into(),
                tone: StatusTone::Warning,
            });
            return;
        };
        let (r, c) = tab.selected_cell.unwrap_or((0, 0));
        if r >= rs.row_count() || c >= rs.column_count() {
            return;
        }
        let col_name = rs.columns[c].name.clone();
        let raw_value = if rs.is_null(r, c) {
            "NULL".to_string()
        } else {
            rs.format_cell(r, c).into_owned()
        };

        let (kind, formatted) = detect_and_format_cell(&raw_value);
        let formatted_lines: Vec<String> = formatted.lines().map(ToString::to_string).collect();
        self.v2.cell_inspector = Some(CellInspectorState {
            col_name,
            raw_value,
            formatted_lines: if formatted_lines.is_empty() {
                vec![formatted]
            } else {
                formatted_lines
            },
            kind,
        });
        self.overlay = ActiveOverlay::CellInspector;
    }

    pub(crate) fn copy_inspector_text(&mut self, formatted: bool) {
        let Some(ref info) = self.v2.cell_inspector else {
            return;
        };
        let text = if formatted {
            info.formatted_lines.join("\n")
        } else {
            info.raw_value.clone()
        };
        let _ = zero_ui::clipboard::set_text(&text);
        self.notice = Some(NoticeBanner {
            message: format!("Copied {} chars to clipboard.", text.len()),
            tone: StatusTone::Success,
        });
    }

    pub(crate) fn filter_grid_by_selected_cell(&mut self) {
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let Some(rs) = tab.active_result_set() else {
            return;
        };
        let (r, c) = tab.selected_cell.unwrap_or((0, 0));
        if r >= rs.row_count() || c >= rs.column_count() {
            return;
        }
        let val = if rs.is_null(r, c) {
            "NULL".to_string()
        } else {
            rs.format_cell_single_line(r, c, 120)
        };
        tab.grid_filter.value = val;
        tab.grid_filter.cursor = tab.grid_filter.value.len();
        tab.rebuild_grid_view_indices();
    }

    pub(crate) fn copy_row_as_sql_insert(&mut self) {
        let is_mssql = self.active_db_kind == DbKind::Mssql;
        let table_hint = self
            .drawer
            .table_schema
            .as_ref()
            .map(|t| t.key())
            .unwrap_or_else(|| "export_rows".into());
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let Some(rs) = tab.active_result_set() else {
            return;
        };
        let row_idx = self
            .v2
            .context_row
            .or(tab.selected_row)
            .unwrap_or(0)
            .min(rs.row_count().saturating_sub(1));
        if rs.row_count() == 0 {
            return;
        }
        let single = zbase_core::project_result_set(rs, &[row_idx]);
        let mut buf = Vec::new();
        if let Err(err) = export_sql_insert(&single, &table_hint, is_mssql, &mut buf) {
            self.notice = Some(NoticeBanner {
                message: err.to_string(),
                tone: StatusTone::Danger,
            });
            return;
        }
        let text = String::from_utf8_lossy(&buf).trim().to_string();
        let _ = zero_ui::clipboard::set_text(&text);
        self.notice = Some(NoticeBanner {
            message: format!("Copied row {} as SQL INSERT.", row_idx + 1),
            tone: StatusTone::Success,
        });
    }

    pub(crate) fn copy_row_as_markdown(&mut self) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let Some(rs) = tab.active_result_set() else {
            return;
        };
        if rs.row_count() == 0 {
            return;
        }
        let row_idx = self
            .v2
            .context_row
            .or(tab.selected_row)
            .unwrap_or(0)
            .min(rs.row_count().saturating_sub(1));
        let single = zbase_core::project_result_set(rs, &[row_idx]);
        let mut buf = Vec::new();
        if export_markdown(&single, &mut buf).is_ok() {
            let text = String::from_utf8_lossy(&buf).trim().to_string();
            let _ = zero_ui::clipboard::set_text(&text);
            self.notice = Some(NoticeBanner {
                message: format!("Copied row {} as Markdown.", row_idx + 1),
                tone: StatusTone::Success,
            });
        }
    }

    pub(crate) fn copy_all_filtered_rows(&mut self) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let Some(rs) = tab.active_result_set() else {
            return;
        };
        let indices = tab.effective_row_indices();
        let count = indices.map(|s| s.len()).unwrap_or_else(|| rs.row_count());
        let tsv = format_tsv_rows(rs, indices, true);
        let _ = zero_ui::clipboard::set_text(&tsv);
        self.notice = Some(NoticeBanner {
            message: format!("Copied {count} row(s) with headers."),
            tone: StatusTone::Success,
        });
    }

    pub(crate) fn sort_context_column_explicit(&mut self, asc: bool) {
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let Some(col) = self.v2.context_col.or_else(|| tab.selected_cell.map(|(_, c)| c)) else {
            return;
        };
        let dir = if asc {
            SortDirection::Asc
        } else {
            SortDirection::Desc
        };
        tab.sort_col = Some((col, dir));
        tab.sorted_indices = tab
            .active_result_set()
            .map(|rs| rs.sorted_row_indices(col, asc));
        tab.rebuild_grid_view_indices();
    }

    pub(crate) fn clear_result_sort(&mut self) {
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.sort_col = None;
            tab.sorted_indices = None;
            tab.rebuild_grid_view_indices();
        }
    }

    pub(crate) fn copy_active_column_name(&mut self) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let Some(rs) = tab.active_result_set() else {
            return;
        };
        let Some(col) = self.v2.context_col.or_else(|| tab.selected_cell.map(|(_, c)| c)) else {
            return;
        };
        if let Some(schema) = rs.columns.get(col) {
            let _ = zero_ui::clipboard::set_text(&schema.name);
            self.notice = Some(NoticeBanner {
                message: format!("Copied column '{}'.", schema.name),
                tone: StatusTone::Success,
            });
        }
    }
}

pub(crate) fn detect_and_format_cell(raw: &str) -> (CellFormatKind, String) {
    let trimmed = raw.trim();
    if (trimmed.starts_with('{') && trimmed.ends_with('}'))
        || (trimmed.starts_with('[') && trimmed.ends_with(']'))
    {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
            if let Ok(pretty) = serde_json::to_string_pretty(&val) {
                return (CellFormatKind::Json, pretty);
            }
        }
    }
    if let Some(pretty_xml) = pretty_format_xml(trimmed) {
        return (CellFormatKind::Xml, pretty_xml);
    }
    (CellFormatKind::Plain, raw.to_string())
}
