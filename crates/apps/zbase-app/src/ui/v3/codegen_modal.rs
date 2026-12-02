use crate::app::command::AppCommand;
use crate::app::state::ActiveOverlay;
use crate::app::ZBaseApp;
use zbase_core::ModelLang;
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_button_primary, z_toggle_button, Element,
    UiContext,
};

pub fn view_codegen_modal(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    if !matches!(app.overlay, ActiveOverlay::CodegenModal) {
        return box_el();
    }
    let v3 = app.tr_v3();
    let active_lang = app.v2.v3.codegen.lang;

    let mut lang_bar = row().w_full().gap(6.0).items_center();
    for lang in ModelLang::ALL {
        lang_bar = lang_bar.child(z_toggle_button(
            lang.label(),
            lang == active_lang,
            AppCommand::SelectCodegenLang(lang).to_id(),
            t,
        ));
    }

    let mut code_lines = col()
        .w_full()
        .flex_1()
        .min_h(0.0)
        .p(10.0)
        .gap(2.0)
        .rounded(8.0)
        .bg(t.bg_input)
        .border(1.0, t.border_subtle)
        .clip();
    for line in app.v2.v3.codegen.code.lines().take(28) {
        let display = if line.is_empty() { " " } else { line };
        code_lines = code_lines.child(
            text(display)
                .font_size(11.5)
                .mono()
                .truncate()
                .color(t.text_primary),
        );
    }

    let modal = col()
        .w(740.0)
        .h(520.0)
        .p(16.0)
        .gap(10.0)
        .rounded(12.0)
        .bg(t.bg_card)
        .border(1.0, t.border_default)
        .elevation_overlay(t.is_dark)
        .stop_pointer()
        .focus_trap()
        .child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(text(v3.codegen_title).font_size(14.5).bold().color(t.text_primary))
                .child(spacer())
                .child(z_button_primary(
                    v3.copy_model,
                    AppCommand::CopyGeneratedModel.to_id(),
                    t,
                ))
                .child(z_button_ghost("Esc", AppCommand::CloseOverlay.to_id(), t)),
        )
        .child(lang_bar)
        .child(code_lines);

    box_el()
        .absolute()
        .top(0.0)
        .left(0.0)
        .fill()
        .z_index(92)
        .items_center()
        .stop_pointer()
        .on_click(AppCommand::CloseOverlay.to_id())
        .child(box_el().h(52.0))
        .child(modal)
}
