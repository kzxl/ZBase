pub mod bars;

use crate::app::command::AppCommand;
use crate::app::grid_ops::{effective_col_widths_for_cols, GRID_ROW_H};
use crate::app::state::QueryTabState;
use crate::app::v4::grid_ext::{effective_column_order, GridColumnPrefs};
use crate::app::ZBaseApp;
use bars::{render_cell_preview, render_virtual_cell_preview};
use zbase_core::{CellDisplay, ColumnSchema, ColumnType, ResultSet, VirtualGridSource};
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_virtual_grid, ActionId, Element, TextAlign,
    UiContext, VirtualCellDisplay, VirtualGridActions, VirtualGridColumn, VirtualGridViewState,
    VirtualTableDataSource,
};

fn schema_to_virtual_cols(
    cols: &[ColumnSchema],
    widths: &[f32],
    order: &[usize],
    prefs: &GridColumnPrefs,
) -> Vec<VirtualGridColumn> {
    order
        .iter()
        .filter_map(|&real_col| cols.get(real_col).map(|s| (real_col, s)))
        .map(|(real_col, s)| {
            let is_numeric = matches!(s.col_type, ColumnType::Int64 | ColumnType::Float64);
            let title = if prefs.is_pinned(real_col) {
                format!("{} [PIN]", s.name)
            } else {
                s.name.clone()
            };
            VirtualGridColumn {
                title,
                width: widths.get(real_col).copied(),
                mono: is_numeric || matches!(s.col_type, ColumnType::Bool),
                align: if is_numeric {
                    TextAlign::Right
                } else {
                    TextAlign::Left
                },
                is_numeric,
            }
        })
        .collect()
}

struct ResultSetGridAdapter<'a> {
    rs: &'a ResultSet,
    widths: &'a [f32],
    order: Vec<usize>,
    prefs: &'a GridColumnPrefs,
}

impl VirtualTableDataSource for ResultSetGridAdapter<'_> {
    fn columns(&self) -> Vec<VirtualGridColumn> {
        schema_to_virtual_cols(&self.rs.columns, self.widths, &self.order, self.prefs)
    }

    fn total_rows(&self) -> u64 {
        self.rs.row_count() as u64
    }

    fn cell_display(&self, row: u64, col: usize, max_chars: usize) -> VirtualCellDisplay {
        let r = row as usize;
        let real_col = self.order.get(col).copied().unwrap_or(col);
        let is_null = self.rs.is_null(r, real_col);
        let text = if is_null {
            "NULL".to_string()
        } else {
            self.rs.format_cell_single_line(r, real_col, max_chars)
        };
        VirtualCellDisplay::Loaded { text, is_null }
    }
}

struct VirtualGridSourceAdapter<'a> {
    vs: &'a VirtualGridSource,
    cols: Vec<ColumnSchema>,
    widths: &'a [f32],
    order: Vec<usize>,
    prefs: &'a GridColumnPrefs,
}

impl VirtualTableDataSource for VirtualGridSourceAdapter<'_> {
    fn columns(&self) -> Vec<VirtualGridColumn> {
        schema_to_virtual_cols(&self.cols, self.widths, &self.order, self.prefs)
    }

    fn total_rows(&self) -> u64 {
        self.vs.total_rows()
    }

    fn cell_display(&self, row: u64, col: usize, max_chars: usize) -> VirtualCellDisplay {
        let real_col = self.order.get(col).copied().unwrap_or(col);
        match self.vs.cell_single_line(row, real_col, max_chars) {
            CellDisplay::Loaded { text, is_null } => VirtualCellDisplay::Loaded { text, is_null },
            CellDisplay::Loading => VirtualCellDisplay::Loading,
        }
    }

    fn mode_badge(&self) -> Option<&str> {
        Some(self.vs.mode_label())
    }
}

fn act_sort_col(c: usize) -> ActionId {
    AppCommand::SortResultCol(c).to_id()
}
fn act_resize_col(c: usize) -> ActionId {
    AppCommand::ResizeResultCol(c).to_id()
}
fn act_select_row(r: usize) -> ActionId {
    AppCommand::SelectResultRow(r).to_id()
}
fn act_select_cell(r: usize, c: usize) -> ActionId {
    AppCommand::SelectResultCell(r, c).to_id()
}

