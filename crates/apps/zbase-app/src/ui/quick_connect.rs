use crate::app::command::AppCommand;
use crate::app::connect_state::{ConnectEnvFilter, QC_VISIBLE_CAP};
use crate::app::state::ActiveOverlay;
use crate::app::ZBaseApp;
use zbase_core::{ConnectionProfile, EnvTier};
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_button_primary, z_button_secondary,
    z_checkbox, z_status_pill, z_text_input_state, Color, CursorKind, Element, StatusTone,
    UiContext, ZTheme,
};

pub fn view_quick_connect(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    if !matches!(app.overlay, ActiveOverlay::QuickConnect) {
        return box_el();
    }

    let s = app.tr();
    let filtered = app.filtered_profile_indices(&app.quick_connect.input.value, ConnectEnvFilter::All);
    let total = app.saved_profiles.len();
    let start = app
        .quick_connect
        .scroll
        .min(filtered.len().saturating_sub(QC_VISIBLE_CAP));
    let end = (start + QC_VISIBLE_CAP).min(filtered.len());

    let body = if app.saved_profiles.is_empty() {
        col()
            .w_full()
            .py(18.0)
            .gap(10.0)
            .items_center()
            .justify_center()
            .child(
                text(s.no_saved_connections)
                    .font_size(12.0)
                    .color(t.text_muted),
            )
            .child(z_button_primary(
                s.new_connection,
                AppCommand::NewConnectProfile.to_id(),
                t,
            ))
    } else if filtered.is_empty() {
        col()
            .w_full()
            .py(18.0)
            .gap(10.0)
            .items_center()
            .justify_center()
            .child(
                text("No matching connections.")
                    .font_size(12.0)
                    .color(t.text_muted),
            )
            .child(z_button_secondary(
                s.manage_connections,
                AppCommand::OpenConnectModal.to_id(),
                t,
            ))
    } else {
        let mut list = col().w_full().gap(4.0);
        for (vis_pos, &real_idx) in filtered[start..end].iter().enumerate() {
            let abs_pos = start + vis_pos;
            let profile = &app.saved_profiles[real_idx];
            let selected = abs_pos == app.quick_connect.selected;
            let is_active = app.active_profile_id.as_deref() == Some(profile.id.as_str());
            let needs_key = profile.requires_password()
                && !profile.save_password
                && app
                    .session_secrets
                    .get(&profile.id)
                    .and_then(|sec| sec.password.as_deref())
                    .is_none_or(str::is_empty);

            list = list.child(render_qc_row(
                app,
                real_idx,
                profile,
                selected,
                is_active,
                needs_key,
                t,
            ));

            if app.quick_connect.password_prompt == Some(real_idx) {
                list = list.child(
                    row()
                        .w_full()
                        .px(10.0)
                        .py(6.0)
                        .gap(8.0)
                        .rounded(6.0)
                        .bg(t.bg_input)
                        .border(1.0, t.primary_accent)
                        .items_center()
                        .child(col().flex_1().min_w(0.0).child(z_text_input_state(
                            &app.quick_connect.password_input,
                            "Enter password to connect...",
                            AppCommand::FocusQuickConnectPassword.to_id(),
                            t,
                        )))
                        .child(z_checkbox(
                            s.remember_short,
                            app.quick_connect.remember_password,
                            AppCommand::ToggleQuickConnectRemember.to_id(),
                            t,
                        ))
                        .child(z_button_primary(
                            s.connect,
                            AppCommand::SubmitQuickConnectPassword.to_id(),
                            t,
                        ))
                        .child(z_button_ghost(
                            "Cancel",
                            AppCommand::CancelQuickConnectPassword.to_id(),
                            t,
                        )),
                );
            }
        }
        list
    };

    let modal = col()
        .w(580.0)
        .p(14.0)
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
                .justify_between()
                .items_center()
                .gap(8.0)
                .child(
                    text(s.quick_connect)
                        .font_size(13.0)
                        .bold()
                        .color(t.text_primary),
                )
                .child(
                    row()
                        .gap(6.0)
                        .items_center()
                        .child(z_button_secondary(
                            s.manage_connections,
                            AppCommand::OpenConnectModal.to_id(),
                            t,
                        ))
                        .child(z_button_ghost("Esc", AppCommand::CloseOverlay.to_id(), t)),
                ),
        )
        .child(z_text_input_state(
            &app.quick_connect.input,
            s.filter_connections,
            AppCommand::FocusQuickConnectInput.to_id(),
            t,
        ))
        .child(body)
        .child(
            row()
                .w_full()
                .items_center()
                .child(
                    text("Up/Down navigate · Enter connect · Esc close")
                        .font_size(10.5)
                        .color(t.text_muted),
                )
                .child(spacer())
                .child(
                    text(format!("{}/{}", filtered.len(), total))
                        .font_size(10.5)
                        .mono()
                        .color(t.text_muted),
                ),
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
        .child(box_el().h(68.0))
        .child(modal)
}

