pub mod bars;

use crate::app::command::AppCommand;
use crate::app::grid_ops::{
    dynamic_gutter_width, effective_col_widths_for_cols, GRID_ROW_H, VSCROLL_W,
};
use crate::app::state::QueryTabState;
use crate::app::ZBaseApp;
use bars::{
    format_u64_commas, render_cell_preview, render_footer, render_hscroll,
    render_virtual_cell_preview, render_vscroll,
};
use zbase_core::{CellDisplay, ColumnSchema, ColumnType, ResultSet, VirtualGridSource};
use zero_ui::{
    box_el, col, row, text, z_empty_state, z_icon, z_skeleton_rows, Color, CursorKind, Element,
    SortDirection, UiContext, ZIcon, ZTheme,
};

pub fn view_result_grid(
    rs: &ResultSet,
    active: &QueryTabState,
    vis_rows: usize,
    ctx: &UiContext,
    app: &ZBaseApp,
) -> Element {
    let t = &ctx.theme;
    let total_rows = rs.row_count() as u64;
    let visible_total = active.effective_row_count_u64();
    let is_filtered = active.filtered_indices.is_some();
    let cols = &rs.columns;
    let total_cols = cols.len();
    let max_start_row = visible_total.saturating_sub(vis_rows as u64);
    let start_row = active.scroll_row.min(max_start_row);
    let end_row = start_row.saturating_add(vis_rows as u64).min(visible_total);
    let has_vscroll = visible_total > vis_rows as u64 && vis_rows > 0;
    let gutter_w = dynamic_gutter_width(visible_total);

    let widths = effective_col_widths_for_cols(cols, active);
    let (start_col, end_col) =
        app.visible_col_range_for_cols(cols, active, ctx.window_size.0, has_vscroll);
    let has_hscroll = end_col.saturating_sub(start_col) < total_cols || active.scroll_col > 0;

    let header = render_header(
        cols,
        gutter_w,
        active,
        &widths,
        start_col,
        end_col,
        has_vscroll,
        t,
    );

    let mut body = col().flex_1().min_w(0.0).clip();
    if total_rows == 0 {
        body = body.p(12.0).child(z_empty_state(
            "No records",
            "Query returned 0 rows.",
            None,
            t,
        ));
    } else if visible_total == 0 {
        body = body.p(12.0).child(z_empty_state(
            "No matching rows",
            "No rows match the current filter.",
            Some((app.tr().clear_filter, AppCommand::ClearGridFilter.to_id())),
            t,
        ));
    } else {
        for (vis_row, display_idx) in (start_row..end_row).enumerate() {
            let actual_u64 = active.map_display_to_actual_row(display_idx).unwrap_or(display_idx);
            let actual_idx = usize::try_from(actual_u64)
                .unwrap_or(usize::MAX)
                .min(rs.row_count().saturating_sub(1));
            body = body.child(render_data_row(
                rs,
                active,
                &widths,
                gutter_w,
                vis_row,
                display_idx,
                actual_u64,
                actual_idx,
                start_col,
                end_col,
                t,
            ));
        }
    }

    let mut body_wrap = row().w_full().flex_1().min_h(0.0).clip().child(body);
    if has_vscroll {
        body_wrap =
            body_wrap.child(render_vscroll(visible_total, vis_rows, start_row, max_start_row, t));
    }

    let mut grid = col()
        .w_full()
        .flex_1()
        .min_h(0.0)
        .rounded(8.0)
        .bg(t.bg_card)
        .border(1.0, t.border_default)
        .clip()
        .child(header)
        .child(body_wrap);

    if has_hscroll {
        grid = grid.child(render_hscroll(
            total_cols,
            start_col,
            end_col,
            app.result_grid_viewport_width(ctx.window_size.0),
            t,
        ));
    }

    if let Some((sel_r, sel_c)) = active.selected_cell {
        let sel_usize = usize::try_from(sel_r).unwrap_or(usize::MAX);
        if sel_usize < rs.row_count() && sel_c < total_cols {
            let quick_stats = active
                .cached_quick_stats
                .as_ref()
                .and_then(|(c, st)| (*c == sel_c).then_some(st.as_ref()).flatten());
            grid = grid.child(render_cell_preview(rs, sel_usize, sel_c, quick_stats, t));
        }
    }

    grid.child(render_footer(
        total_rows,
        visible_total,
        is_filtered,
        start_row,
        end_row,
        total_cols,
        start_col,
        end_col,
        has_hscroll,
        None,
        None,
        false,
        t,
    ))
}

