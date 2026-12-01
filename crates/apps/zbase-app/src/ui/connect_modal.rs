use crate::app::command::{AppCommand, ConnectField};
use crate::app::state::ActiveOverlay;
use crate::app::ZBaseApp;
use zbase_core::DbKind;
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_button_primary, z_button_secondary,
    z_checkbox, z_icon, z_segmented_control, z_status_pill, z_text_input_state, CursorKind,
    Element, StatusTone, UiContext, ZIcon,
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
        let mut saved_col = col().w_full().gap(4.0);
        for (idx, profile) in app.saved_profiles.iter().take(6).enumerate() {
            let kind_tag = profile.kind.as_str().to_uppercase();
            saved_col = saved_col.child(
                row()
                    .w_full()
                    .px(8.0)
                    .py(4.0)
                    .gap(6.0)
                    .rounded(5.0)
                    .bg(t.bg_input)
                    .hover_bg(t.bg_hover)
                    .items_center()
                    .child(
                        row()
                            .flex_1()
                            .min_w(0.0)
                            .gap(6.0)
                            .items_center()
                            .cursor(CursorKind::Pointer)
                            .on_click(AppCommand::SelectSavedProfile(idx).to_id())
                            .child(z_status_pill(&kind_tag, StatusTone::Neutral, t))
                            .child(
                                text(&profile.name)
                                    .font_size(11.5)
                                    .truncate()
                                    .color(t.text_primary),
                            ),
                    )
                    .child(
                        box_el()
                            .w(18.0)
                            .h(18.0)
                            .rounded(4.0)
                            .items_center()
                            .justify_center()
                            .hover_bg(t.bg_active)
                            .cursor(CursorKind::Pointer)
                            .on_click(AppCommand::DeleteSavedProfile(idx).to_id())
                            .child(z_icon(ZIcon::Close, 10.0, t.text_muted)),
                    ),
            );
        }
        modal = modal.child(saved_col);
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
        .child(fields);

    if form.testing {
        modal = modal.child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(z_status_pill("TESTING", StatusTone::Info, t))
                .child(text("Probing server connection...").font_size(11.5).color(t.text_secondary)),
        );
    } else if let Some((ok, ref msg)) = form.test_status {
        let (pill, tone) = if ok {
            ("OK", StatusTone::Success)
        } else {
            ("FAIL", StatusTone::Danger)
        };
        modal = modal.child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(z_status_pill(pill, tone, t))
                .child(
                    text(msg)
                        .font_size(11.5)
                        .truncate()
                        .color(if ok { t.text_primary } else { t.danger }),
                ),
        );
    }

    modal = modal.child(
        row()
            .w_full()
            .gap(8.0)
            .items_center()
            .child(z_button_secondary(
                "Test",
                AppCommand::TestConnect.to_id(),
                t,
            ))
            .child(z_button_secondary(
                "Save",
                AppCommand::SaveConnectProfile.to_id(),
                t,
            ))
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