fn grid_actions() -> VirtualGridActions {
    VirtualGridActions {
        sort_col: act_sort_col,
        resize_col: act_resize_col,
        select_row: act_select_row,
        select_cell: act_select_cell,
        vscroll_track: AppCommand::ResultScrollTrack.to_id(),
        hscroll_track: AppCommand::ResultHScrollTrack.to_id(),
        hscroll_left: AppCommand::ResultHScrollLeft.to_id(),
        hscroll_right: AppCommand::ResultHScrollRight.to_id(),
        stop_streaming: Some(AppCommand::StopStreamingQuery.to_id()),
        clear_filter: Some(AppCommand::ClearGridFilter.to_id()),
    }
}

pub fn view_result_grid(
    rs: &ResultSet,
    active: &QueryTabState,
    vis_rows: usize,
    ctx: &UiContext,
    app: &ZBaseApp,
) -> Element {
    let widths = effective_col_widths_for_cols(&rs.columns, active);
    let total_cols = rs.columns.len();
    let order = effective_column_order(total_cols, &active.grid_col_prefs);
    let disp_widths: Vec<f32> = order
        .iter()
        .map(|&c| widths.get(c).copied().unwrap_or(120.0))
        .collect();
    let disp_sort = active.sort_col.and_then(|(real_c, dir)| {
        order.iter().position(|&c| c == real_c).map(|d| (d, dir))
    });
    let disp_cell = active.selected_cell.and_then(|(r, real_c)| {
        order.iter().position(|&c| c == real_c).map(|d| (r, d))
    });
    let preview_bar = active.selected_cell.and_then(|(sel_r, sel_c)| {
        let sel_usize = usize::try_from(sel_r).unwrap_or(usize::MAX);
        (sel_usize < rs.row_count() && sel_c < total_cols).then(|| {
            let quick_stats = active
                .cached_quick_stats
                .as_ref()
                .and_then(|(c, st)| (*c == sel_c).then_some(st.as_ref()).flatten());
            render_cell_preview(rs, sel_usize, sel_c, quick_stats, &ctx.theme)
        })
    });
    let adapter = ResultSetGridAdapter {
        rs,
        widths: &widths,
        order,
        prefs: &active.grid_col_prefs,
    };
    let state = VirtualGridViewState {
        scroll_row: active.scroll_row,
        scroll_col: active.scroll_col,
        visible_rows: vis_rows,
        row_height: GRID_ROW_H,
        viewport_width: app.result_grid_viewport_width(ctx.window_size.0),
        col_widths: &disp_widths,
        visible_total: active.effective_row_count_u64(),
        is_filtered: active.filtered_indices.is_some(),
        streaming: false,
        busy_label: None,
        sort_col: disp_sort,
        selected_row: active.selected_row,
        selected_cell: disp_cell,
        clear_filter_label: app.tr().clear_filter,
    };
    let grid = z_virtual_grid(
        &adapter,
        &state,
        &grid_actions(),
        |d| active.map_display_to_actual_row(d).unwrap_or(d),
        preview_bar,
        &ctx.theme,
    );
    wrap_with_column_picker(grid, &rs.columns, active, ctx)
}

