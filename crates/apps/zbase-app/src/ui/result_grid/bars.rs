use crate::app::command::AppCommand;
use crate::app::grid_ops::{GRID_ROW_H, VSCROLL_W};
use zbase_core::{compute_quick_column_stats, ResultSet};
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_icon, z_status_pill, CursorKind, Element,
    StatusTone, ZIcon, ZTheme,
};

pub(super) fn render_vscroll(
    total_rows: usize,
    vis_rows: usize,
    start_row: usize,
    max_start_row: usize,
    t: &ZTheme,
) -> Element {
    let vis_h = (vis_rows as f32 * GRID_ROW_H).max(64.0);
    let thumb_ratio = (vis_rows as f32 / total_rows as f32).clamp(0.08, 1.0);
    let thumb_h = (vis_h * thumb_ratio).max(18.0);
    let offset_ratio = if max_start_row > 0 {
        start_row as f32 / max_start_row as f32
    } else {
        0.0
    };
    let thumb_top = (vis_h - thumb_h).max(0.0) * offset_ratio;

    let mut track = col()
        .w(VSCROLL_W)
        .h_full()
        .no_shrink()
        .p(2.0)
        .bg(t.bg_input)
        .border_left(1.0, t.border_subtle)
        .cursor(CursorKind::Pointer)
        .on_drag(AppCommand::ResultScrollTrack.to_id())
        .on_click(AppCommand::ResultScrollTrack.to_id());
    if thumb_top > 0.5 {
        track = track.child(box_el().w(6.0).h(thumb_top));
    }
    track.child(box_el().w(6.0).h(thumb_h).rounded(3.0).bg(t.border_default))
}

pub(super) fn render_hscroll(
    total_cols: usize,
    start_col: usize,
    end_col: usize,
    viewport_w: f32,
    t: &ZTheme,
) -> Element {
    let vis_cols = end_col.saturating_sub(start_col).max(1);
    let max_start = total_cols.saturating_sub(1).max(1);
    let track_w = (viewport_w - 38.0).max(80.0);
    let thumb_ratio = (vis_cols as f32 / total_cols.max(1) as f32).clamp(0.10, 1.0);
    let thumb_w = (track_w * thumb_ratio).max(24.0);
    let offset_ratio = (start_col as f32 / max_start as f32).clamp(0.0, 1.0);
    let thumb_left = (track_w - thumb_w).max(0.0) * offset_ratio;

    let mut track = row()
        .flex_1()
        .min_w(0.0)
        .h_full()
        .p(2.0)
        .items_center()
        .cursor(CursorKind::Pointer)
        .on_drag(AppCommand::ResultHScrollTrack.to_id())
        .on_click(AppCommand::ResultHScrollTrack.to_id());
    if thumb_left > 0.5 {
        track = track.child(box_el().w(thumb_left).h(6.0).no_shrink());
    }
    track = track.child(
        box_el()
            .w(thumb_w)
            .h(6.0)
            .no_shrink()
            .rounded(3.0)
            .bg(t.border_default),
    );

    row()
        .w_full()
        .h(14.0)
        .bg(t.bg_input)
        .border_top(1.0, t.border_subtle)
        .items_center()
        .child(hscroll_btn(ZIcon::ChevronLeft, AppCommand::ResultHScrollLeft.to_id(), t))
        .child(track)
        .child(hscroll_btn(ZIcon::ChevronRight, AppCommand::ResultHScrollRight.to_id(), t))
}

fn hscroll_btn(icon: ZIcon, action: u64, t: &ZTheme) -> Element {
    box_el()
        .w(18.0)
        .h_full()
        .no_shrink()
        .items_center()
        .justify_center()
        .hover_bg(t.bg_hover)
        .active_bg(t.bg_active)
        .cursor(CursorKind::Pointer)
        .on_click(action)
        .child(z_icon(icon, 9.0, t.text_muted))
}

pub(super) fn render_cell_preview(
    rs: &ResultSet,
    row_idx: usize,
    col_idx: usize,
    row_indices: Option<&[usize]>,
    t: &ZTheme,
) -> Element {
    let col_name = rs
        .columns
        .get(col_idx)
        .map(|c| c.name.as_str())
        .unwrap_or("col");
    let preview = if rs.is_null(row_idx, col_idx) {
        "NULL".to_string()
    } else {
        rs.format_cell_single_line(row_idx, col_idx, 200)
    };
    let stats_text = compute_quick_column_stats(rs, col_idx, row_indices)
        .map(|st| {
            let nulls = if st.null_count > 0 {
                format!(" · NULL:{}", st.null_count)
            } else {
                String::new()
            };
            match (st.sum, st.avg, st.min, st.max) {
                (Some(sum), Some(avg), Some(min), Some(max)) => {
                    format!("Σ {sum:.2} · μ {avg:.2} · [{min:.2}..{max:.2}]{nulls}")
                }
                _ => format!("Count: {}{nulls}", st.count),
            }
        })
        .unwrap_or_default();
    row()
        .w_full()
        .h(26.0)
        .px(8.0)
        .gap(8.0)
        .bg(t.bg_input)
        .border_top(1.0, t.border_subtle)
        .items_center()
        .clip()
        .child(z_status_pill(
            &format!("R{} · {col_name}", row_idx + 1),
            StatusTone::Info,
            t,
        ))
        .child(
            text(preview)
                .font_size(11.0)
                .mono()
                .flex_1()
                .min_w(0.0)
                .h(15.0)
                .truncate()
                .color(t.text_primary),
        )
        .when(!stats_text.is_empty(), |r| {
            r.child(
                text(stats_text)
                    .font_size(10.5)
                    .mono()
                    .no_shrink()
                    .color(t.text_secondary),
            )
        })
        .child(z_button_ghost(
            "Profile",
            AppCommand::OpenColumnProfiler.to_id(),
            t,
        ))
        .child(z_button_ghost(
            "Copy Cell",
            AppCommand::CopySelectedCell.to_id(),
            t,
        ))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_footer(
    total_rows: usize,
    visible_total: usize,
    is_filtered: bool,
    start_row: usize,
    end_row: usize,
    total_cols: usize,
    start_col: usize,
    end_col: usize,
    has_hscroll: bool,
    t: &ZTheme,
) -> Element {
    let rows_label = if total_rows == 0 {
        "0 rows".to_string()
    } else if is_filtered && visible_total == 0 {
        format!("Matched 0 of {total_rows} rows")
    } else if is_filtered {
        format!(
            "Matched {visible_total} of {total_rows} · {}..{}",
            start_row + 1,
            end_row
        )
    } else {
        format!("Showing rows {}..{} of {total_rows}", start_row + 1, end_row)
    };
    let cols_label = if has_hscroll {
        format!(
            "Cols {}..{} of {total_cols} · Shift+Wheel",
            start_col + 1,
            end_col
        )
    } else {
        format!("Cols {}..{} of {total_cols}", start_col + 1, end_col)
    };

    row()
        .w_full()
        .h(24.0)
        .px(10.0)
        .bg(t.bg_input)
        .border_top(1.0, t.border_subtle)
        .items_center()
        .child(text(rows_label).font_size(11.0).mono().color(t.text_muted))
        .child(spacer())
        .child(
            text(cols_label)
                .font_size(11.0)
                .mono()
                .color(t.text_secondary),
        )
}
