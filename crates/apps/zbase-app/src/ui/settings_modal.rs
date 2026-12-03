use crate::app::command::AppCommand;
use crate::app::state::ActiveOverlay;
use crate::app::ZBaseApp;
use crate::platform::config::Language;
use zero_ui::{
    box_el, col, row, text, z_button_ghost, z_button_secondary, z_checkbox, z_segmented_control,
    z_text_input_state, CursorKind, Element, UiContext,
};

pub fn view_settings_modal(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    if !matches!(app.overlay, ActiveOverlay::SettingsModal) {
        return box_el();
    }

    let s = app.tr();
    let theme_idx = if app.dark_theme { 0 } else { 1 };
    let cfg_path = app.config_path.display().to_string();

    let mut lang_grid = col().w_full().gap(6.0);
    for chunk in Language::ALL.chunks(4) {
        let mut grid_row = row().w_full().gap(6.0);
        for &lang in chunk {
            let active = app.language == lang;
            grid_row = grid_row.child(
                row()
                    .flex_1()
                    .min_w(0.0)
                    .h(34.0)
                    .px(8.0)
                    .gap(6.0)
                    .rounded(6.0)
                    .bg(if active { t.selection_bg } else { t.bg_input })
                    .border(
                        1.0,
                        if active {
                            t.primary_accent
                        } else {
                            t.border_subtle
                        },
                    )
                    .hover_bg(t.bg_hover)
                    .cursor(CursorKind::Pointer)
                    .items_center()
                    .on_click(AppCommand::SelectLanguage(lang).to_id())
                    .child(
                        text(lang.code())
                            .font_size(10.0)
                            .mono()
                            .bold()
                            .color(if active {
                                t.primary_accent
                            } else {
                                t.text_muted
                            }),
                    )
                    .child(
                        text(lang.native_name())
                            .font_size(11.5)
                            .flex_1()
                            .truncate()
                            .when(active, |el| el.bold().color(t.primary_accent))
                            .when(!active, |el| el.color(t.text_primary)),
                    ),
            );
        }
        lang_grid = lang_grid.child(grid_row);
    }

    let modal = col()
        .w(520.0)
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
                    text(s.settings)
                        .font_size(14.0)
                        .bold()
                        .color(t.text_primary),
                )
                .child(z_button_ghost("Esc", AppCommand::CloseOverlay.to_id(), t)),
        )
        .child(
            col()
                .w_full()
                .gap(8.0)
                .child(
                    col()
                        .w_full()
                        .gap(2.0)
                        .child(text(s.language_label).font_size(12.5).color(t.text_primary))
                        .child(text(s.language_desc).font_size(11.0).color(t.text_muted)),
                )
                .child(lang_grid),
        )
        .child(
            row()
                .w_full()
                .justify_between()
                .items_center()
                .gap(12.0)
                .child(
                    col()
                        .flex_1()
                        .min_w(0.0)
                        .gap(2.0)
                        .child(text(s.theme_label).font_size(12.5).color(t.text_primary))
                        .child(text(s.theme_desc).font_size(11.0).color(t.text_muted)),
                )
                .child(z_segmented_control(
                    &[
                        (s.theme_dark, AppCommand::SetTheme(true).to_id()),
                        (s.theme_light, AppCommand::SetTheme(false).to_id()),
                    ],
                    theme_idx,
                    t,
                )),
        )
        .child(
            row()
                .w_full()
                .justify_between()
                .items_center()
                .gap(12.0)
                .child(
                    col()
                        .flex_1()
                        .min_w(0.0)
                        .gap(2.0)
                        .child(
                            text(s.startup_reconnect_label)
                                .font_size(12.5)
                                .color(t.text_primary),
                        )
                        .child(
                            text(s.startup_reconnect_desc)
                                .font_size(11.0)
                                .color(t.text_muted),
                        ),
                )
                .child(z_checkbox(
                    "",
                    app.auto_reconnect_last,
                    AppCommand::ToggleAutoReconnect.to_id(),
                    t,
                )),
        )
        .child(
            row()
                .w_full()
                .justify_between()
                .items_center()
                .gap(12.0)
                .child(
                    col()
                        .flex_1()
                        .min_w(0.0)
                        .gap(2.0)
                        .child(text(s.timeout_label).font_size(12.5).color(t.text_primary))
                        .child(
                            text(s.timeout_desc)
                                .font_size(11.0)
                                .color(t.text_muted),
                        ),
                )
                .child(z_button_secondary(
                    &if app.query_timeout_secs == 0 {
                        s.timeout_off.to_string()
                    } else {
                        format!("{}s", app.query_timeout_secs)
                    },
                    AppCommand::CycleQueryTimeout.to_id(),
                    t,
                )),
        )
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(
                    text(app.tr_ext().git_repo_label)
                        .font_size(12.5)
                        .color(t.text_primary),
                )
                .child(
                    text(app.tr_ext().git_repo_desc)
                        .font_size(11.0)
                        .color(t.text_muted),
                )
                .child(
                    row()
                        .w_full()
                        .gap(6.0)
                        .items_center()
                        .child(box_el().flex_1().child(z_text_input_state(
                            &app.v2.settings_git_dir,
                            app.tr_ext().git_repo_label,
                            AppCommand::FocusSettingsGitDir.to_id(),
                            t,
                        )))
                        .child(z_button_secondary(
                            "Browse...",
                            AppCommand::BrowseGitRepoDir.to_id(),
                            t,
                        ))
                        .child(z_button_secondary(
                            app.tr_ext().apply,
                            AppCommand::ApplySettingsGitDir.to_id(),
                            t,
                        )),
                ),
        )
        .child(
            row()
                .w_full()
                .py(6.0)
                .border_top(1.0, t.border_subtle)
                .justify_between()
                .items_center()
                .gap(8.0)
                .child(
                    text(format!("{}: {cfg_path}", s.config_file_label))
                        .font_size(10.5)
                        .mono()
                        .truncate()
                        .color(t.text_muted),
                )
                .child(text("Esc close").font_size(10.5).color(t.text_muted)),
        );

    box_el()
        .absolute()
        .top(0.0)
        .left(0.0)
        .fill()
        .z_index(92)
        .items_center()
        .stop_pointer()
        .on_click(AppCommand::CloseOverlay.to_id())
        .child(box_el().h(72.0))
        .child(modal)
}
