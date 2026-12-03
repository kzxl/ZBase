use crate::app::command::AppCommand;
use crate::app::state::ActiveOverlay;
use crate::app::ZBaseApp;
use zbase_core::DataDiffStatus;
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_button_primary, z_button_secondary,
    z_checkbox, z_empty_state, z_error_state, z_skeleton_rows, z_status_pill, z_text_input_state,
    z_toggle_button, Element, StatusTone, UiContext,
};

pub fn view_data_diff_modal(app: &ZBaseApp, ctx: &UiContext) -> Element {
    if !matches!(app.overlay, ActiveOverlay::DataDiffModal) {
        return box_el();
    }
    let t = &ctx.theme;
    let dd = &app.v2.v4.data_diff;

    let mut targets = row().w_full().gap(6.0).items_center();
    if app.saved_profiles.is_empty() {
        targets = targets.child(
            text("Target: Active Session (same environment self-check)")
                .font_size(11.0)
                .color(t.text_muted),
        );
    } else {
        for (idx, p) in app.saved_profiles.iter().take(4).enumerate() {
            targets = targets.child(z_toggle_button(
                &p.name,
                dd.target_profile_idx == idx,
                AppCommand::SelectDataDiffProfile(idx).to_id(),
                t,
            ));
        }
    }

    let body = if dd.running {
        z_skeleton_rows(6, t)
    } else if let Some(ref err) = dd.error {
        z_error_state("Data Diff Error", err, Some(("Retry", AppCommand::RunDataDiff.to_id())), t)
    } else if let Some(ref report) = dd.report {
        let mut diff_list = col().w_full().gap(4.0);
        diff_list = diff_list.child(
            row()
                .w_full()
                .gap(6.0)
                .items_center()
                .child(z_status_pill(
                    &format!("+{} INS", report.inserts),
                    StatusTone::Success,
                    t,
                ))
                .child(z_status_pill(
                    &format!("~{} UPD", report.updates),
                    StatusTone::Warning,
                    t,
                ))
                .child(z_status_pill(
                    &format!("-{} DEL", report.deletes),
                    StatusTone::Danger,
                    t,
                ))
                .child(z_status_pill(
                    &format!("{} identical", report.identical_count),
                    StatusTone::Neutral,
                    t,
                )),
        );
        if report.rows.is_empty() {
            diff_list = diff_list.child(
                text("Source and target tables have identical rows.")
                    .font_size(11.5)
                    .color(t.text_secondary),
            );
        } else {
            for (idx, item) in report.rows.iter().take(25).enumerate() {
                let checked = dd.selected_rows.get(idx).copied().unwrap_or(false);
                let tone = match item.status {
                    DataDiffStatus::Insert => StatusTone::Success,
                    DataDiffStatus::Update => StatusTone::Warning,
                    DataDiffStatus::Delete => StatusTone::Danger,
                };
                let delta_txt = if item.col_deltas.is_empty() {
                    format!("PK = {}", item.pk_display)
                } else {
                    let preview: String = item
                        .col_deltas
                        .iter()
                        .take(2)
                        .map(|d| format!("{}: {} -> {}", d.col_name, d.target_val, d.source_val))
                        .collect::<Vec<_>>()
                        .join("; ");
                    format!("PK = {} | {preview}", item.pk_display)
                };
                diff_list = diff_list.child(
                    row()
                        .w_full()
                        .px(6.0)
                        .py(3.0)
                        .gap(6.0)
                        .items_center()
                        .rounded(4.0)
                        .bg(t.bg_input)
                        .child(z_checkbox(
                            "",
                            checked,
                            AppCommand::ToggleDataDiffRow(idx).to_id(),
                            t,
                        ))
                        .child(z_status_pill(item.status.badge(), tone, t))
                        .child(
                            text(delta_txt)
                                .font_size(11.0)
                                .mono()
                                .flex_1()
                                .truncate()
                                .color(t.text_primary),
                        ),
                );
            }
        }
        diff_list
    } else {
        z_empty_state(
            "Compare Table Data",
            "Enter a table name and comma-separated Primary Key columns to diff rows across environments.",
            None,
            t,
        )
    };

    let modal = col()
        .w(660.0)
        .p(16.0)
        .gap(10.0)
        .rounded(10.0)
        .bg(t.bg_card)
        .border(1.0, t.border_default)
        .elevation_overlay(t.is_dark)
        .stop_pointer()
        .focus_trap()
        .child(
            row()
                .w_full()
                .items_center()
                .child(
                    text("Cross-Env Table Data Diff & Sync")
                        .font_size(14.0)
                        .bold()
                        .color(t.text_primary),
                )
                .child(spacer())
                .child(z_button_ghost("Esc", AppCommand::CloseOverlay.to_id(), t)),
        )
        .child(targets)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(box_el().flex_1().min_w(0.0).child(z_text_input_state(
                    &dd.table_input,
                    "Table (e.g. dbo.Invoices)",
                    AppCommand::FocusDataDiffTable.to_id(),
                    t,
                )))
                .child(box_el().w(180.0).child(z_text_input_state(
                    &dd.pk_input,
                    "PK column(s) e.g. Id",
                    AppCommand::FocusDataDiffPk.to_id(),
                    t,
                )))
                .child(z_button_primary(
                    if dd.running { "Comparing..." } else { "Compare" },
                    AppCommand::RunDataDiff.to_id(),
                    t,
                )),
        )
        .child(body)
        .child(
            row()
                .w_full()
                .items_center()
                .child(spacer())
                .when(dd.report.is_some(), |r| {
                    r.child(z_button_secondary(
                        "Open Sync SQL",
                        AppCommand::OpenDataDiffSyncTab.to_id(),
                        t,
                    ))
                }),
        );

    box_el()
        .absolute()
        .top(0.0)
        .left(0.0)
        .fill()
        .z_index(92)
        .items_center()
        .stop_pointer()
        .on_click(AppCommand::CloseOverlay.to_id())
        .child(box_el().h(64.0))
        .child(modal)
}
