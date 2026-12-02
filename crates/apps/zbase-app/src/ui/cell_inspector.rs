use crate::app::command::AppCommand;
use crate::app::state::ActiveOverlay;
use crate::app::v2_state::CellFormatKind;
use crate::app::ZBaseApp;
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_button_primary, z_button_secondary,
    z_status_pill, Element, StatusTone, UiContext,
};

pub fn view_cell_inspector(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    if !matches!(app.overlay, ActiveOverlay::CellInspector) {
        return box_el();
    }
    let Some(ref info) = app.v2.cell_inspector else {
        return box_el();
    };
    let s = app.tr_ext();
    let (badge, tone) = match info.kind {
        CellFormatKind::Json => (s.format_json, StatusTone::Info),
        CellFormatKind::Xml => (s.format_xml, StatusTone::Warning),
        CellFormatKind::Plain => (s.format_plain, StatusTone::Neutral),
    };

    let mut lines_box = col()
        .w_full()
        .h(260.0)
        .p(8.0)
        .gap(2.0)
        .rounded(6.0)
        .bg(t.bg_input)
        .border(1.0, t.border_subtle)
        .clip();
    for line in info.formatted_lines.iter().take(18) {
        lines_box = lines_box.child(
            text(line)
                .font_size(11.5)
                .mono()
                .w_full()
                .truncate()
                .color(t.text_primary),
        );
    }

    let modal = col()
        .w(560.0)
        .p(16.0)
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
                .gap(8.0)
                .items_center()
                .child(
                    text(format!("{} · {}", s.cell_inspector, info.col_name))
                        .font_size(14.0)
                        .bold()
                        .color(t.text_primary),
                )
                .child(z_status_pill(badge, tone, t))
                .child(spacer())
                .child(z_button_ghost("Esc", AppCommand::CloseOverlay.to_id(), t)),
        )
        .child(lines_box)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(
                    text(format!("{} chars · {} lines", info.raw_value.len(), info.formatted_lines.len()))
                        .font_size(11.0)
                        .mono()
                        .color(t.text_muted),
                )
                .child(spacer())
                .child(z_button_secondary(
                    s.copy_raw,
                    AppCommand::CopyInspectorText(false).to_id(),
                    t,
                ))
                .child(z_button_primary(
                    s.copy_formatted,
                    AppCommand::CopyInspectorText(true).to_id(),
                    t,
                )),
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
