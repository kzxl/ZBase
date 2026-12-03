use crate::app::command::AppCommand;
use zbase_core::{CellDisplay, GridQuickStats, ResultSet, VirtualGridSource};
pub use zero_ui::format_u64_commas;
use zero_ui::{
    row, text, z_button_ghost, z_status_pill, Element, StatusTone, ZTheme,
};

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
