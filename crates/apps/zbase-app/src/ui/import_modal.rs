use crate::app::command::AppCommand;
use crate::app::state::ActiveOverlay;
use crate::app::ZBaseApp;
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_button_primary, z_button_secondary,
    z_checkbox, z_status_pill, z_text_input_state, Element, StatusTone, UiContext,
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
    let st = &app.v2.v4.import_state;
    let mut modal = col()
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
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(box_el().flex_1().min_w(0.0).child(z_text_input_state(
                    &app.v2.import_modal.path_input,
                    s.import_file_path,
                    AppCommand::FocusImportPath.to_id(),
                    t,
                )))
                .child(z_button_secondary(
                    "Browse...",
                    AppCommand::BrowseImportFile.to_id(),
                    t,
                ))
                .child(z_button_secondary(
                    "Preview",
                    AppCommand::PreviewImportFile.to_id(),
                    t,
                )),
        )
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
        ));

    if let Some(ref prev) = st.preview {
        let mut cols_wrap = col()
            .w_full()
            .p(8.0)
            .gap(6.0)
            .rounded(6.0)
            .bg(t.bg_input)
            .border(1.0, t.border_subtle)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .gap(8.0)
                    .child(z_status_pill(&format!("{:?}", prev.format), StatusTone::Info, t))
                    .child(
                        text(format!(
                            "{} columns · {} sample row(s)",
                            prev.headers.len(),
                            prev.sample_rows.len()
                        ))
                        .font_size(11.0)
                        .color(t.text_secondary),
                    ),
            );
        for chunk in st.mappings.chunks(3) {
            let mut r = row().w_full().gap(8.0);
            for (offset, map) in chunk.iter().enumerate() {
                let idx = st
                    .mappings
                    .iter()
                    .position(|m| std::ptr::eq(m, map))
                    .unwrap_or(offset);
                r = r.child(box_el().flex_1().min_w(0.0).child(z_checkbox(
                    &map.source,
                    map.include,
                    AppCommand::ToggleImportColumn(idx).to_id(),
                    t,
                )));
            }
            cols_wrap = cols_wrap.child(r);
        }
        modal = modal.child(cols_wrap);
    }

    if let Some(ref err) = st.error {
        modal = modal.child(text(err).font_size(11.0).color(t.danger));
    } else if st.running || st.imported_rows > 0 {
        let msg = if st.running {
            format!("Streaming import... {} row(s) inserted", st.imported_rows)
        } else {
            format!("Last run: {} row(s) imported", st.imported_rows)
        };
        modal = modal.child(text(msg).font_size(11.0).color(t.primary_accent));
    }

    let action_btn = if st.running {
        z_button_secondary("Cancel Import", AppCommand::CancelBulkImport.to_id(), t)
    } else {
        z_button_primary(
            "Stream Direct to DB",
            AppCommand::SubmitBulkImportDirect.to_id(),
            t,
        )
    };

    let modal = modal.child(
        row()
            .w_full()
            .gap(8.0)
            .child(spacer())
            .child(z_button_secondary(
                s.generate_inserts,
                AppCommand::SubmitImportData.to_id(),
                t,
            ))
            .child(action_btn),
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
                    text(format!(
                        "{} · {} [Row {}]",
                        s.edit_cell_title,
                        ge.col_name,
                        ge.row_idx + 1
                    ))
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
