use crate::app::command::AppCommand;
use crate::app::state::ActiveOverlay;
use crate::app::ZBaseApp;
use zbase_core::DiffChangeKind;
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_button_primary, z_button_secondary,
    z_error_state, z_skeleton_rows, z_status_pill, CursorKind, Element, StatusTone, UiContext,
};

pub fn view_schema_diff_modal(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    if !matches!(app.overlay, ActiveOverlay::SchemaDiffModal) {
        return box_el();
    }
    let s = app.tr_ext();

    let mut profiles_row = row().w_full().gap(6.0);
    if app.saved_profiles.is_empty() {
        profiles_row = profiles_row.child(
            text("Demo session self-compare (save profiles in Connect Manager to diff cross-env)")
                .font_size(11.0)
                .color(t.text_muted),
        );
    } else {
        for (idx, prof) in app.saved_profiles.iter().take(4).enumerate() {
            let selected = idx == app.v2.schema_diff.selected_target_idx;
            profiles_row = profiles_row.child(
                row()
                    .px(8.0)
                    .py(4.0)
                    .rounded(5.0)
                    .bg(if selected { t.selection_bg } else { t.bg_input })
                    .border(
                        1.0,
                        if selected {
                            t.primary_accent
                        } else {
                            t.border_subtle
                        },
                    )
                    .cursor(CursorKind::Pointer)
                    .on_click(AppCommand::SelectDiffTargetProfile(idx).to_id())
                    .child(
                        text(&prof.name)
                            .font_size(11.5)
                            .color(if selected { t.primary_accent } else { t.text_primary }),
                    ),
            );
        }
    }

    let body = if app.v2.schema_diff.loading {
        z_skeleton_rows(6, t)
    } else if let Some(ref err) = app.v2.schema_diff.error {
        z_error_state(s.schema_diff, err, Some((s.run_diff, AppCommand::RunSchemaDiff.to_id())), t)
    } else if let Some(ref report) = app.v2.schema_diff.report {
        let mut list = col()
            .w_full()
            .h(200.0)
            .p(8.0)
            .gap(4.0)
            .rounded(6.0)
            .bg(t.bg_input)
            .clip();
        if report.total_changes() == 0 {
            list = list.child(text(s.no_schema_diff).font_size(11.5).color(t.text_muted));
        } else {
            for tbl in report.table_diffs.iter().take(8) {
                let (tag, tone) = diff_badge(tbl.change);
                list = list.child(
                    row()
                        .w_full()
                        .gap(6.0)
                        .items_center()
                        .child(z_status_pill(tag, tone, t))
                        .child(
                            text(format!("{} ({} cols)", tbl.key, tbl.column_diffs.len()))
                                .font_size(11.5)
                                .mono()
                                .color(t.text_primary),
                        ),
                );
            }
            for prog in report.programmable_diffs.iter().take(6) {
                let (tag, tone) = diff_badge(prog.change);
                list = list.child(
                    row()
                        .w_full()
                        .gap(6.0)
                        .items_center()
                        .child(z_status_pill(tag, tone, t))
                        .child(text(&prog.key).font_size(11.5).mono().color(t.text_secondary)),
                );
            }
        }
        list
    } else {
        box_el().py(14.0).child(
            text(s.no_schema_diff)
                .font_size(11.5)
                .color(t.text_muted),
        )
    };

    let mut footer = row()
        .w_full()
        .gap(8.0)
        .child(z_button_primary(s.run_diff, AppCommand::RunSchemaDiff.to_id(), t))
        .child(spacer());
    if app.v2.schema_diff.report.is_some() {
        footer = footer.child(z_button_secondary(
            s.open_migration_sql,
            AppCommand::OpenDiffMigrationTab.to_id(),
            t,
        ));
    }

    let modal = col()
        .w(560.0)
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
                    text(s.schema_diff)
                        .font_size(14.0)
                        .bold()
                        .color(t.text_primary),
                )
                .child(spacer())
                .child(z_button_ghost("Esc", AppCommand::CloseOverlay.to_id(), t)),
        )
        .child(
            text(s.target_profile)
                .font_size(11.5)
                .color(t.text_secondary),
        )
        .child(profiles_row)
        .child(body)
        .child(footer);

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

fn diff_badge(kind: DiffChangeKind) -> (&'static str, StatusTone) {
    match kind {
        DiffChangeKind::Added => ("+ADD", StatusTone::Success),
        DiffChangeKind::Modified => ("~MOD", StatusTone::Warning),
        DiffChangeKind::Removed => ("-DEL", StatusTone::Danger),
    }
}
