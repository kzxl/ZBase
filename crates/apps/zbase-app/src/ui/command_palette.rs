use crate::app::command::AppCommand;
use crate::app::palette_ops::palette_catalog;
use crate::app::state::ActiveOverlay;
use crate::app::ZBaseApp;
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_status_pill, z_text_input_state,
    CursorKind, Element, StatusTone, UiContext,
};

pub fn view_command_palette(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    if !matches!(app.overlay, ActiveOverlay::CommandPalette) {
        return box_el();
    }
    let s = app.tr_ext();
    let catalog = palette_catalog();

    let mut list = col().w_full().gap(3.0);
    if app.v2.palette.filtered_indices.is_empty() {
        list = list.child(
            box_el().py(10.0).child(
                text(s.no_matching_commands)
                    .font_size(12.0)
                    .color(t.text_muted),
            ),
        );
    } else {
        for (list_idx, &cat_idx) in app.v2.palette.filtered_indices.iter().take(10).enumerate() {
            let Some(def) = catalog.get(cat_idx) else {
                continue;
            };
            let selected = list_idx == app.v2.palette.selected;
            let mut r = row()
                .w_full()
                .h(28.0)
                .px(8.0)
                .gap(8.0)
                .rounded(5.0)
                .items_center()
                .bg(if selected { t.selection_bg } else { t.bg_card })
                .hover_bg(t.bg_hover)
                .cursor(CursorKind::Pointer)
                .on_click(AppCommand::SelectPaletteCommand(list_idx).to_id())
                .child(z_status_pill(def.category, StatusTone::Neutral, t))
                .child(
                    text((def.label)(s))
                        .font_size(12.0)
                        .flex_1()
                        .truncate()
                        .when(selected, |el| el.bold().color(t.primary_accent))
                        .when(!selected, |el| el.color(t.text_primary)),
                );
            if !def.shortcut.is_empty() {
                r = r.child(
                    text(def.shortcut)
                        .font_size(10.5)
                        .mono()
                        .color(t.text_muted),
                );
            }
            list = list.child(r);
        }
    }

    let modal = col()
        .w(540.0)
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
                .items_center()
                .child(
                    text(s.command_palette)
                        .font_size(13.5)
                        .bold()
                        .color(t.text_primary),
                )
                .child(spacer())
                .child(z_button_ghost("Esc", AppCommand::CloseOverlay.to_id(), t)),
        )
        .child(z_text_input_state(
            &app.v2.palette.input,
            s.palette_placeholder,
            AppCommand::FocusPaletteInput.to_id(),
            t,
        ))
        .child(list);

    box_el()
        .absolute()
        .top(0.0)
        .left(0.0)
        .fill()
        .z_index(92)
        .items_center()
        .stop_pointer()
        .on_click(AppCommand::CloseOverlay.to_id())
        .child(box_el().h(64.0))
        .child(modal)
}
