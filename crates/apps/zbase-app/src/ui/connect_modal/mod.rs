mod advanced_fields;
mod fields;
mod master_list;
mod status_wrap;

pub(crate) use status_wrap::wrap_status_lines;

use crate::app::command::{AppCommand, ConnectField};
use crate::app::state::ActiveOverlay;
use crate::app::ZBaseApp;
use fields::{labeled_input, render_kind_picker, render_remote_fields};
use master_list::render_master_list;
use zbase_core::{DbKind, EnvTier};
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_button_primary, z_button_secondary,
    z_checkbox, z_segmented_control, z_status_pill, Element, StatusTone, UiContext,
};

pub fn view_connect_modal(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    if !matches!(app.overlay, ActiveOverlay::ConnectModal) {
        return box_el();
    }

    let s = app.tr();
    let modal = col()
        .w(780.0)
        .p(16.0)
        .gap(12.0)
        .rounded(10.0)
        .bg(t.bg_card)
        .border(1.0, t.border_default)
        .elevation_overlay(t.is_dark)
        .clip()
        .stop_pointer()
        .focus_trap()
        .child(
            row()
                .w_full()
                .justify_between()
                .items_center()
                .gap(8.0)
                .child(
                    text(s.manage_connections)
                        .font_size(14.0)
                        .bold()
                        .color(t.text_primary),
                )
                .child(
                    row()
                        .gap(6.0)
                        .items_center()
                        .child(z_button_secondary(
                            s.new_connection,
                            AppCommand::NewConnectProfile.to_id(),
                            t,
                        ))
                        .child(z_button_ghost("Esc", AppCommand::CloseOverlay.to_id(), t)),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(14.0)
                .items_start()
                .child(render_master_list(app, ctx))
                .child(render_detail_pane(app, ctx)),
        );

    box_el()
        .absolute()
        .top(0.0)
        .left(0.0)
        .fill()
        .z_index(93)
        .items_center()
        .stop_pointer()
        .on_click(AppCommand::CloseOverlay.to_id())
        .child(box_el().h(48.0))
        .child(modal)
}

fn render_detail_pane(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let s = app.tr();
    let form = &app.connect_form;
    let env_idx = match form.env {
        EnvTier::Dev => 0,
        EnvTier::Staging => 1,
        EnvTier::Prod => 2,
    };

    let (host_label, host_ph) = match form.db_kind {
        DbKind::Sqlite => ("SQLite Path or :memory:", ":memory:"),
        DbKind::Mongo => ("Host or MongoDB URI", "127.0.0.1 or mongodb+srv://..."),
        _ => ("Server Host", "127.0.0.1"),
    };

    let mut pane = col()
        .flex_1()
        .min_w(0.0)
        .gap(8.0)
        .clip()
        .child(labeled_input(
            s.profile_name,
            &form.name,
            "ERP Staging (optional)",
            ConnectField::Name,
            ctx,
        ))
        .child(
            row()
                .w_full()
                .justify_between()
                .items_center()
                .gap(8.0)
                .child(render_kind_picker(form.db_kind, form.kind_picker_open, t))
                .child(box_el().no_shrink().child(z_segmented_control(
                    &[
                        ("DEV", AppCommand::SetConnectEnv(EnvTier::Dev).to_id()),
                        ("STG", AppCommand::SetConnectEnv(EnvTier::Staging).to_id()),
                        ("PROD", AppCommand::SetConnectEnv(EnvTier::Prod).to_id()),
                    ],
                    env_idx,
                    t,
                ))),
        )
        .child(labeled_input(
            host_label,
            &form.host,
            host_ph,
            ConnectField::Host,
            ctx,
        ));

    if form.db_kind != DbKind::Sqlite {
        pane = pane
            .child(render_remote_fields(form, s, ctx))
            .child(advanced_fields::render_ssl_and_ssh_section(form, ctx));
    }

    pane = pane.child(z_checkbox(
        "Save connection on connect",
        form.save_on_connect,
        AppCommand::ToggleSaveOnConnect.to_id(),
        t,
    ));

    if form.testing {
        pane = pane.child(
            row()
                .w_full()
                .min_w(0.0)
                .p(8.0)
                .gap(8.0)
                .rounded(6.0)
                .bg(t.bg_input)
                .border(1.0, t.border_subtle)
                .items_center()
                .clip()
                .child(box_el().no_shrink().child(z_status_pill("TESTING", StatusTone::Info, t)))
                .child(
                    text("Probing server connection...")
                        .font_size(11.0)
                        .flex_1()
                        .min_w(0.0)
                        .truncate()
                        .color(t.text_secondary),
                ),
        );
    } else if let Some((ok, ref msg)) = form.test_status {
        let (pill, tone, bg, border, fg) = if ok {
            (
                "OK",
                StatusTone::Success,
                t.success.with_alpha(0.10),
                t.success.with_alpha(0.35),
                t.text_primary,
            )
        } else {
            (
                "FAIL",
                StatusTone::Danger,
                t.danger.with_alpha(0.10),
                t.danger.with_alpha(0.40),
                t.danger,
            )
        };
        let mut lines_col = col().flex_1().min_w(0.0).gap(2.0).clip();
        for line in wrap_status_lines(msg, 62, 3) {
            lines_col = lines_col.child(text(line).font_size(11.0).truncate().color(fg));
        }
        pane = pane.child(
            row()
                .w_full()
                .min_w(0.0)
                .p(8.0)
                .gap(8.0)
                .rounded(6.0)
                .bg(bg)
                .border(1.0, border)
                .items_start()
                .clip()
                .child(box_el().no_shrink().child(z_status_pill(pill, tone, t)))
                .child(lines_col),
        );
    }

    let editing_idx = form
        .editing_profile_id
        .as_deref()
        .and_then(|id| app.saved_profiles.iter().position(|p| p.id == id));
    let mut actions = row()
        .w_full()
        .gap(6.0)
        .py(4.0)
        .items_center()
        .child(z_button_secondary(
            s.test_conn,
            AppCommand::TestConnect.to_id(),
            t,
        ))
        .child(z_button_secondary(
            s.duplicate,
            AppCommand::DuplicateConnectProfile.to_id(),
            t,
        ));

    if let Some(idx) = editing_idx {
        if form.pending_delete == Some(idx) {
            actions = actions
                .child(z_button_primary(
                    s.confirm_delete,
                    AppCommand::DeleteSavedProfile(idx).to_id(),
                    t,
                ))
                .child(z_button_ghost(
                    "Cancel",
                    AppCommand::CancelDeleteProfile.to_id(),
                    t,
                ));
        } else {
            actions = actions.child(z_button_ghost(
                s.delete,
                AppCommand::ArmDeleteProfile(idx).to_id(),
                t,
            ));
        }
    }

    let actions = actions
        .child(spacer())
        .child(z_button_secondary(
            s.save,
            AppCommand::SaveConnectProfile.to_id(),
            t,
        ))
        .child(z_button_primary(
            s.connect,
            AppCommand::SubmitConnect.to_id(),
            t,
        ));

    pane.child(actions)
}
