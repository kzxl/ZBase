use crate::app::command::AppCommand;
use crate::app::state::ActiveOverlay;
use crate::app::ZBaseApp;
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_button_primary, z_checkbox,
    z_text_input_state, Element, UiContext,
};

pub fn view_import_or_grid_edit_modal(app: &ZBaseApp, ctx: &UiContext) -> Element {
    match app.overlay {
        ActiveOverlay::ImportDataModal => view_import_data_modal(app, ctx),
        ActiveOverlay::GridEditModal => view_grid_edit_modal(app, ctx),
        _ => box_el(),
    }
}

fn view_import_data_modal(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let s = app.tr_ext();
    let modal = col()
        .w(500.0)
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
                .items_center()
                .child(
                    text(s.import_data)
                        .font_size(14.0)
                        .bold()
                        .color(t.text_primary),
                )
                .child(spacer())
                .child(z_button_ghost("Esc", AppCommand::CloseOverlay.to_id(), t)),
        )
        .child(
            text(s.import_file_path)
                .font_size(11.5)
                .color(t.text_secondary),
        )
        .child(z_text_input_state(
            &app.v2.import_modal.path_input,
            s.import_file_path,
            AppCommand::FocusImportPath.to_id(),
            t,
        ))
        .child(
            text(s.target_table)
                .font_size(11.5)
                .color(t.text_secondary),
        )
        .child(z_text_input_state(
            &app.v2.import_modal.table_input,
            s.target_table,
            AppCommand::FocusImportTable.to_id(),
            t,
        ))
        .child(
            row()
                .w_full()
                .child(spacer())
                .child(z_button_primary(
                    s.generate_inserts,
                    AppCommand::SubmitImportData.to_id(),
                    t,
                )),
        );

    wrap_backdrop(modal)
}

fn view_grid_edit_modal(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let s = app.tr_ext();
    let ge = &app.v2.grid_edit;
    let modal = col()
        .w(440.0)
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
                .items_center()
                .child(
                    text(format!("{} · {} [Row {}]", s.edit_cell_title, ge.col_name, ge.row_idx + 1))
                        .font_size(13.5)
                        .bold()
                        .color(t.text_primary),
                )
                .child(spacer())
                .child(z_button_ghost("Esc", AppCommand::CloseOverlay.to_id(), t)),
        )
        .child(z_text_input_state(
            &ge.value_input,
            &ge.col_name,
            AppCommand::FocusGridEditValue.to_id(),
            t,
        ))
        .child(z_checkbox(
            s.set_null,
            ge.set_null,
            AppCommand::ToggleGridEditNull.to_id(),
            t,
        ))
        .child(
            row()
                .w_full()
                .child(spacer())
                .child(z_button_primary(
                    s.stage_edit,
                    AppCommand::SubmitGridEditModal.to_id(),
                    t,
                )),
        );

    wrap_backdrop(modal)
}

fn wrap_backdrop(modal: Element) -> Element {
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
