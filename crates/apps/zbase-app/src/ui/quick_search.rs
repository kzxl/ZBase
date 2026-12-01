use crate::app::command::AppCommand;
use crate::app::state::ActiveOverlay;
use crate::app::ZBaseApp;
use zero_ui::{
    box_el, col, row, text, z_button_ghost, z_list_item, z_text_input_state, Element, UiContext,
};

pub fn view_quick_search(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    if !matches!(app.overlay, ActiveOverlay::QuickSearch) {
        return box_el();
    }

    let mut list = col().w_full().gap(4.0);
    if app.quick_search.hits.is_empty() {
        list = list.child(
            text("No matching procedures, views, or functions.")
                .font_size(12.0)
                .color(t.text_muted),
        );
    } else {
        for (idx, hit) in app.quick_search.hits.iter().take(8).enumerate() {
            let title = format!("{}.{}", hit.schema, hit.name);
            list = list.child(z_list_item(
                &title,
                &hit.snippet.replace('\n', " "),
                hit.kind.as_str(),
                idx == app.quick_search.selected,
                AppCommand::SelectSearchHit(idx).to_id(),
                t,
            ));
        }
    }

    let modal = col()
        .w(560.0)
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
                .child(
                    text("Quick Search SP / View (SQLite FTS5)")
                        .font_size(13.0)
                        .bold()
                        .color(t.text_primary),
                )
                .child(z_button_ghost("Esc", AppCommand::CloseOverlay.to_id(), t)),
        )
        .child(z_text_input_state(
            &app.quick_search.input,
            "Type SP name or table inside SP body (e.g. StockLedger)...",
            AppCommand::FocusSearchInput.to_id(),
            t,
        ))
        .child(list)
        .child(
            text("Up/Down navigate · Enter select · Esc close")
                .font_size(10.5)
                .color(t.text_muted),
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
        .child(box_el().h(76.0))
        .child(modal)
}
