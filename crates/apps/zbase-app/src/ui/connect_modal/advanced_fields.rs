use super::fields::labeled_input;
use crate::app::command::{AppCommand, ConnectField};
use crate::app::connect_state::ConnectFormState;
use crate::app::v4::connect_ext::SshAuthChoice;
use zbase_core::{DbKind, SslMode};
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_button_secondary, z_checkbox, z_icon,
    z_text_input_state, CursorKind, Element, UiContext, ZIcon,
};

pub(super) fn render_ssl_and_ssh_section(form: &ConnectFormState, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let mut out = col().w_full().gap(6.0);

    if matches!(
        form.db_kind,
        DbKind::Postgres | DbKind::Mysql | DbKind::Mssql | DbKind::Mongo
    ) {
        let ssl_row = row()
            .w_full()
            .gap(8.0)
            .items_end()
            .child(
                col()
                    .w(136.0)
                    .gap(4.0)
                    .child(text("SSL Mode").font_size(11.0).bold().color(t.text_secondary))
                    .child(
                        row()
                            .w_full()
                            .h(30.0)
                            .px(8.0)
                            .rounded(6.0)
                            .bg(t.bg_input)
                            .hover_bg(t.bg_hover)
                            .border(1.0, t.border_default)
                            .items_center()
                            .justify_between()
                            .cursor(CursorKind::Pointer)
                            .on_click(AppCommand::CycleConnectSslMode.to_id())
                            .child(
                                text(form.ssl_mode.as_str())
                                    .font_size(11.5)
                                    .color(t.text_primary),
                            )
                            .child(z_icon(ZIcon::ChevronDown, 10.0, t.text_muted)),
                    ),
            )
            .child(
                row()
                    .flex_1()
                    .min_w(0.0)
                    .gap(6.0)
                    .items_end()
                    .child(col().flex_1().min_w(0.0).child(labeled_input(
                        "CA Certificate (optional PEM)",
                        &form.ca_cert_path,
                        match form.ssl_mode {
                            SslMode::VerifyCa | SslMode::VerifyFull => "/path/to/ca.pem",
                            _ => "optional",
                        },
                        ConnectField::CaCert,
                        ctx,
                    )))
                    .child(z_button_secondary(
                        "Browse",
                        AppCommand::BrowseSslCaCert.to_id(),
                        t,
                    )),
            );
        out = out.child(ssl_row);
    }

    let ssh_badge = if form.ssh.enabled {
        "ON"
    } else if form.ssh.section_open {
        "Hide"
    } else {
        "Configure"
    };
    let ssh_header = row()
        .w_full()
        .h(26.0)
        .px(8.0)
        .rounded(6.0)
        .bg(t.bg_input)
        .hover_bg(t.bg_hover)
        .border(
            1.0,
            if form.ssh.enabled {
                t.primary_accent.with_alpha(0.5)
            } else {
                t.border_subtle
            },
        )
        .items_center()
        .gap(6.0)
        .cursor(CursorKind::Pointer)
        .on_click(AppCommand::ToggleSshSection.to_id())
        .child(z_icon(
            if form.ssh.section_open {
                ZIcon::ChevronDown
            } else {
                ZIcon::ChevronRight
            },
            10.0,
            t.text_muted,
        ))
        .child(
            text("SSH Bastion Tunnel")
                .font_size(11.5)
                .bold()
                .color(t.text_secondary),
        )
        .child(spacer())
        .child(text(ssh_badge).font_size(10.5).color(if form.ssh.enabled {
            t.primary_accent
        } else {
            t.text_muted
        }));

    out = out.child(ssh_header);

    if form.ssh.section_open {
        let mut box_ssh = col()
            .w_full()
            .p(8.0)
            .gap(6.0)
            .rounded(6.0)
            .bg(t.bg_input)
            .border(1.0, t.border_subtle)
            .child(
                row()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(z_checkbox(
                        "Enable SSH Port Forwarding",
                        form.ssh.enabled,
                        AppCommand::ToggleSshEnabled.to_id(),
                        t,
                    ))
                    .child(z_button_ghost(
                        &format!("Auth: {}", form.ssh.auth_choice.label()),
                        AppCommand::CycleSshAuthKind.to_id(),
                        t,
                    )),
            )
            .child(
                row()
                    .w_full()
                    .gap(6.0)
                    .child(col().flex_1().min_w(0.0).child(labeled_input(
                        "Bastion Host",
                        &form.ssh.host,
                        "bastion.example.com",
                        ConnectField::SshHost,
                        ctx,
                    )))
                    .child(col().w(72.0).child(labeled_input(
                        "Port",
                        &form.ssh.port,
                        "22",
                        ConnectField::SshPort,
                        ctx,
                    )))
                    .child(col().w(120.0).child(labeled_input(
                        "SSH User",
                        &form.ssh.username,
                        "ubuntu",
                        ConnectField::SshUser,
                        ctx,
                    ))),
            );

        if form.ssh.auth_choice == SshAuthChoice::PrivateKey {
            box_ssh = box_ssh.child(
                row()
                    .w_full()
                    .gap(6.0)
                    .items_end()
                    .child(col().flex_1().min_w(0.0).child(labeled_input(
                        "Private Key Path",
                        &form.ssh.key_path,
                        "~/.ssh/id_ed25519",
                        ConnectField::SshKeyPath,
                        ctx,
                    )))
                    .child(z_button_secondary(
                        "Browse",
                        AppCommand::BrowseSshKey.to_id(),
                        t,
                    )),
            );
        }
        if form.ssh.auth_choice != SshAuthChoice::Agent {
            let sec_ph = if form.ssh.secret_stored_unchanged {
                "•••••••• (saved)"
            } else if form.ssh.auth_choice == SshAuthChoice::PrivateKey {
                "Key passphrase (optional)"
            } else {
                "SSH password"
            };
            let mask_lbl = if form.ssh.secret.password {
                "Show"
            } else {
                "Hide"
            };
            box_ssh = box_ssh.child(
                row()
                    .w_full()
                    .gap(8.0)
                    .items_end()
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
                                        text("SSH Password / Passphrase")
                                            .font_size(11.0)
                                            .bold()
                                            .color(t.text_secondary),
                                    )
                                    .child(
                                        box_el()
                                            .h(18.0)
                                            .px(5.0)
                                            .rounded(4.0)
                                            .hover_bg(t.bg_hover)
                                            .cursor(CursorKind::Pointer)
                                            .on_click(AppCommand::ToggleSshSecretMask.to_id())
                                            .child(
                                                text(mask_lbl)
                                                    .font_size(10.5)
                                                    .color(t.primary_accent),
                                            ),
                                    ),
                            )
                            .child(z_text_input_state(
                                &form.ssh.secret,
                                sec_ph,
                                AppCommand::FocusConnectField(ConnectField::SshSecret).to_id(),
                                t,
                            )),
                    )
                    .child(box_el().p(4.0).child(z_checkbox(
                        "Remember SSH secret",
                        form.ssh.save_secret,
                        AppCommand::ToggleSshSaveSecret.to_id(),
                        t,
                    ))),
            );
        }
        out = out.child(box_ssh);
    }

    out
}
