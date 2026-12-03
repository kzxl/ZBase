use crate::app::command::AppCommand;
use crate::app::grid_ops::{GRID_ROW_H, VSCROLL_W};
use zbase_core::{CellDisplay, GridQuickStats, ResultSet, VirtualGridSource};
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_icon, z_status_pill, CursorKind, Element,
    StatusTone, ZIcon, ZTheme,
};

pub fn format_u64_commas(n: u64) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len + len / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

pub(super) fn render_vscroll(
    total_rows: u64,
    vis_rows: usize,
    start_row: u64,
    max_start_row: u64,
    t: &ZTheme,
) -> Element {
    let vis_h = (vis_rows as f64 * GRID_ROW_H as f64).max(64.0);
    let thumb_ratio = (vis_rows as f64 / total_rows.max(1) as f64).clamp(0.0, 1.0);
    let thumb_h = (vis_h * thumb_ratio).clamp(24.0, vis_h) as f32;
    let offset_ratio = if max_start_row > 0 {
        (start_row as f64 / max_start_row as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let thumb_top = ((vis_h - thumb_h as f64).max(0.0) * offset_ratio) as f32;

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
    quick_stats: Option<&GridQuickStats>,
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
    render_preview_bar(row_idx as u64, col_name, preview, quick_stats, t)
}

pub(super) fn render_virtual_cell_preview(
    vs: &VirtualGridSource,
    col_name: &str,
    row_idx: u64,
    col_idx: usize,
    quick_stats: Option<&GridQuickStats>,
    t: &ZTheme,
) -> Element {
    let preview = match vs.cell_single_line(row_idx, col_idx, 200) {
        CellDisplay::Loaded { text, .. } => text,
        CellDisplay::Loading => "Loading page...".to_string(),
    };
    render_preview_bar(row_idx, col_name, preview, quick_stats, t)
}

fn render_preview_bar(
    row_idx: u64,
    col_name: &str,
    preview: String,
    quick_stats: Option<&GridQuickStats>,
    t: &ZTheme,
) -> Element {
    let stats_text = quick_stats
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
            &format!("R{} · {col_name}", format_u64_commas(row_idx + 1)),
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
    total_rows: u64,
    visible_total: u64,
    is_filtered: bool,
    start_row: u64,
    end_row: u64,
    total_cols: usize,
    start_col: usize,
    end_col: usize,
    has_hscroll: bool,
    mode_badge: Option<&str>,
    busy_label: Option<&str>,
    streaming: bool,
    t: &ZTheme,
) -> Element {
    let total_str = format_u64_commas(total_rows);
    let vis_str = format_u64_commas(visible_total);
    let rows_label = if total_rows == 0 {
        if streaming {
            "Streaming 0 rows...".to_string()
        } else {
            "0 rows".to_string()
        }
    } else if is_filtered && visible_total == 0 {
        format!("Matched 0 of {total_str} rows")
    } else if is_filtered {
        format!(
            "Matched {vis_str} of {total_str} · {}..{}",
            format_u64_commas(start_row + 1),
            format_u64_commas(end_row)
        )
    } else {
        format!(
            "Showing rows {}..{} of {total_str}",
            format_u64_commas(start_row + 1),
            format_u64_commas(end_row)
        )
    };
    let cols_label = if has_hscroll {
        format!(
            "Ctrl+G Go to · Cols {}..{} of {total_cols} · Shift+Wheel",
            start_col + 1,
            end_col
        )
    } else {
        format!(
            "Ctrl+G Go to · Cols {}..{} of {total_cols}",
            start_col + 1,
            end_col
        )
    };

    let mut footer = row()
        .w_full()
        .h(24.0)
        .px(10.0)
        .gap(8.0)
        .bg(t.bg_input)
        .border_top(1.0, t.border_subtle)
        .items_center()
        .child(text(rows_label).font_size(11.0).mono().color(t.text_muted));

    if let Some(badge) = mode_badge {
        footer = footer.child(z_status_pill(badge, StatusTone::Info, t));
    }
    if let Some(busy) = busy_label {
        footer = footer.child(text(busy).font_size(10.5).mono().color(t.primary_accent));
    }
    if streaming {
        footer = footer.child(z_button_ghost(
            "Stop",
            AppCommand::StopStreamingQuery.to_id(),
            t,
        ));
    }

    footer
        .child(spacer())
        .child(
            text(cols_label)
                .font_size(11.0)
                .mono()
                .color(t.text_secondary),
        )
}
