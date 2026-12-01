use crate::app::command::AppCommand;
use crate::app::state::QueryExecState;
use crate::app::ZBaseApp;
use zbase_core::ColumnType;
use zero_ui::{
    col, row, spacer, text, z_button_ghost, z_data_grid, z_data_grid_row, z_empty_state,
    z_error_state, z_skeleton_rows, z_tabs, z_textarea, DataGridColumn, DataGridConfig, Element,
    TextAlign, UiContext,
};

pub fn view_workspace(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let s = app.tr();

    let tab_items: Vec<(&str, zero_ui::ActionId)> = app
        .tabs
        .iter()
        .enumerate()
        .map(|(idx, tab)| (tab.title.as_str(), AppCommand::SelectTab(idx).to_id()))
        .collect();

    let tab_bar = row()
        .w_full()
        .items_center()
        .bg(t.bg_card)
        .child(z_tabs(&tab_items, app.active_tab, t))
        .child(spacer())
        .child(z_button_ghost("+ Tab", AppCommand::NewTab.to_id(), t));

    let Some(active) = app.tabs.get(app.active_tab) else {
        return col().flex_1().h_full().p(12.0).child(tab_bar);
    };

    let editor_el = z_textarea(
        &active.editor,
        "Write SQL or T-SQL batch (separated by GO)...",
        10,
        AppCommand::FocusEditor.to_id(),
        t,
    );

    let result_el = match &active.exec_state {
        QueryExecState::Idle => z_empty_state(
            "Ready to Query",
            s.no_results,
            Some((s.run_query, AppCommand::RunQuery.to_id())),
            t,
        ),
        QueryExecState::Executing => z_skeleton_rows(8, t),
        QueryExecState::Error(err) => z_error_state(
            "Query Execution Error",
            err,
            Some((s.run_query, AppCommand::RunQuery.to_id())),
            t,
        ),
        QueryExecState::Ready(output) => {
            if let Some(rs) = output.result_sets.first() {
                let cols: Vec<DataGridColumn<'_>> = rs
                    .columns
                    .iter()
                    .map(|c| {
                        let numeric = matches!(c.col_type, ColumnType::Int64 | ColumnType::Float64);
                        DataGridColumn {
                            title: &c.name,
                            width: if numeric { Some(96.0) } else { None },
                            mono: numeric,
                            align: if numeric {
                                TextAlign::Right
                            } else {
                                TextAlign::Left
                            },
                            sort_action: None,
                        }
                    })
                    .collect();
                let cfg = DataGridConfig {
                    total_rows: rs.row_count(),
                    scroll_row: active.scroll_row,
                    visible_rows: 12,
                    row_height: 26.0,
                    sort_col: None,
                    zebra: true,
                    scroll_track_action: Some(AppCommand::ResultScrollTrack.to_id()),
                };

                z_data_grid(&cols, &cfg, t, |row_idx, striped| {
                    let formatted: Vec<String> = (0..rs.column_count())
                        .map(|col_idx| rs.format_cell(row_idx, col_idx).into_owned())
                        .collect();
                    let cells: Vec<(&str, Option<f32>, bool, TextAlign)> = formatted
                        .iter()
                        .zip(cols.iter())
                        .map(|(val, col_def)| {
                            (val.as_str(), col_def.width, col_def.mono, col_def.align)
                        })
                        .collect();
                    z_data_grid_row(&cells, false, striped, 26.0, None, t)
                })
            } else {
                let msg = output
                    .messages
                    .first()
                    .map(|m| m.text.as_str())
                    .unwrap_or("Command completed successfully.");
                z_empty_state(
                    "Batch Completed",
                    msg,
                    Some((s.run_query, AppCommand::RunQuery.to_id())),
                    t,
                )
            }
        }
    };

    col()
        .flex_1()
        .min_w(0.0)
        .h_full()
        .p(10.0)
        .gap(8.0)
        .child(tab_bar)
        .child(editor_el)
        .child(
            row()
                .w_full()
                .justify_between()
                .child(
                    text(format!("Active SP: {}", app.selected_sp_key))
                        .font_size(11.5)
                        .mono()
                        .color(t.text_muted),
                )
                .child(
                    text(format!("Rows: {}", app.active_row_count()))
                        .font_size(11.5)
                        .mono()
                        .color(t.text_secondary),
                ),
        )
        .child(result_el)
}
