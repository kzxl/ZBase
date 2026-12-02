use crate::app::command::AppCommand;
use crate::app::state::ActiveOverlay;
use crate::app::ZBaseApp;
use zero_ui::{
    box_el, col, row, text, z_button_ghost, z_button_primary, z_status_pill, z_text_input_state,
    Color, CursorKind, Element, StatusTone, UiContext,
};

pub fn view_snippets_modal(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    if !matches!(app.overlay, ActiveOverlay::SnippetsModal) {
        return box_el();
    }

    let mut list_col = col().w_full().gap(4.0);
    if app.snippets_modal.entries.is_empty() {
        list_col = list_col.child(
            text("No snippets match. Type a name and click Save Tab to create one.")
                .font_size(12.0)
                .color(t.text_muted),
        );
    } else {
        for (idx, snip) in app.snippets_modal.entries.iter().take(10).enumerate() {
            let selected = idx == app.snippets_modal.selected;
            let preview: String = snip
                .sql
                .lines()
                .map(str::trim)
                .collect::<Vec<_>>()
                .join(" ");
            list_col = list_col.child(
                row()
                    .w_full()
                    .px(8.0)
                    .py(6.0)
                    .gap(8.0)
                    .rounded(5.0)
                    .bg(if selected {
                        t.selection_bg
                    } else {
                        Color::TRANSPARENT
                    })
                    .hover_bg(t.bg_hover)
                    .items_center()
                    .child(
                        row()
                            .flex_1()
                            .min_w(0.0)
                            .gap(8.0)
                            .items_center()
                            .cursor(CursorKind::Pointer)
                            .on_click(AppCommand::SelectSnippet(idx).to_id())
                            .child(z_status_pill(&snip.category, StatusTone::Info, t))
                            .child(
                                col()
                                    .flex_1()
                                    .min_w(0.0)
                                    .gap(2.0)
                                    .child(
                                        text(&snip.name)
                                            .font_size(12.0)
                                            .bold()
                                            .truncate()
                                            .color(t.text_primary),
                                    )
                                    .child(
                                        text(preview)
                                            .font_size(11.0)
                                            .mono()
                                            .truncate()
                                            .color(t.text_muted),
                                    ),
                            ),
                    )
                    .child(z_button_ghost(
                        "Del",
                        AppCommand::DeleteSnippet(idx).to_id(),
                        t,
                    )),
            );
        }
    }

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
                .child(
                    text("SQL Snippets (Ctrl+Shift+S)")
                        .font_size(13.5)
                        .bold()
                        .color(t.text_primary),
                )
                .child(
                    row()
                        .gap(6.0)
                        .child(z_button_primary(
                            "Save Tab",
                            AppCommand::SaveCurrentTabAsSnippet.to_id(),
                            t,
                        ))
                        .child(z_button_ghost("Esc", AppCommand::CloseOverlay.to_id(), t)),
                ),
        )
        .child(z_text_input_state(
            &app.snippets_modal.input,
            "Filter snippets or enter name before Save Tab...",
            AppCommand::FocusSnippetFilter.to_id(),
            t,
        ))
        .child(list_col);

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
