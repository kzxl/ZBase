use crate::app::ZBaseApp;
use zero_ui::{row, spacer, text, Element, UiContext};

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
        .and_then(|tab| tab.output.as_ref())
        .map(|o| o.elapsed_ms)
        .unwrap_or(0);

    row()
        .w_full()
        .h(26.0)
        .px(12.0)
        .gap(12.0)
        .items_center()
        .bg(t.bg_card)
        .border_top(1.0, t.border_subtle)
        .child(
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
        .child(spacer())
        .child(
            text(format!(
                "ZeroUI {} nodes | {:.0}x{:.0}",
                ctx.node_count, ctx.window_size.0, ctx.window_size.1
            ))
            .font_size(11.0)
            .mono()
            .color(t.text_muted),
        )
}
