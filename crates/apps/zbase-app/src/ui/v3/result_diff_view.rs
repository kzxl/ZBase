use crate::app::command::AppCommand;
use crate::app::ZBaseApp;
use zbase_core::DiffRowKind;
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_button_secondary, z_empty_state,
    z_status_pill, Element, StatusTone, UiContext,
};

const MAX_DIFF_ROWS: usize = 120;
const MAX_DIFF_COLS: usize = 8;

pub fn view_result_diff(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let v3 = app.tr_v3();
    let Some(ref report) = app.v2.v3.result_diff.report else {
        return z_empty_state(
            v3.result_diff_tab,
            "Pin a baseline result set, run another query, and click Diff.",
            Some((v3.pin_baseline, AppCommand::PinResultBaseline.to_id())),
            t,
        );
    };

    let summary = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(z_status_pill(
            &format!("{}: {}", v3.added_label, report.added),
            StatusTone::Success,
            t,
        ))
        .child(z_status_pill(
            &format!("{}: {}", v3.modified_label, report.modified),
            StatusTone::Warning,
            t,
        ))
        .child(z_status_pill(
            &format!("{}: {}", v3.removed_label, report.removed),
            StatusTone::Danger,
            t,
        ))
        .child(z_status_pill(
            &format!("{}: {}", v3.unchanged_label, report.unchanged),
            StatusTone::Neutral,
            t,
        ))
        .child(
            text(&app.v2.v3.result_diff.baseline_label)
                .font_size(11.0)
                .mono()
                .truncate()
                .color(t.text_muted),
        )
        .child(spacer())
        .child(z_button_secondary(
            v3.diff_baseline,
            AppCommand::CompareWithBaseline.to_id(),
            t,
        ))
        .child(z_button_ghost(
            v3.clear_baseline,
            AppCommand::ClearResultBaseline.to_id(),
            t,
        ));

    let vis_cols = report.columns.len().min(MAX_DIFF_COLS);
    let mut header = row()
        .w_full()
        .h(26.0)
        .px(8.0)
        .gap(8.0)
        .bg(t.bg_input)
        .border_bottom(1.0, t.border_subtle)
        .items_center()
        .child(text("Δ").w(36.0).no_shrink().font_size(11.0).bold().color(t.text_secondary));
    for col_name in report.columns.iter().take(vis_cols) {
        header = header.child(
            text(col_name)
                .flex_1()
                .min_w(0.0)
                .truncate()
                .font_size(11.0)
                .bold()
                .mono()
                .color(t.text_primary),
        );
    }

    let mut rows_col = col().w_full().flex_1().min_h(0.0).clip();
    for entry in report.rows.iter().take(MAX_DIFF_ROWS) {
        let (badge, tone, row_bg) = match entry.kind {
            DiffRowKind::Added => ("+ADD", StatusTone::Success, t.bg_card),
            DiffRowKind::Modified => ("~MOD", StatusTone::Warning, t.bg_card),
            DiffRowKind::Removed => ("-DEL", StatusTone::Danger, t.bg_card),
            DiffRowKind::Unchanged => ("=", StatusTone::Neutral, t.bg_primary),
        };
        let mut r_el = row()
            .w_full()
            .h(24.0)
            .px(8.0)
            .gap(8.0)
            .bg(row_bg)
            .border_bottom(1.0, t.border_subtle)
            .items_center()
            .child(box_el().w(44.0).no_shrink().child(z_status_pill(badge, tone, t)));
        for (val, old_opt, changed) in entry.cells.iter().take(vis_cols) {
            let cell_str = match old_opt {
                Some(old) => format!("{old} -> {val}"),
                None => val.clone(),
            };
            let col_color = if *changed {
                t.primary_accent
            } else {
                t.text_primary
            };
            r_el = r_el.child(
                text(cell_str)
                    .flex_1()
                    .min_w(0.0)
                    .truncate()
                    .font_size(11.0)
                    .mono()
                    .color(col_color),
            );
        }
        rows_col = rows_col.child(r_el);
    }

    let table = col()
        .w_full()
        .flex_1()
        .min_h(0.0)
        .rounded(8.0)
        .bg(t.bg_card)
        .border(1.0, t.border_default)
        .clip()
        .child(header)
        .child(rows_col);

    col().w_full().flex_1().min_h(0.0).gap(6.0).child(summary).child(table)
}
