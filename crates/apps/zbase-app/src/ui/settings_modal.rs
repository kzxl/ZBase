use crate::app::command::AppCommand;
use crate::app::state::ActiveOverlay;
use crate::app::ZBaseApp;
use crate::platform::config::Language;
use zero_ui::{
    box_el, col, row, text, z_button_ghost, z_segmented_control, Element, UiContext,
};

pub fn view_settings_modal(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    if !matches!(app.overlay, ActiveOverlay::SettingsModal) {
        return box_el();
    }

    let s = app.tr();
    let lang_idx = match app.language {
        Language::En => 0,
        Language::Vi => 1,
    };
    let theme_idx = if app.dark_theme { 0 } else { 1 };
    let cfg_path = app.config_path.display().to_string();

    let modal = col()
        .w(460.0)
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
                        .child(text(s.language_label).font_size(12.5).color(t.text_primary))
                        .child(text(s.language_desc).font_size(11.0).color(t.text_muted)),
                )
                .child(z_segmented_control(
                    &[
                        ("English", AppCommand::SelectLanguage(Language::En).to_id()),
                        ("Tieng Viet", AppCommand::SelectLanguage(Language::Vi).to_id()),
                    ],
                    lang_idx,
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
