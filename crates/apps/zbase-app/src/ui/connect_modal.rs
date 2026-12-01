use crate::app::command::{AppCommand, ConnectField};
use crate::app::state::ActiveOverlay;
use crate::app::ZBaseApp;
use zbase_core::DbKind;
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_button_primary, z_button_secondary,
    z_checkbox, z_segmented_control, z_status_pill, z_text_input_state, Element, StatusTone,
    UiContext,
};

pub fn view_connect_modal(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    if !matches!(app.overlay, ActiveOverlay::ConnectModal) {
        return box_el();
    }

    let form = &app.connect_form;
    let kind_idx = if form.db_kind == DbKind::Sqlite { 1 } else { 0 };
    let env_tone = match form.env {
        zbase_core::EnvTier::Dev => StatusTone::Success,
        zbase_core::EnvTier::Staging => StatusTone::Warning,
        zbase_core::EnvTier::Prod => StatusTone::Danger,
    };

    let mut fields = col()
        .w_full()
        .gap(8.0)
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
        fields = fields
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .child(col().w(120.0).child(labeled_input(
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
                        "Instance (optional)",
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
            fields = fields.child(
                row()
                    .w_full()
                    .gap(8.0)
                    .child(col().flex_1().child(labeled_input(
                        "Username",
                        &form.username,
                        "sa",
                        ConnectField::Username,
                        ctx,
                    )))
                    .child(col().flex_1().child(
                        col()
                            .w_full()
                            .gap(4.0)
                            .child(
                                row()
                                    .w_full()
                                    .justify_between()
                                    .items_center()
                                    .child(
                                        text("Password (in-memory only)")
                                            .font_size(11.0)
                                            .bold()
                                            .color(t.text_secondary),
                                    )
                                    .child(z_button_ghost(
                                        if form.password.password { "Show" } else { "Hide" },
                                        AppCommand::ToggleConnectPasswordMask.to_id(),
                                        t,
                                    )),
                            )
                            .child(z_text_input_state(
                                &form.password,
                                "••••••••",
                                AppCommand::FocusConnectField(ConnectField::Password).to_id(),
                                t,
                            )),
                    )),
            );
        }

        fields = fields.child(
            row()
                .w_full()
                .gap(16.0)
                .child(z_checkbox(
                    "Trust Server Certificate",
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

    let mut modal = col()
        .w(540.0)
        .p(16.0)
        .gap(12.0)
        .rounded(10.0)
        .bg(t.bg_card)
        .border(1.0, t.border_default)
        .elevation_overlay(t.is_dark)
        .stop_pointer()
        .focus_trap()
        .child(
            row()
                .w_full()
                .justify_between()
                .items_center()
                .child(
                    text("Connect Database Server")
                        .font_size(14.0)
                        .bold()
                        .color(t.text_primary),
                )
                .child(z_button_ghost("Esc", AppCommand::CloseOverlay.to_id(), t)),
        );

    if !app.saved_profiles.is_empty() {
        let mut saved_row = row().w_full().gap(6.0).items_center();
        for (idx, profile) in app.saved_profiles.iter().take(4).enumerate() {
            saved_row = saved_row.child(z_button_secondary(
                &profile.name,
                AppCommand::SelectSavedProfile(idx).to_id(),
                t,
            ));
        }
        modal = modal.child(saved_row);
    }

    modal = modal
        .child(
            row()
                .w_full()
                .justify_between()
                .items_center()
                .child(z_segmented_control(
                    &[
                        ("SQL Server (MSSQL)", AppCommand::SelectConnectKind(DbKind::Mssql).to_id()),
                        ("SQLite", AppCommand::SelectConnectKind(DbKind::Sqlite).to_id()),
                    ],
                    kind_idx,
                    t,
                ))
                .child(
                    box_el()
                        .on_click(AppCommand::CycleConnectEnv.to_id())
                        .child(z_status_pill(form.env.as_str(), env_tone, t)),
                ),
        )
        .child(fields)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(spacer())
                .child(z_button_secondary(
                    "Cancel",
                    AppCommand::CloseOverlay.to_id(),
                    t,
                ))
                .child(z_button_primary(
                    "Connect",
                    AppCommand::SubmitConnect.to_id(),
                    t,
                )),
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
        .child(box_el().h(64.0))
        .child(modal)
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
        .child(text(label).font_size(11.0).bold().color(t.text_secondary))
        .child(z_text_input_state(
            state,
            placeholder,
            AppCommand::FocusConnectField(field).to_id(),
            t,
        ))
}
