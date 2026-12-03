mod bars;

use crate::app::command::AppCommand;
use crate::app::grid_ops::{effective_col_widths, GRID_ROW_H, ROW_GUTTER_W, VSCROLL_W};
use crate::app::state::QueryTabState;
use crate::app::ZBaseApp;
use bars::{render_cell_preview, render_footer, render_hscroll, render_vscroll};
use zbase_core::{ColumnType, ResultSet};
use zero_ui::{
    box_el, col, row, text, z_empty_state, z_icon, Color, CursorKind, Element, SortDirection,
    UiContext, ZIcon, ZTheme,
};

pub fn view_result_grid(
    rs: &ResultSet,
    active: &QueryTabState,
    vis_rows: usize,
    ctx: &UiContext,
    app: &ZBaseApp,
) -> Element {
    let t = &ctx.theme;
    let total_rows = rs.row_count();
    let visible_total = active.effective_row_count();
    let is_filtered = active.filtered_indices.is_some();
    let total_cols = rs.column_count();
    let max_start_row = visible_total.saturating_sub(vis_rows);
    let start_row = active.scroll_row.min(max_start_row);
    let end_row = (start_row + vis_rows).min(visible_total);
    let has_vscroll = visible_total > vis_rows && vis_rows > 0;

    let widths = effective_col_widths(rs, active);
    let (start_col, end_col) =
        app.visible_col_range(rs, active, ctx.window_size.0, has_vscroll);
    let has_hscroll = end_col.saturating_sub(start_col) < total_cols || active.scroll_col > 0;

    let header = render_header(rs, active, &widths, start_col, end_col, has_vscroll, t);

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
            let actual_idx = active
                .effective_row_indices()
                .and_then(|m| m.get(display_idx).copied().map(|v| v as usize))
                .unwrap_or(display_idx);
            body = body.child(render_data_row(
                rs,
                active,
                &widths,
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
            grid = grid.child(render_cell_preview(rs, sel_r, sel_c, quick_stats, t));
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
        t,
    ))
}

fn render_header(
    rs: &ResultSet,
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
                .w(ROW_GUTTER_W)
                .h_full()
                .no_shrink()
                .border_right(1.0, t.border_default)
                .items_center()
                .justify_center()
                .child(text("#").font_size(11.0).bold().mono().color(t.text_muted)),
        );

    for c in start_col..end_col {
        let col_w = widths.get(c).copied().unwrap_or(120.0);
        let schema = &rs.columns[c];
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
    vis_row: usize,
    display_idx: usize,
    actual_idx: usize,
    start_col: usize,
    end_col: usize,
    t: &ZTheme,
) -> Element {
    let row_selected = active.selected_row == Some(actual_idx);
    let striped = display_idx % 2 == 1;
    let row_bg = if row_selected && active.selected_cell.is_none() {
        t.selection_bg
    } else if striped {
        t.bg_input
    } else {
        t.bg_card
    };

    let gutter = row()
        .w(ROW_GUTTER_W)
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
            text(format!("{}", display_idx + 1))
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

    let mut r = row()
        .w_full()
        .h(GRID_ROW_H)
        .bg(row_bg)
        .border_bottom(1.0, t.border_subtle)
        .items_center()
        .clip()
        .child(gutter);

    let null_bg = t.warning.with_alpha(if t.is_dark { 0.10 } else { 0.18 });

    for (vis_col, c) in (start_col..end_col).enumerate() {
        let col_w = widths.get(c).copied().unwrap_or(120.0);
        let is_null = rs.is_null(actual_idx, c);
        let is_cell_active = active.selected_cell == Some((actual_idx, c));
        let col_type = rs.columns[c].col_type;
        let numeric = matches!(col_type, ColumnType::Int64 | ColumnType::Float64);
        let cell_text = if is_null {
            "NULL".to_string()
        } else {
            rs.format_cell_single_line(actual_idx, c, 140)
        };
        let is_mono = numeric
            || matches!(col_type, ColumnType::Bool)
            || looks_like_timestamp(&cell_text);
        let cell_bg = if is_cell_active {
            t.selection_bg
        } else if is_null {
            null_bg
        } else {
            Color::TRANSPARENT
        };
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

        let label = text(cell_text)
            .font_size(11.5)
            .w_full()
            .min_w(0.0)
            .h(16.0)
            .truncate()
            .when(is_mono, |el| el.mono())
            .when(numeric, |el| el.text_right())
            .when(!numeric, |el| el.text_left())
            .color(cell_fg);

        let cell = row()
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
            .child(label);

        r = r.child(cell);
    }

    r
}

fn looks_like_timestamp(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 19 && b.get(4) == Some(&b'-') && b.get(7) == Some(&b'-') && s.contains(':')
}
