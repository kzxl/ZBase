use crate::app::command::{AppCommand, ConnectField};
use crate::app::connect_state::{ConnectEnvFilter, CM_VISIBLE_CAP};
use crate::app::ZBaseApp;
use zbase_core::{ConnectionProfile, EnvTier};
use zero_ui::{
    box_el, col, row, text, z_status_pill, z_text_input_state, Color, CursorKind, Element,
    StatusTone, UiContext, ZTheme,
};

pub(super) fn render_master_list(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let s = app.tr();
    let form = &app.connect_form;
    let filtered = app.filtered_profile_indices(&form.filter.value, form.env_filter);
    let max_scroll = filtered.len().saturating_sub(CM_VISIBLE_CAP);
    let start = form.list_scroll.min(max_scroll);
    let end = (start + CM_VISIBLE_CAP).min(filtered.len());
    let pinned_count = app.saved_profiles.iter().filter(|p| p.pinned).count();

    let chips = [
        (s.filter_all, ConnectEnvFilter::All),
        (s.pinned_label, ConnectEnvFilter::Pinned),
        ("DEV", ConnectEnvFilter::Dev),
        ("STG", ConnectEnvFilter::Staging),
        ("PRD", ConnectEnvFilter::Prod),
    ];
    let mut chip_row = row().w_full().gap(4.0).items_center();
    for (label, fkind) in chips {
        let active = form.env_filter == fkind;
        chip_row = chip_row.child(
            box_el()
                .h(20.0)
                .px(6.0)
                .rounded(4.0)
                .items_center()
                .justify_center()
                .bg(if active { t.selection_bg } else { t.bg_input })
                .border(1.0, if active { t.primary_accent } else { t.border_subtle })
                .hover_bg(t.bg_hover)
                .cursor(CursorKind::Pointer)
                .on_click(AppCommand::SetConnectEnvFilter(fkind).to_id())
                .child(
                    text(label)
                        .font_size(10.0)
                        .when(active, |el| el.bold().color(t.primary_accent))
                        .when(!active, |el| el.color(t.text_secondary)),
                ),
        );
    }

    let list_body = if app.saved_profiles.is_empty() {
        col()
            .w_full()
            .h(240.0)
            .justify_center()
            .items_center()
            .gap(6.0)
            .rounded(6.0)
            .bg(t.bg_input)
            .child(
                text(s.no_saved_connections)
                    .font_size(11.5)
                    .color(t.text_muted),
            )
    } else if filtered.is_empty() {
        col()
            .w_full()
            .h(240.0)
            .justify_center()
            .items_center()
            .gap(6.0)
            .rounded(6.0)
            .bg(t.bg_input)
            .child(
                text("No matching connections.")
                    .font_size(11.5)
                    .color(t.text_muted),
            )
    } else {
        let mut items_col = col().flex_1().min_w(0.0).gap(4.0).clip();
        for &real_idx in &filtered[start..end] {
            let p = &app.saved_profiles[real_idx];
            let editing = form.editing_profile_id.as_deref() == Some(p.id.as_str());
            let active = app.active_profile_id.as_deref() == Some(p.id.as_str());
            items_col = items_col.child(render_profile_row(
                real_idx,
                p,
                editing,
                active,
                s.pinned_label,
                t,
            ));
        }
        let mut wrap = row().w_full().h(364.0).gap(4.0).clip().child(items_col);
        if filtered.len() > CM_VISIBLE_CAP {
            let total = filtered.len();
            let vis_h = (CM_VISIBLE_CAP as f32 * 42.0).max(120.0);
            let thumb_h = (vis_h * (CM_VISIBLE_CAP as f32 / total as f32)).max(20.0);
            let ratio = if max_scroll > 0 {
                start as f32 / max_scroll as f32
            } else {
                0.0
            };
            let thumb_top = (vis_h - thumb_h).max(0.0) * ratio;
            let mut track = col()
                .w(8.0)
                .h_full()
                .p(1.0)
                .rounded(4.0)
                .bg(t.bg_input)
                .cursor(CursorKind::Pointer)
                .on_drag(AppCommand::ConnectListScrollTrack.to_id())
                .on_click(AppCommand::ConnectListScrollTrack.to_id());
            if thumb_top > 0.5 {
                track = track.child(box_el().w(6.0).h(thumb_top));
            }
            track = track.child(box_el().w(6.0).h(thumb_h).rounded(3.0).bg(t.border_default));
            wrap = wrap.child(track);
        }
        wrap
    };

    col()
        .w(255.0)
        .no_shrink()
        .gap(8.0)
        .child(z_text_input_state(
            &form.filter,
            s.filter_connections,
            AppCommand::FocusConnectField(ConnectField::Filter).to_id(),
            t,
        ))
        .child(chip_row)
        .child(list_body)
        .child(
            text(format!(
                "{} saved · {} pinned",
                app.saved_profiles.len(),
                pinned_count
            ))
            .font_size(10.5)
            .mono()
            .color(t.text_muted),
        )
}

fn render_profile_row(
    idx: usize,
    profile: &ConnectionProfile,
    editing: bool,
    active: bool,
    pin_label: &str,
    t: &ZTheme,
) -> Element {
    let (env_short, env_tone) = match profile.env {
        EnvTier::Dev => ("DEV", StatusTone::Success),
        EnvTier::Staging => ("STG", StatusTone::Warning),
        EnvTier::Prod => ("PRD", StatusTone::Danger),
    };
    let mut r = row()
        .w_full()
        .h(42.0)
        .px(6.0)
        .gap(6.0)
        .rounded(5.0)
        .bg(if editing { t.selection_bg } else { t.bg_input })
        .border(
            1.0,
            if editing {
                t.primary_accent
            } else {
                Color::TRANSPARENT
            },
        )
        .hover_bg(t.bg_hover)
        .items_center()
        .clip()
        .child(
            box_el()
                .px(4.0)
                .py(1.0)
                .rounded(3.0)
                .bg(if profile.pinned {
                    t.primary_accent.with_alpha(0.18)
                } else {
                    t.bg_card
                })
                .cursor(CursorKind::Pointer)
                .on_click(AppCommand::TogglePinProfile(idx).to_id())
                .child(
                    text(pin_label)
                        .font_size(9.0)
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
                .on_click(AppCommand::SelectSavedProfile(idx).to_id())
                .child(
                    text(&profile.name)
                        .font_size(11.5)
                        .bold()
                        .truncate()
                        .color(t.text_primary),
                )
                .child(
                    text(profile.display_subtitle())
                        .font_size(9.5)
                        .mono()
                        .truncate()
                        .color(t.text_muted),
                ),
        );

    if active {
        r = r.child(z_status_pill("ACTIVE", StatusTone::Success, t));
    }
    r
}
