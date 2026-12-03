use crate::app::v4::tx_ops::TxState;
use crate::app::ZBaseApp;
use zero_ui::{row, spacer, text, z_status_pill, Element, StatusTone, UiContext};

pub fn view_statusbar(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let active_title = app
        .tabs
        .get(app.active_tab)
        .map(|tab| tab.title.as_str())
        .unwrap_or("-");
    let elapsed = app
        .tabs
        .get(app.active_tab)
        .and_then(|tab| tab.output())
        .map(|o| o.elapsed_ms)
        .unwrap_or(0);
    let rows = app.active_row_count_u64();

    let mut bar = row()
        .w_full()
        .h(26.0)
        .px(12.0)
        .gap(12.0)
        .items_center()
        .bg(t.bg_card)
        .border_top(1.0, t.border_subtle)
        .child(
            text(format!("DB: {}", app.active_db))
                .font_size(11.0)
                .mono()
                .color(t.text_primary),
        );

    if app.active_read_only {
        bar = bar.child(z_status_pill("RO", StatusTone::Warning, t));
    }

    if let Some(tab) = app.tabs.get(app.active_tab) {
        match tab.tx_state {
            TxState::AutoCommit => {}
            TxState::ManualIdle => {
                bar = bar.child(z_status_pill("MANUAL TX", StatusTone::Info, t));
            }
            TxState::ManualOpen { statements } => {
                bar = bar.child(z_status_pill(
                    &format!("OPEN TX ({statements})"),
                    StatusTone::Warning,
                    t,
                ));
            }
        }
    }

    bar.child(
        text(format!("Tab: {active_title}"))
            .font_size(11.0)
            .mono()
            .color(t.text_secondary),
    )
    .child(
        text(format!("Elapsed: {elapsed} ms"))
            .font_size(11.0)
            .mono()
            .color(t.text_muted),
    )
    .child(
        text(format!(
            "Rows: {}",
            crate::ui::result_grid::bars::format_u64_commas(rows)
        ))
        .font_size(11.0)
        .mono()
        .color(t.text_muted),
    )
    .child(spacer())
    .child(
        text(format!("{:.0}x{:.0}", ctx.window_size.0, ctx.window_size.1))
            .font_size(11.0)
            .mono()
            .color(t.text_muted),
    )
}
