use crate::app::state::NoticeBanner;
use crate::app::ZBaseApp;
use serde_json::{Map, Number, Value};
use zbase_core::{CellDisplay, ColumnSchema, ColumnType, ResultSet, VirtualGridSource};
use zero_ui::StatusTone;

#[derive(Debug, Clone, Default)]
pub struct GridColumnPrefs {
    pub pinned: Vec<usize>,
    pub hidden: Vec<usize>,
    pub picker_open: bool,
}

impl GridColumnPrefs {
    pub fn is_pinned(&self, col: usize) -> bool {
        self.pinned.contains(&col)
    }

    pub fn is_hidden(&self, col: usize) -> bool {
        self.hidden.contains(&col)
    }

    pub fn toggle_pin(&mut self, col: usize) {
        if let Some(pos) = self.pinned.iter().position(|&c| c == col) {
            self.pinned.remove(pos);
        } else {
            self.pinned.push(col);
            self.hidden.retain(|&c| c != col);
        }
    }

    pub fn toggle_hide(&mut self, col: usize, total_cols: usize) -> bool {
        if let Some(pos) = self.hidden.iter().position(|&c| c == col) {
            self.hidden.remove(pos);
            return true;
        }
        let currently_visible = (0..total_cols).filter(|c| !self.hidden.contains(c)).count();
        if currently_visible <= 1 {
            return false;
        }
        self.hidden.push(col);
        self.pinned.retain(|&c| c != col);
        true
    }

    pub fn reset(&mut self) {
        self.pinned.clear();
        self.hidden.clear();
    }

    pub fn resolve_display_col(&self, disp_col: usize, total_cols: usize) -> usize {
        let order = effective_column_order(total_cols, self);
        order.get(disp_col).copied().unwrap_or(disp_col)
    }
}

pub fn effective_column_order(total_cols: usize, prefs: &GridColumnPrefs) -> Vec<usize> {
    if total_cols == 0 {
        return Vec::new();
    }
    if prefs.pinned.is_empty() && prefs.hidden.is_empty() {
        return (0..total_cols).collect();
    }
    let mut order = Vec::with_capacity(total_cols);
    for &c in &prefs.pinned {
        if c < total_cols && !prefs.hidden.contains(&c) && !order.contains(&c) {
            order.push(c);
        }
    }
    for c in 0..total_cols {
        if !prefs.hidden.contains(&c) && !order.contains(&c) {
            order.push(c);
        }
    }
    if order.is_empty() {
        order.push(0);
    }
    order
}

fn format_sql_in_literal(text: &str, col_type: ColumnType) -> String {
    match col_type {
        ColumnType::Int64 | ColumnType::Float64 => {
            if text.trim().parse::<f64>().is_ok() {
                text.trim().to_string()
            } else {
                format!("'{}'", text.replace('\'', "''"))
            }
        }
        ColumnType::Bool => {
            let low = text.trim().to_ascii_lowercase();
            if matches!(low.as_str(), "true" | "1") {
                "1".to_string()
            } else {
                "0".to_string()
            }
        }
        _ => format!("'{}'", text.replace('\'', "''")),
    }
}

fn csv_escape_field(val: &str) -> String {
    if val.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", val.replace('"', "\"\""))
    } else {
        val.to_string()
    }
}

fn cell_to_json_value(rs: &ResultSet, row: usize, col: usize) -> Value {
    if rs.is_null(row, col) {
        return Value::Null;
    }
    let txt = rs.format_cell(row, col);
    match rs.columns[col].col_type {
        ColumnType::Int64 => txt
            .trim()
            .parse::<i64>()
            .map(|n| Value::Number(Number::from(n)))
            .unwrap_or_else(|_| Value::String(txt.into_owned())),
        ColumnType::Float64 => txt
            .trim()
            .parse::<f64>()
            .ok()
            .and_then(Number::from_f64)
            .map(Value::Number)
            .unwrap_or_else(|| Value::String(txt.into_owned())),
        ColumnType::Bool => Value::Bool(matches!(txt.trim(), "true" | "TRUE" | "1")),
        _ => Value::String(txt.into_owned()),
    }
}