pub fn view_virtual_grid(
    vs: &VirtualGridSource,
    active: &QueryTabState,
    vis_rows: usize,
    ctx: &UiContext,
    app: &ZBaseApp,
) -> Element {
    let t = &ctx.theme;
    let cols = vs.columns();
    if cols.is_empty() && active.virtual_streaming {
        return z_skeleton_rows(6, t);
    }
    let total_rows = vs.total_rows();
    let visible_total = active.effective_row_count_u64();
    let is_filtered = active.virtual_filtered_rows.is_some()
        || active.filtered_indices.is_some()
        || (matches!(vs, VirtualGridSource::RemotePaged(_))
            && !active.grid_filter.value.trim().is_empty());
    let total_cols = cols.len();
    let max_start_row = visible_total.saturating_sub(vis_rows as u64);
    let start_row = active.scroll_row.min(max_start_row);
    let end_row = start_row.saturating_add(vis_rows as u64).min(visible_total);
    let has_vscroll = visible_total > vis_rows as u64 && vis_rows > 0;
    let gutter_w = dynamic_gutter_width(visible_total);

    let widths = effective_col_widths_for_cols(&cols, active);
    let (start_col, end_col) =
        app.visible_col_range_for_cols(&cols, active, ctx.window_size.0, has_vscroll);
    let has_hscroll = end_col.saturating_sub(start_col) < total_cols || active.scroll_col > 0;

    let header = render_header(
        &cols,
        gutter_w,
        active,
        &widths,
        start_col,
        end_col,
        has_vscroll,
        t,
    );

    let mut body = col().flex_1().min_w(0.0).clip();
    if total_rows == 0 {
        body = body.p(12.0).child(z_empty_state(
            if active.virtual_streaming {
                "Streaming..."
            } else {
                "No records"
            },
            if active.virtual_streaming {
                "Waiting for first streamed chunk."
            } else {
                "Query returned 0 rows."
            },
            None,
            t,
        ));
    } else if visible_total == 0 {
        body = body.p(12.0).child(z_empty_state(
            "No matching rows",
            "No rows match the current filter.",
            Some((app.tr().clear_filter, AppCommand::ClearGridFilter.to_id())),
            t,
        ));
    } else {
        for (vis_row, display_idx) in (start_row..end_row).enumerate() {
            let actual_idx = active.map_display_to_actual_row(display_idx).unwrap_or(display_idx);
            body = body.child(render_virtual_data_row(
                vs,
                &cols,
                active,
                &widths,
                gutter_w,
                vis_row,
                display_idx,
                actual_idx,
                start_col,
                end_col,
                t,
            ));
        }
    }

    let mut body_wrap = row().w_full().flex_1().min_h(0.0).clip().child(body);
    if has_vscroll {
        body_wrap =
            body_wrap.child(render_vscroll(visible_total, vis_rows, start_row, max_start_row, t));
    }

    let mut grid = col()
        .w_full()
        .flex_1()
        .min_h(0.0)
        .rounded(8.0)
        .bg(t.bg_card)
        .border(1.0, t.border_default)
        .clip()
        .child(header)
        .child(body_wrap);

    if has_hscroll {
        grid = grid.child(render_hscroll(
            total_cols,
            start_col,
            end_col,
            app.result_grid_viewport_width(ctx.window_size.0),
            t,
        ));
    }

    if let Some((sel_r, sel_c)) = active.selected_cell {
        if sel_r < total_rows && sel_c < total_cols {
            let quick_stats = active
                .cached_quick_stats
                .as_ref()
                .and_then(|(c, st)| (*c == sel_c).then_some(st.as_ref()).flatten());
            grid = grid.child(render_virtual_cell_preview(
                vs,
                &cols[sel_c].name,
                sel_r,
                sel_c,
                quick_stats,
                t,
            ));
        }
    }

    grid.child(render_footer(
        total_rows,
        visible_total,
        is_filtered,
        start_row,
        end_row,
        total_cols,
        start_col,
        end_col,
        has_hscroll,
        Some(vs.mode_label()),
        active.virtual_busy_label.as_deref(),
        active.virtual_streaming,
        t,
    ))
}

