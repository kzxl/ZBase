use crate::app::command::AppCommand;
use crate::app::state::ActiveOverlay;
use crate::app::ZBaseApp;
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_button_primary, z_button_secondary,
    z_text_input_state, CursorKind, Element, UiContext,
};

pub fn view_rename_or_file_modal(app: &ZBaseApp, ctx: &UiContext) -> Element {
    match app.overlay {
        ActiveOverlay::RenameTab => view_rename_tab_modal(app, ctx),
        ActiveOverlay::SqlFileModal => view_sql_file_modal(app, ctx),
        _ => box_el(),
    }
}

fn view_rename_tab_modal(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let s = app.tr_ext();
    let tr = app.tr();

    let modal = col()
        .w(420.0)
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
                    text(s.rename_tab_title)
                        .font_size(14.0)
                        .bold()
                        .color(t.text_primary),
                )
                .child(spacer())
                .child(z_button_ghost("Esc", AppCommand::CloseOverlay.to_id(), t)),
        )
        .child(
            text(s.tab_name_label)
                .font_size(11.5)
                .color(t.text_secondary),
        )
        .child(z_text_input_state(
            &app.v2.rename_tab.input,
            s.tab_name_label,
            AppCommand::OpenRenameTabModal(app.v2.rename_tab.tab_idx).to_id(),
            t,
        ))
        .child(
            row()
                .w_full()
                .child(spacer())
                .child(z_button_primary(tr.save, AppCommand::ConfirmRenameTab.to_id(), t)),
        );

    wrap_modal_backdrop(modal)
}

fn view_sql_file_modal(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let s = app.tr_ext();
    let save_mode = app.v2.sql_file.save_mode;
    let title = if save_mode {
        s.sql_file_title_save
    } else {
        s.sql_file_title_open
    };
    let btn_label = if save_mode { s.save_file } else { s.open_file };

    let mut recent_list = col().w_full().gap(3.0);
    for (idx, path) in app.v2.sql_file.recent_files.iter().take(6).enumerate() {
        recent_list = recent_list.child(
            row()
                .w_full()
                .h(24.0)
                .px(8.0)
                .rounded(4.0)
                .bg(t.bg_input)
                .hover_bg(t.bg_hover)
                .cursor(CursorKind::Pointer)
                .items_center()
                .on_click(AppCommand::SelectScriptFile(idx).to_id())
                .child(
                    text(path)
                        .font_size(11.0)
                        .mono()
                        .truncate()
                        .color(t.text_secondary),
                ),
        );
    }

    let modal = col()
        .w(520.0)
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
                .child(text(title).font_size(14.0).bold().color(t.text_primary))
                .child(spacer())
                .child(z_button_ghost("Esc", AppCommand::CloseOverlay.to_id(), t)),
        )
        .child(
            text(s.file_path_label)
                .font_size(11.5)
                .color(t.text_secondary),
        )
        .child(
            row()
                .w_full()
                .gap(6.0)
                .items_center()
                .child(box_el().flex_1().min_w(0.0).child(z_text_input_state(
                    &app.v2.sql_file.path_input,
                    s.file_path_label,
                    AppCommand::OpenSqlFileModal(save_mode).to_id(),
                    t,
                )))
                .child(z_button_secondary(
                    "Browse...",
                    AppCommand::BrowseSqlFile.to_id(),
                    t,
                )),
        )
        .child(recent_list)
        .child(
            row()
                .w_full()
                .child(spacer())
                .child(z_button_primary(
                    btn_label,
                    AppCommand::SubmitSqlFileModal.to_id(),
                    t,
                )),
        );

    wrap_modal_backdrop(modal)
}

fn wrap_modal_backdrop(modal: Element) -> Element {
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