fn vs_cell_to_json_value(vs: &VirtualGridSource, schema: &ColumnSchema, row: u64, col: usize) -> Value {
    let CellDisplay::Loaded { text, is_null } = vs.cell_single_line(row, col, 4096) else {
        return Value::Null;
    };
    if is_null {
        return Value::Null;
    }
    match schema.col_type {
        ColumnType::Int64 => text
            .trim()
            .parse::<i64>()
            .map(|n| Value::Number(Number::from(n)))
            .unwrap_or(Value::String(text)),
        ColumnType::Float64 => text
            .trim()
            .parse::<f64>()
            .ok()
            .and_then(Number::from_f64)
            .map(Value::Number)
            .unwrap_or(Value::String(text)),
        ColumnType::Bool => Value::Bool(matches!(text.trim(), "true" | "TRUE" | "1")),
        _ => Value::String(text),
    }
}

impl ZBaseApp {
    fn resolve_target_real_col(&self) -> Option<usize> {
        let tab = self.tabs.get(self.active_tab)?;
        self.v2
            .context_col
            .or_else(|| tab.selected_cell.map(|(_, c)| c))
    }

    pub(crate) fn toggle_pin_column(&mut self, explicit_col: Option<usize>) {
        let Some(col) = explicit_col.or_else(|| self.resolve_target_real_col()) else {
            return;
        };
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let total_cols = tab.active_columns().len();
        if col >= total_cols {
            return;
        }
        tab.grid_col_prefs.toggle_pin(col);
        tab.scroll_col = 0;
        let pinned = tab.grid_col_prefs.is_pinned(col);
        let col_name = tab
            .active_columns()
            .get(col)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| format!("col_{col}"));
        self.notice = Some(NoticeBanner {
            message: format!(
                "{} column '{col_name}'.",
                if pinned { "Pinned" } else { "Unpinned" }
            ),
            tone: StatusTone::Info,
        });
    }

    pub(crate) fn toggle_hide_column(&mut self, explicit_col: Option<usize>) {
        let Some(col) = explicit_col.or_else(|| self.resolve_target_real_col()) else {
            return;
        };
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let total_cols = tab.active_columns().len();
        if col >= total_cols {
            return;
        }
        if !tab.grid_col_prefs.toggle_hide(col, total_cols) {
            self.notice = Some(NoticeBanner {
                message: "Cannot hide the last visible column.".into(),
                tone: StatusTone::Warning,
            });
            return;
        }
        tab.scroll_col = 0;
        let col_name = tab
            .active_columns()
            .get(col)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| format!("col_{col}"));
        self.notice = Some(NoticeBanner {
            message: format!("Toggled visibility for column '{col_name}'."),
            tone: StatusTone::Info,
        });
    }

    pub(crate) fn reset_grid_columns(&mut self) {
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.grid_col_prefs.reset();
            tab.scroll_col = 0;
        }
        self.notice = Some(NoticeBanner {
            message: "Reset pinned and hidden columns.".into(),
            tone: StatusTone::Success,
        });
    }

    pub(crate) fn toggle_column_picker(&mut self) {
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.grid_col_prefs.picker_open = !tab.grid_col_prefs.picker_open;
        }
    }

    pub(crate) fn copy_column_as_sql_in(&mut self) {
        let Some(col) = self.resolve_target_real_col() else {
            return;
        };
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let mut literals = Vec::new();
        let cap = 10_000usize;
        if let Some(ref vs) = tab.virtual_source {
            let cols = vs.columns();
            let Some(schema) = cols.get(col) else {
                return;
            };
            let total = tab.effective_row_count_u64().min(cap as u64);
            for d in 0..total {
                let actual = tab.map_display_to_actual_row(d).unwrap_or(d);
                if let CellDisplay::Loaded { text, is_null } = vs.cell_single_line(actual, col, 4096) {
                    if !is_null {
                        let lit = format_sql_in_literal(&text, schema.col_type);
                        if !literals.contains(&lit) {
                            literals.push(lit);
                        }
                    }
                }
            }
        } else if let Some(rs) = tab.active_result_set() {
            let Some(schema) = rs.columns.get(col) else {
                return;
            };
            let count = tab.effective_row_count().min(cap);
            for d in 0..count {
                let actual = tab
                    .map_display_to_actual_row(d as u64)
                    .and_then(|r| usize::try_from(r).ok())
                    .unwrap_or(d);
                if actual < rs.row_count() && !rs.is_null(actual, col) {
                    let txt = rs.format_cell(actual, col);
                    let lit = format_sql_in_literal(&txt, schema.col_type);
                    if !literals.contains(&lit) {
                        literals.push(lit);
                    }
                }
            }
        }
        let sql_in = format!("IN ({})", literals.join(", "));
        let _ = zero_ui::clipboard::set_text(&sql_in);
        self.notice = Some(NoticeBanner {
            message: format!("Copied {} distinct value(s) as SQL IN (...).", literals.len()),
            tone: StatusTone::Success,
        });
    }

    pub(crate) fn copy_selected_row_as_json(&mut self) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let row_u64 = self
            .v2
            .context_row
            .map(|r| r as u64)
            .or(tab.selected_row)
            .unwrap_or(0);
        let mut map = Map::new();
        if let Some(ref vs) = tab.virtual_source {
            let total = vs.total_rows();
            if total == 0 {
                return;
            }
            let r = row_u64.min(total - 1);
            let cols = vs.columns();
            for (c, schema) in cols.iter().enumerate() {
                map.insert(schema.name.clone(), vs_cell_to_json_value(vs, schema, r, c));
            }
        } else if let Some(rs) = tab.active_result_set() {
            if rs.row_count() == 0 {
                return;
            }
            let r = usize::try_from(row_u64)
                .unwrap_or(usize::MAX)
                .min(rs.row_count() - 1);
            for (c, schema) in rs.columns.iter().enumerate() {
                map.insert(schema.name.clone(), cell_to_json_value(rs, r, c));
            }
        } else {
            return;
        }
        if let Ok(pretty) = serde_json::to_string_pretty(&Value::Object(map)) {
            let _ = zero_ui::clipboard::set_text(&pretty);
            self.notice = Some(NoticeBanner {
                message: format!("Copied row {} as JSON.", row_u64 + 1),
                tone: StatusTone::Success,
            });
        }
    }

    pub(crate) fn copy_selected_row_as_csv(&mut self) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let row_u64 = self
            .v2
            .context_row
            .map(|r| r as u64)
            .or(tab.selected_row)
            .unwrap_or(0);
        let (headers, values): (Vec<String>, Vec<String>) = if let Some(ref vs) = tab.virtual_source {
            let total = vs.total_rows();
            if total == 0 {
                return;
            }
            let r = row_u64.min(total - 1);
            let cols = vs.columns();
            let h = cols.iter().map(|c| csv_escape_field(&c.name)).collect();
            let v = (0..cols.len())
                .map(|c| match vs.cell_single_line(r, c, 4096) {
                    CellDisplay::Loaded { text, is_null } if !is_null => csv_escape_field(&text),
                    _ => String::new(),
                })
                .collect();
            (h, v)
        } else if let Some(rs) = tab.active_result_set() {
            if rs.row_count() == 0 {
                return;
            }
            let r = usize::try_from(row_u64)
                .unwrap_or(usize::MAX)
                .min(rs.row_count() - 1);
            let h = rs.columns.iter().map(|c| csv_escape_field(&c.name)).collect();
            let v = (0..rs.column_count())
                .map(|c| {
                    if rs.is_null(r, c) {
                        String::new()
                    } else {
                        csv_escape_field(&rs.format_cell(r, c))
                    }
                })
                .collect();
            (h, v)
        } else {
            return;
        };
        let csv = format!("{}\n{}", headers.join(","), values.join(","));
        let _ = zero_ui::clipboard::set_text(&csv);
        self.notice = Some(NoticeBanner {
            message: format!("Copied row {} as CSV.", row_u64 + 1),
            tone: StatusTone::Success,
        });
    }
}
