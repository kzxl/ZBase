use crate::app::command::AppCommand;
use crate::app::state::ActiveOverlay;
use crate::app::ZBaseApp;
use zero_ui::{
    box_el, col, row, text, z_button_ghost, z_button_secondary, z_list_item, z_text_input_state,
    Element, UiContext,
};

pub fn view_history_modal(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    if !matches!(app.overlay, ActiveOverlay::HistoryModal) {
        return box_el();
    }

    let mut list = col().w_full().gap(4.0);
    if app.history.entries.is_empty() {
        list = list.child(
            text("No executed SQL queries recorded yet.")
                .font_size(12.0)
                .color(t.text_muted),
        );
    } else {
        for (idx, entry) in app.history.entries.iter().take(8).enumerate() {
            let preview: String = entry
                .sql
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            let subtitle = match entry.error {
                Some(ref err) => format!("{} · ERR: {err}", entry.database),
                None => entry.database.clone(),
            };
            let meta = if entry.ok {
                format!("{}ms · {}r", entry.elapsed_ms, entry.row_count)
            } else {
                "ERR".to_string()
            };
            list = list.child(z_list_item(
                &preview,
                &subtitle,
                &meta,
                idx == app.history.selected,
                AppCommand::SelectHistoryEntry(idx).to_id(),
                t,
            ));
        }
    }

    let modal = col()
        .w(620.0)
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
                    text("Query History (Ctrl+H)")
                        .font_size(13.0)
                        .bold()
                        .color(t.text_primary),
                )
                .child(
                    row()
                        .gap(6.0)
                        .items_center()
                        .child(z_button_secondary(
                            "Clear",
                            AppCommand::ClearHistory.to_id(),
                            t,
                        ))
                        .child(z_button_ghost("Esc", AppCommand::CloseOverlay.to_id(), t)),
                ),
        )
        .child(z_text_input_state(
            &app.history.input,
            "Filter by SQL keyword or database name...",
            AppCommand::FocusHistoryInput.to_id(),
            t,
        ))
        .child(list)
        .child(
            text("Up/Down navigate · Enter open in tab · Esc close")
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
        .child(box_el().h(72.0))
        .child(modal)
}