pub fn view_virtual_grid(
    vs: &VirtualGridSource,
    active: &QueryTabState,
    vis_rows: usize,
    ctx: &UiContext,
    app: &ZBaseApp,
) -> Element {
    let cols = vs.columns();
    let widths = effective_col_widths_for_cols(&cols, active);
    let total_rows = vs.total_rows();
    let total_cols = cols.len();
    let order = effective_column_order(total_cols, &active.grid_col_prefs);
    let disp_widths: Vec<f32> = order
        .iter()
        .map(|&c| widths.get(c).copied().unwrap_or(120.0))
        .collect();
    let disp_sort = active.sort_col.and_then(|(real_c, dir)| {
        order.iter().position(|&c| c == real_c).map(|d| (d, dir))
    });
    let disp_cell = active.selected_cell.and_then(|(r, real_c)| {
        order.iter().position(|&c| c == real_c).map(|d| (r, d))
    });
    let preview_bar = active.selected_cell.and_then(|(sel_r, sel_c)| {
        (sel_r < total_rows && sel_c < total_cols).then(|| {
            let quick_stats = active
                .cached_quick_stats
                .as_ref()
                .and_then(|(c, st)| (*c == sel_c).then_some(st.as_ref()).flatten());
            render_virtual_cell_preview(
                vs,
                &cols[sel_c].name,
                sel_r,
                sel_c,
                quick_stats,
                &ctx.theme,
            )
        })
    });
    let is_filtered = active.virtual_filtered_rows.is_some()
        || active.filtered_indices.is_some()
        || (matches!(vs, VirtualGridSource::RemotePaged(_))
            && !active.grid_filter.value.trim().is_empty());
    let picker_cols = cols.clone();
    let adapter = VirtualGridSourceAdapter {
        vs,
        cols,
        widths: &widths,
        order,
        prefs: &active.grid_col_prefs,
    };
    let state = VirtualGridViewState {
        scroll_row: active.scroll_row,
        scroll_col: active.scroll_col,
        visible_rows: vis_rows,
        row_height: GRID_ROW_H,
        viewport_width: app.result_grid_viewport_width(ctx.window_size.0),
        col_widths: &disp_widths,
        visible_total: active.effective_row_count_u64(),
        is_filtered,
        streaming: active.virtual_streaming,
        busy_label: active.virtual_busy_label.as_deref(),
        sort_col: disp_sort,
        selected_row: active.selected_row,
        selected_cell: disp_cell,
        clear_filter_label: app.tr().clear_filter,
    };
    let grid = z_virtual_grid(
        &adapter,
        &state,
        &grid_actions(),
        |d| active.map_display_to_actual_row(d).unwrap_or(d),
        preview_bar,
        &ctx.theme,
    );
    wrap_with_column_picker(grid, &picker_cols, active, ctx)
}

fn wrap_with_column_picker(
    grid: Element,
    cols: &[ColumnSchema],
    active: &QueryTabState,
    ctx: &UiContext,
) -> Element {
    if !active.grid_col_prefs.picker_open || cols.is_empty() {
        return grid;
    }
    let t = &ctx.theme;
    let mut chips = row()
        .w_full()
        .p(6.0)
        .gap(6.0)
        .items_center()
        .rounded(6.0)
        .bg(t.bg_card)
        .border(1.0, t.border_default)
        .clip()
        .child(
            text("Columns:")
                .font_size(11.0)
                .bold()
                .color(t.text_secondary),
        );
    for (idx, c) in cols.iter().take(12).enumerate() {
        let pinned = active.grid_col_prefs.is_pinned(idx);
        let hidden = active.grid_col_prefs.is_hidden(idx);
        let tag = if hidden {
            format!("{} (off)", c.name)
        } else if pinned {
            format!("{} [PIN]", c.name)
        } else {
            c.name.clone()
        };
        chips = chips.child(
            box_el()
                .px(4.0)
                .py(2.0)
                .rounded(4.0)
                .bg(t.bg_input)
                .border(
                    1.0,
                    if pinned {
                        t.primary_accent
                    } else {
                        t.border_subtle
                    },
                )
                .child(
                    row()
                        .gap(4.0)
                        .items_center()
                        .child(z_button_ghost(&tag, AppCommand::ToggleHideColumn(idx).to_id(), t))
                        .child(z_button_ghost("Pin", AppCommand::TogglePinColumn(idx).to_id(), t)),
                ),
        );
    }
    chips = chips
        .child(spacer())
        .child(z_button_ghost(
            "Reset",
            AppCommand::ResetGridColumns.to_id(),
            t,
        ))
        .child(z_button_ghost(
            "Done",
            AppCommand::ToggleColumnPicker.to_id(),
            t,
        ));
    col().w_full().flex_1().min_h(0.0).gap(4.0).child(chips).child(grid)
}