#[allow(clippy::too_many_arguments)]
fn render_header(
    cols: &[ColumnSchema],
    gutter_w: f32,
    active: &QueryTabState,
    widths: &[f32],
    start_col: usize,
    end_col: usize,
    has_vscroll: bool,
    t: &ZTheme,
) -> Element {
    let mut header = row()
        .w_full()
        .h(26.0)
        .bg(t.bg_input)
        .border_bottom(1.0, t.border_default)
        .items_center()
        .clip()
        .child(
            box_el()
                .w(gutter_w)
                .h_full()
                .no_shrink()
                .border_right(1.0, t.border_default)
                .items_center()
                .justify_center()
                .child(text("#").font_size(11.0).bold().mono().color(t.text_muted)),
        );

    for (c, schema) in cols.iter().enumerate().take(end_col).skip(start_col) {
        let col_w = widths.get(c).copied().unwrap_or(120.0);
        let numeric = matches!(schema.col_type, ColumnType::Int64 | ColumnType::Float64);
        let sorted = active.sort_col.filter(|(sc, _)| *sc == c);
        let title_el = text(&schema.name)
            .font_size(11.5)
            .bold()
            .h(16.0)
            .truncate()
            .flex_1()
            .min_w(0.0)
            .when(numeric, |el| el.mono().text_right())
            .when(!numeric, |el| el.text_left())
            .color(if sorted.is_some() {
                t.primary_accent
            } else {
                t.text_secondary
            });

        let mut title_btn = row()
            .flex_1()
            .min_w(0.0)
            .h_full()
            .px(6.0)
            .gap(4.0)
            .items_center()
            .hover_bg(t.bg_hover)
            .active_bg(t.bg_active)
            .cursor(CursorKind::Pointer)
            .on_click(AppCommand::SortResultCol(c).to_id())
            .child(title_el);

        if let Some((_, dir)) = sorted {
            title_btn = title_btn.child(z_icon(
                match dir {
                    SortDirection::Asc => ZIcon::ChevronUp,
                    SortDirection::Desc => ZIcon::ChevronDown,
                },
                10.0,
                t.primary_accent,
            ));
        }

        let resize_handle = box_el()
            .w(4.0)
            .h_full()
            .no_shrink()
            .hover_bg(t.primary_accent.with_alpha(0.45))
            .cursor(CursorKind::EwResize)
            .on_drag(AppCommand::ResizeResultCol(c).to_id());

        header = header.child(
            row()
                .w(col_w)
                .h_full()
                .no_shrink()
                .clip()
                .border_right(1.0, t.border_subtle)
                .items_center()
                .child(title_btn)
                .child(resize_handle),
        );
    }

    if has_vscroll {
        header = header.child(box_el().w(VSCROLL_W).h_full().no_shrink().bg(t.bg_input));
    }
    header
}

#[allow(clippy::too_many_arguments)]
fn render_data_row(
    rs: &ResultSet,
    active: &QueryTabState,
    widths: &[f32],
    gutter_w: f32,
    vis_row: usize,
    display_idx: u64,
    actual_u64: u64,
    actual_idx: usize,
    start_col: usize,
    end_col: usize,
    t: &ZTheme,
) -> Element {
    let row_selected = active.selected_row == Some(actual_u64);
    let striped = display_idx % 2 == 1;
    let mut r = render_row_shell(
        gutter_w,
        vis_row,
        display_idx,
        row_selected,
        striped,
        active.selected_cell.is_none(),
        t,
    );
    let null_bg = t.warning.with_alpha(if t.is_dark { 0.10 } else { 0.18 });

    for (vis_col, c) in (start_col..end_col).enumerate() {
        let col_w = widths.get(c).copied().unwrap_or(120.0);
        let is_null = rs.is_null(actual_idx, c);
        let is_cell_active = active.selected_cell == Some((actual_u64, c));
        let col_type = rs.columns[c].col_type;
        let cell_text = if is_null {
            "NULL".to_string()
        } else {
            rs.format_cell_single_line(actual_idx, c, 140)
        };
        let content = render_loaded_cell_text(col_type, cell_text, is_null, is_cell_active, t);
        r = r.child(wrap_grid_cell(
            col_w,
            vis_row,
            vis_col,
            is_cell_active,
            is_null,
            null_bg,
            content,
            t,
        ));
    }
    r
}

