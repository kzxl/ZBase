use crate::app::command::AppCommand;
use crate::app::state::ActiveOverlay;
use crate::app::ZBaseApp;
use zbase_core::SqlRiskLevel;
use zero_ui::{
    box_el, col, row, spacer, text, z_button_danger, z_button_ghost, z_button_secondary,
    z_status_pill, Element, StatusTone, UiContext,
};

pub fn view_safety_confirm_modal(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    if !matches!(app.overlay, ActiveOverlay::SafetyConfirmModal) {
        return box_el();
    }
    let v3 = app.tr_v3();
    let safety = &app.v2.v3.safety;
    let (badge, tone) = match safety.report.as_ref().map(|r| r.level) {
        Some(SqlRiskLevel::Danger) => ("DANGER", StatusTone::Danger),
        _ => ("CAUTION", StatusTone::Warning),
    };

    let mut warnings_col = col().w_full().gap(4.0);
    if let Some(ref rep) = safety.report {
        for w in &rep.warnings {
            warnings_col = warnings_col.child(
                text(format!("• {w}"))
                    .font_size(12.0)
                    .color(t.text_primary),
            );
        }
    }

    let mut preview = col()
        .w_full()
        .p(10.0)
        .gap(2.0)
        .rounded(6.0)
        .bg(t.bg_input)
        .border(1.0, t.border_subtle)
        .clip();
    for line in safety.pending_sql.lines().take(8) {
        preview = preview.child(
            text(line)
                .font_size(11.5)
                .mono()
                .truncate()
                .color(t.text_primary),
        );
    }

    let has_impact = safety
        .report
        .as_ref()
        .and_then(|r| r.impact_preview_sql.as_ref())
        .is_some();
    let mut impact_row = row().w_full().gap(8.0).items_center();
    if has_impact {
        impact_row = impact_row.child(z_button_secondary(
            v3.estimate_impact,
            AppCommand::EstimateSafetyImpact.to_id(),
            t,
        ));
    }
    if let Some(ref est) = safety.estimated_rows {
        impact_row = impact_row.child(z_status_pill(est, StatusTone::Info, t));
    }

    let modal = col()
        .w(580.0)
        .p(16.0)
        .gap(12.0)
        .rounded(12.0)
        .bg(t.bg_card)
        .border(1.0, t.border_default)
        .elevation_overlay(t.is_dark)
        .stop_pointer()
        .focus_trap()
        .child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(z_status_pill(badge, tone, t))
                .child(text(v3.safety_title).font_size(14.5).bold().color(t.text_primary))
                .child(spacer())
                .child(z_button_ghost("Esc", AppCommand::CloseOverlay.to_id(), t)),
        )
        .child(warnings_col)
        .child(preview)
        .when(has_impact || safety.estimated_rows.is_some(), |c| {
            c.child(impact_row)
        })
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(spacer())
                .child(z_button_ghost("Cancel", AppCommand::CloseOverlay.to_id(), t))
                .child(z_button_danger(
                    v3.confirm_execute,
                    AppCommand::ConfirmSafeRun.to_id(),
                    t,
                )),
        );

    box_el()
        .absolute()
        .top(0.0)
        .left(0.0)
        .fill()
        .z_index(94)
        .items_center()
        .stop_pointer()
        .on_click(AppCommand::CloseOverlay.to_id())
        .child(box_el().h(96.0))
        .child(modal)
}
