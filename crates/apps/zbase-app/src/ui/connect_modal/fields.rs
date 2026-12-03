use crate::app::command::{AppCommand, ConnectField};
use crate::app::connect_state::{ConnectFormState, PasswordState};
use crate::platform::i18n::Strings;
use zbase_core::DbKind;
use zero_ui::{
    box_el, col, row, text, z_checkbox, z_icon, z_text_input_state, Color, CursorKind, Element,
    UiContext, ZIcon, ZTheme,
};

const ALL_KINDS: [DbKind; 5] = [
    DbKind::Mssql,
    DbKind::Postgres,
    DbKind::Mysql,
    DbKind::Mongo,
    DbKind::Sqlite,
];

fn kind_meta(kind: DbKind) -> (&'static str, &'static str) {
    match kind {
        DbKind::Mssql => ("MSSQL", "SQL Server"),
        DbKind::Postgres => ("PG", "PostgreSQL"),
        DbKind::Mysql => ("MySQL", "MySQL / MariaDB"),
        DbKind::Mongo => ("Mongo", "MongoDB"),
        DbKind::Sqlite => ("SQLite", "SQLite (Local)"),
    }
}

pub(super) fn render_kind_picker(kind: DbKind, expanded: bool, t: &ZTheme) -> Element {
    let (badge, label) = kind_meta(kind);
    let mut wrap = col().flex_1().min_w(0.0).child(
        row()
            .w_full()
            .h(30.0)
            .px(8.0)
            .gap(6.0)
            .rounded(6.0)
            .bg(t.bg_input)
            .hover_bg(t.bg_hover)
            .active_bg(t.bg_active)
            .cursor(CursorKind::Pointer)
            .border(
                1.0,
                if expanded {
                    t.primary_accent
                } else {
                    t.border_default
                },
            )
            .items_center()
            .clip()
            .on_click(AppCommand::ToggleConnectKindPicker.to_id())
            .child(
                box_el()
                    .no_shrink()
                    .px(5.0)
                    .py(1.0)
                    .rounded(4.0)
                    .bg(t.primary_accent.with_alpha(0.14))
                    .child(text(badge).font_size(10.0).bold().color(t.primary_accent)),
            )
            .child(
                text(label)
                    .font_size(12.0)
                    .flex_1()
                    .min_w(0.0)
                    .h(16.0)
                    .truncate()
                    .color(t.text_primary),
            )
            .child(box_el().no_shrink().child(z_icon(
                if expanded {
                    ZIcon::ChevronUp
                } else {
                    ZIcon::ChevronDown
                },
                10.0,
                t.text_muted,
            ))),
    );

    if expanded {
        let menu_h = (ALL_KINDS.len() as f32) * 28.0
            + ((ALL_KINDS.len().saturating_sub(1)) as f32) * 2.0
            + 10.0;
        let mut menu = col()
            .absolute()
            .top(34.0)
            .left(0.0)
            .w(260.0)
            .h(menu_h)
            .p(4.0)
            .gap(2.0)
            .rounded(6.0)
            .bg(t.bg_card)
            .border(1.0, t.border_default)
            .elevation_overlay(t.is_dark)
            .clip()
            .stop_pointer()
            .portal()
            .z_index(96);
        for opt in ALL_KINDS {
            let (b, l) = kind_meta(opt);
            let selected = opt == kind;
            menu = menu.child(
                row()
                    .w_full()
                    .h(28.0)
                    .no_shrink()
                    .px(8.0)
                    .gap(8.0)
                    .rounded(4.0)
                    .bg(if selected {
                        t.selection_bg
                    } else {
                        Color::TRANSPARENT
                    })
                    .hover_bg(t.bg_hover)
                    .items_center()
                    .clip()
                    .cursor(CursorKind::Pointer)
                    .on_click(AppCommand::SelectConnectKind(opt).to_id())
                    .child(
                        box_el().w(44.0).no_shrink().child(
                            text(b).font_size(10.0).bold().color(if selected {
                                t.primary_accent
                            } else {
                                t.text_muted
                            }),
                        ),
                    )
                    .child(
                        text(l)
                            .font_size(12.0)
                            .flex_1()
                            .min_w(0.0)
                            .h(16.0)
                            .truncate()
                            .color(if selected {
                                t.primary_accent
                            } else {
                                t.text_primary
                            }),
                    ),
            );
        }
        wrap = wrap.child(menu);
    }

    wrap
}

pub(super) fn render_remote_fields(
    form: &ConnectFormState,
    s: &Strings,
    ctx: &UiContext,
) -> Element {
    let t = &ctx.theme;
    let port_ph = form.db_kind.default_port().to_string();
    let db_ph = match form.db_kind {
        DbKind::Mssql => "master",
        DbKind::Postgres => "postgres",
        DbKind::Mysql => "mysql",
        DbKind::Mongo => "test",
        DbKind::Sqlite => "main",
    };

    let mut top_row = row()
        .w_full()
        .gap(8.0)
        .child(col().w(92.0).child(labeled_input(
            "Port",
            &form.port,
            &port_ph,
            ConnectField::Port,
            ctx,
        )))
        .child(col().flex_1().child(labeled_input(
            "Database",
            &form.database,
            db_ph,
            ConnectField::Database,
            ctx,
        )));

    if form.db_kind == DbKind::Mssql {
        top_row = top_row.child(col().flex_1().child(labeled_input(
            "Instance",
            &form.instance_name,
            "SQLEXPRESS",
            ConnectField::Instance,
            ctx,
        )));
    } else if form.db_kind == DbKind::Mongo {
        top_row = top_row.child(col().flex_1().child(labeled_input(
            "Auth Source",
            &form.instance_name,
            "admin (optional)",
            ConnectField::Instance,
            ctx,
        )));
    }

    let mut out = col().w_full().gap(8.0).child(top_row);
    if form.db_kind == DbKind::Mssql {
        out = out.child(z_checkbox(
            "Windows Integrated Auth (SSPI)",
            form.windows_auth,
            AppCommand::ToggleConnectWindowsAuth.to_id(),
            t,
        ));
    }

    if !(form.db_kind == DbKind::Mssql && form.windows_auth) {
        out = out.child(render_credentials_block(form, s, ctx));
    }

    out.child(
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
    )
}

fn render_credentials_block(
    form: &ConnectFormState,
    s: &Strings,
    ctx: &UiContext,
) -> Element {
    let t = &ctx.theme;
    let user_ph = match form.db_kind {
        DbKind::Mssql => "sa",
        DbKind::Postgres => "postgres",
        DbKind::Mysql => "root",
        DbKind::Mongo => "optional",
        DbKind::Sqlite => "",
    };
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

    col()
        .w_full()
        .gap(8.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_end()
                .child(col().flex_1().min_w(0.0).child(labeled_input(
                    "Username",
                    &form.username,
                    user_ph,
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
        ))
}

pub(super) fn labeled_input(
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