#[allow(clippy::too_many_arguments)]
fn render_virtual_data_row(
    vs: &VirtualGridSource,
    cols: &[ColumnSchema],
    active: &QueryTabState,
    widths: &[f32],
    gutter_w: f32,
    vis_row: usize,
    display_idx: u64,
    actual_idx: u64,
    start_col: usize,
    end_col: usize,
    t: &ZTheme,
) -> Element {
    let row_selected = active.selected_row == Some(actual_idx);
    let striped = display_idx % 2 == 1;
    let mut r = render_row_shell(
        gutter_w,
        vis_row,
        display_idx,
        row_selected,
        striped,
        active.selected_cell.is_none(),
        t,
    );
    let null_bg = t.warning.with_alpha(if t.is_dark { 0.10 } else { 0.18 });

    for (vis_col, c) in (start_col..end_col).enumerate() {
        let col_w = widths.get(c).copied().unwrap_or(120.0);
        let is_cell_active = active.selected_cell == Some((actual_idx, c));
        let col_type = cols[c].col_type;
        match vs.cell_single_line(actual_idx, c, 140) {
            CellDisplay::Loading => {
                let skeleton = box_el().w(44.0).h(10.0).rounded(3.0).bg(t.border_subtle);
                r = r.child(wrap_grid_cell(
                    col_w,
                    vis_row,
                    vis_col,
                    is_cell_active,
                    false,
                    null_bg,
                    skeleton,
                    t,
                ));
            }
            CellDisplay::Loaded {
                text: cell_text,
                is_null,
            } => {
                let content =
                    render_loaded_cell_text(col_type, cell_text, is_null, is_cell_active, t);
                r = r.child(wrap_grid_cell(
                    col_w,
                    vis_row,
                    vis_col,
                    is_cell_active,
                    is_null,
                    null_bg,
                    content,
                    t,
                ));
            }
        }
    }
    r
}

fn render_row_shell(
    gutter_w: f32,
    vis_row: usize,
    display_idx: u64,
    row_selected: bool,
    striped: bool,
    no_cell_selected: bool,
    t: &ZTheme,
) -> Element {
    let row_bg = if row_selected && no_cell_selected {
        t.selection_bg
    } else if striped {
        t.bg_input
    } else {
        t.bg_card
    };

    let gutter = row()
        .w(gutter_w)
        .h_full()
        .px(5.0)
        .no_shrink()
        .border_right(1.0, t.border_default)
        .bg(if row_selected {
            t.selection_bg
        } else {
            t.bg_input
        })
        .hover_bg(t.bg_hover)
        .cursor(CursorKind::Pointer)
        .items_center()
        .on_click(AppCommand::SelectResultRow(vis_row).to_id())
        .child(
            text(format_u64_commas(display_idx + 1))
                .font_size(11.0)
                .mono()
                .w_full()
                .min_w(0.0)
                .h(15.0)
                .truncate()
                .text_right()
                .color(if row_selected {
                    t.primary_accent
                } else {
                    t.text_muted
                }),
        );

    row()
        .w_full()
        .h(GRID_ROW_H)
        .bg(row_bg)
        .border_bottom(1.0, t.border_subtle)
        .items_center()
        .clip()
        .child(gutter)
}

fn render_loaded_cell_text(
    col_type: ColumnType,
    cell_text: String,
    is_null: bool,
    is_cell_active: bool,
    t: &ZTheme,
) -> Element {
    let numeric = matches!(col_type, ColumnType::Int64 | ColumnType::Float64);
    let is_mono = numeric
        || matches!(col_type, ColumnType::Bool)
        || looks_like_timestamp(&cell_text);
    let cell_fg = if is_cell_active {
        t.primary_accent
    } else if is_null {
        if t.is_dark {
            t.warning.with_alpha(0.75)
        } else {
            t.text_muted
        }
    } else {
        t.text_primary
    };

    text(cell_text)
        .font_size(11.5)
        .w_full()
        .min_w(0.0)
        .h(16.0)
        .truncate()
        .when(is_mono, |el| el.mono())
        .when(numeric, |el| el.text_right())
        .when(!numeric, |el| el.text_left())
        .color(cell_fg)
}

#[allow(clippy::too_many_arguments)]
fn wrap_grid_cell(
    col_w: f32,
    vis_row: usize,
    vis_col: usize,
    is_cell_active: bool,
    is_null: bool,
    null_bg: Color,
    content: Element,
    t: &ZTheme,
) -> Element {
    let cell_bg = if is_cell_active {
        t.selection_bg
    } else if is_null {
        null_bg
    } else {
        Color::TRANSPARENT
    };

    row()
        .w(col_w)
        .h_full()
        .px(6.0)
        .no_shrink()
        .clip()
        .bg(cell_bg)
        .hover_bg(t.bg_hover)
        .cursor(CursorKind::Pointer)
        .items_center()
        .on_click(AppCommand::SelectResultCell(vis_row, vis_col).to_id())
        .when(is_cell_active, |el| el.border(1.0, t.primary_accent))
        .when(!is_cell_active, |el| el.border_right(1.0, t.border_subtle))
        .child(content)
}

fn looks_like_timestamp(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 19 && b.get(4) == Some(&b'-') && b.get(7) == Some(&b'-') && s.contains(':')
}
