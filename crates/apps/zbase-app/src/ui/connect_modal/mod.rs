mod master_list;
mod status_wrap;

pub(crate) use status_wrap::wrap_status_lines;

use crate::app::command::{AppCommand, ConnectField};
use crate::app::connect_state::PasswordState;
use crate::app::state::ActiveOverlay;
use crate::app::ZBaseApp;
use master_list::render_master_list;
use zbase_core::{DbKind, EnvTier};
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_button_primary, z_button_secondary,
    z_checkbox, z_segmented_control, z_status_pill, z_text_input_state, CursorKind, Element,
    StatusTone, UiContext,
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
    let kind_idx = if form.db_kind == DbKind::Sqlite { 1 } else { 0 };
    let env_idx = match form.env {
        EnvTier::Dev => 0,
        EnvTier::Staging => 1,
        EnvTier::Prod => 2,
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
                .child(z_segmented_control(
                    &[
                        ("MSSQL", AppCommand::SelectConnectKind(DbKind::Mssql).to_id()),
                        ("SQLite", AppCommand::SelectConnectKind(DbKind::Sqlite).to_id()),
                    ],
                    kind_idx,
                    t,
                ))
                .child(z_segmented_control(
                    &[
                        ("DEV", AppCommand::SetConnectEnv(EnvTier::Dev).to_id()),
                        ("STG", AppCommand::SetConnectEnv(EnvTier::Staging).to_id()),
                        ("PROD", AppCommand::SetConnectEnv(EnvTier::Prod).to_id()),
                    ],
                    env_idx,
                    t,
                )),
        )
        .child(labeled_input(
            if form.db_kind == DbKind::Sqlite {
                "SQLite Path or :memory:"
            } else {
                "Server Host"
            },
            &form.host,
            "127.0.0.1",
            ConnectField::Host,
            ctx,
        ));

    if form.db_kind == DbKind::Mssql {
        pane = pane
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .child(col().w(96.0).child(labeled_input(
                        "Port",
                        &form.port,
                        "1433",
                        ConnectField::Port,
                        ctx,
                    )))
                    .child(col().flex_1().child(labeled_input(
                        "Database",
                        &form.database,
                        "master",
                        ConnectField::Database,
                        ctx,
                    )))
                    .child(col().flex_1().child(labeled_input(
                        "Instance",
                        &form.instance_name,
                        "SQLEXPRESS",
                        ConnectField::Instance,
                        ctx,
                    ))),
            )
            .child(z_checkbox(
                "Windows Integrated Auth (SSPI)",
                form.windows_auth,
                AppCommand::ToggleConnectWindowsAuth.to_id(),
                t,
            ));

        if !form.windows_auth {
            let pw_label = if form.password.password { "Show" } else { "Hide" };
            let is_stored = form.password_state == PasswordState::StoredUnchanged;
            let pw_title = if is_stored {
                "Password (saved)"
            } else if form.remember_password {
                "Password"
            } else {
                "Password (session)"
            };
            let pw_placeholder = if is_stored {
                "•••••••• (saved)"
            } else {
                "••••••••"
            };
            let mut pw_actions = row().gap(4.0).items_center();
            if is_stored {
                pw_actions = pw_actions.child(
                    box_el()
                        .h(18.0)
                        .px(5.0)
                        .rounded(4.0)
                        .items_center()
                        .justify_center()
                        .hover_bg(t.bg_hover)
                        .cursor(CursorKind::Pointer)
                        .on_click(AppCommand::ClearSavedPassword.to_id())
                        .child(text("Clear").font_size(10.5).color(t.text_muted)),
                );
            }
            pw_actions = pw_actions.child(
                box_el()
                    .h(18.0)
                    .px(5.0)
                    .rounded(4.0)
                    .items_center()
                    .justify_center()
                    .hover_bg(t.bg_hover)
                    .cursor(CursorKind::Pointer)
                    .on_click(AppCommand::ToggleConnectPasswordMask.to_id())
                    .child(text(pw_label).font_size(10.5).color(t.primary_accent)),
            );
            pane = pane
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .items_end()
                        .child(col().flex_1().min_w(0.0).child(labeled_input(
                            "Username",
                            &form.username,
                            "sa",
                            ConnectField::Username,
                            ctx,
                        )))
                        .child(
                            col()
                                .flex_1()
                                .min_w(0.0)
                                .gap(4.0)
                                .child(
                                    row()
                                        .w_full()
                                        .h(18.0)
                                        .justify_between()
                                        .items_center()
                                        .child(
                                            text(pw_title)
                                                .font_size(11.0)
                                                .bold()
                                                .color(t.text_secondary),
                                        )
                                        .child(pw_actions),
                                )
                                .child(z_text_input_state(
                                    &form.password,
                                    pw_placeholder,
                                    AppCommand::FocusConnectField(ConnectField::Password).to_id(),
                                    t,
                                )),
                        ),
                )
                .child(z_checkbox(
                    s.remember_password,
                    form.remember_password,
                    AppCommand::ToggleRememberPassword.to_id(),
                    t,
                ));
        }

        pane = pane.child(
            row()
                .w_full()
                .gap(14.0)
                .child(z_checkbox(
                    "Trust Server Cert",
                    form.trust_cert,
                    AppCommand::ToggleConnectTrustCert.to_id(),
                    t,
                ))
                .child(z_checkbox(
                    "Read-Only Mode",
                    form.read_only,
                    AppCommand::ToggleConnectReadOnly.to_id(),
                    t,
                )),
        );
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

fn labeled_input(
    label: &str,
    state: &zero_ui::TextInputState,
    placeholder: &str,
    field: ConnectField,
    ctx: &UiContext,
) -> Element {
    let t = &ctx.theme;
    col()
        .w_full()
        .gap(4.0)
        .child(
            row()
                .w_full()
                .h(18.0)
                .items_center()
                .child(text(label).font_size(11.0).bold().color(t.text_secondary)),
        )
        .child(z_text_input_state(
            state,
            placeholder,
            AppCommand::FocusConnectField(field).to_id(),
            t,
        ))
}