fn render_qc_row(
    app: &ZBaseApp,
    real_idx: usize,
    profile: &ConnectionProfile,
    selected: bool,
    is_active: bool,
    needs_key: bool,
    t: &ZTheme,
) -> Element {
    let s = app.tr();
    let (env_short, env_tone) = env_badge(profile.env);
    let kind_tag = profile.kind.as_str().to_uppercase();
    let subtitle = profile.display_subtitle();

    let mut r = row()
        .w_full()
        .h(38.0)
        .px(8.0)
        .gap(8.0)
        .rounded(6.0)
        .bg(if selected { t.selection_bg } else { t.bg_input })
        .border(
            1.0,
            if selected {
                t.primary_accent
            } else {
                Color::TRANSPARENT
            },
        )
        .hover_bg(t.bg_hover)
        .items_center()
        .child(
            box_el()
                .px(5.0)
                .py(2.0)
                .rounded(4.0)
                .bg(if profile.pinned {
                    t.primary_accent.with_alpha(0.18)
                } else {
                    t.bg_card
                })
                .border(
                    1.0,
                    if profile.pinned {
                        t.primary_accent
                    } else {
                        t.border_subtle
                    },
                )
                .cursor(CursorKind::Pointer)
                .on_click(AppCommand::TogglePinProfile(real_idx).to_id())
                .child(
                    text(s.pinned_label)
                        .font_size(9.5)
                        .bold()
                        .color(if profile.pinned {
                            t.primary_accent
                        } else {
                            t.text_muted
                        }),
                ),
        )
        .child(z_status_pill(env_short, env_tone, t))
        .child(
            col()
                .flex_1()
                .min_w(0.0)
                .gap(1.0)
                .cursor(CursorKind::Pointer)
                .on_click(AppCommand::QuickConnectSelect(real_idx).to_id())
                .child(
                    text(&profile.name)
                        .font_size(12.0)
                        .bold()
                        .truncate()
                        .color(t.text_primary),
                )
                .child(
                    text(subtitle)
                        .font_size(10.5)
                        .mono()
                        .truncate()
                        .color(t.text_muted),
                ),
        );

    if is_active {
        r = r.child(z_status_pill("ACTIVE", StatusTone::Success, t));
    }
    if profile.read_only {
        r = r.child(z_status_pill("RO", StatusTone::Warning, t));
    }
    if needs_key {
        r = r.child(z_status_pill("KEY", StatusTone::Info, t));
    }
    r.child(z_status_pill(&kind_tag, StatusTone::Neutral, t))
}

fn env_badge(env: EnvTier) -> (&'static str, StatusTone) {
    match env {
        EnvTier::Dev => ("DEV", StatusTone::Success),
        EnvTier::Staging => ("STG", StatusTone::Warning),
        EnvTier::Prod => ("PRD", StatusTone::Danger),
    }
}
