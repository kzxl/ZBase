use crate::app::command::AppCommand;
use crate::app::state::{compute_result_visible_rows, QueryExecState, QueryTabState, ResultTabView};
use crate::app::ZBaseApp;
use zbase_core::{ColumnType, MessageSeverity, QueryOutput};
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_button_secondary, z_card, z_data_grid,
    z_data_grid_row, z_empty_state, z_error_state, z_icon, z_skeleton_rows, z_splitter_h,
    z_status_pill, z_textarea, z_toggle_button, Color, CursorKind, DataGridColumn, DataGridConfig,
    Element, StatusTone, TextAlign, UiContext, ZIcon,
};

pub fn view_workspace(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let s = app.tr();
    let closable = app.tabs.len() > 1;

    let mut tab_strip = row().flex_1().min_w(0.0).h(34.0).gap(2.0).items_center().clip();
    for (idx, tab) in app.tabs.iter().enumerate() {
        let active = idx == app.active_tab;
        let mut tab_head = row()
            .h(30.0)
            .px(10.0)
            .gap(6.0)
            .items_center()
            .hover_bg(t.bg_hover)
            .cursor(CursorKind::Pointer)
            .on_click(AppCommand::SelectTab(idx).to_id())
            .child(
                text(&tab.title)
                    .font_size(12.0)
                    .when(active, |el| el.bold().color(t.primary_accent))
                    .when(!active, |el| el.color(t.text_secondary)),
            );
        if closable {
            tab_head = tab_head.child(
                box_el()
                    .w(16.0)
                    .h(16.0)
                    .rounded(3.0)
                    .items_center()
                    .justify_center()
                    .hover_bg(t.bg_active)
                    .cursor(CursorKind::Pointer)
                    .on_click(AppCommand::CloseTab(idx).to_id())
                    .child(z_icon(ZIcon::Close, 10.0, t.text_muted)),
            );
        }
        tab_strip = tab_strip.child(
            col()
                .h(34.0)
                .justify_between()
                .child(tab_head)
                .child(box_el().w_full().h(2.0).bg(if active {
                    t.primary_accent
                } else {
                    Color::TRANSPARENT
                })),
        );
    }

    let tab_bar = row()
        .w_full()
        .h(34.0)
        .px(6.0)
        .items_center()
        .bg(t.bg_card)
        .border_bottom(1.0, t.border_subtle)
        .child(tab_strip)
        .child(spacer())
        .child(z_button_ghost(s.new_tab, AppCommand::NewTab.to_id(), t));

    let Some(active) = app.tabs.get(app.active_tab) else {
        return col().flex_1().h_full().p(12.0).child(tab_bar);
    };

    let editor_el = z_textarea(
        &active.editor,
        "Write SQL or T-SQL batch (separated by GO)...",
        app.editor_rows,
        AppCommand::FocusEditor.to_id(),
        t,
    );

    let vis_rows = compute_result_visible_rows(ctx.window_size.1, app.editor_rows);
    let result_el = match &active.exec_state {
        QueryExecState::Idle => z_empty_state(
            s.ready_to_query,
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
        QueryExecState::Ready(output) => view_ready_output(output, active, vis_rows, ctx, app),
    };

    col()
        .flex_1()
        .min_w(0.0)
        .h_full()
        .p(10.0)
        .gap(6.0)
        .child(tab_bar)
        .child(editor_el)
        .child(z_splitter_h(AppCommand::EditorSplit.to_id(), t))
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

fn view_ready_output(
    output: &QueryOutput,
    active: &QueryTabState,
    vis_rows: usize,
    ctx: &UiContext,
    app: &ZBaseApp,
) -> Element {
    let t = &ctx.theme;
    let s = app.tr();
    let result_view = active.result_view;
    let mut sub_bar = row().w_full().gap(6.0).items_center();

    for (idx, rs) in output.result_sets.iter().enumerate() {
        let is_active = result_view == ResultTabView::ResultSet(idx);
        sub_bar = sub_bar.child(z_toggle_button(
            &format!("Result {} ({})", idx + 1, rs.row_count()),
            is_active,
            AppCommand::SelectResultSet(idx).to_id(),
            t,
        ));
    }

    sub_bar = sub_bar
        .child(z_toggle_button(
            &format!("{} ({})", s.messages, output.messages.len()),
            result_view == ResultTabView::Messages,
            AppCommand::ShowMessagesTab.to_id(),
            t,
        ))
        .child(spacer())
        .child(z_button_secondary(
            s.copy_row,
            AppCommand::CopySelectedRow.to_id(),
            t,
        ))
        .child(z_button_secondary(
            s.export_csv,
            AppCommand::ExportActiveCsv.to_id(),
            t,
        ))
        .child(z_button_secondary(
            s.export_json,
            AppCommand::ExportActiveJson.to_id(),
            t,
        ));

    let body = match result_view {
        ResultTabView::Messages => {
            let mut card = z_card(Some("Execution Messages"), None, t);
            if output.messages.is_empty() {
                card = card.child(text("No messages.").font_size(11.5).color(t.text_muted));
            } else {
                for msg in &output.messages {
                    let (badge, tone) = match msg.severity {
                        MessageSeverity::Info => ("INFO", StatusTone::Info),
                        MessageSeverity::Warning => ("WARN", StatusTone::Warning),
                        MessageSeverity::Error => ("ERR", StatusTone::Danger),
                    };
                    card = card.child(
                        row()
                            .w_full()
                            .gap(8.0)
                            .items_center()
                            .child(z_status_pill(badge, tone, t))
                            .child(text(&msg.text).font_size(12.0).mono().color(t.text_primary)),
                    );
                }
            }
            card
        }
        ResultTabView::ResultSet(idx) => {
            if let Some(rs) = output.result_sets.get(idx).or_else(|| output.result_sets.first()) {
                let cols: Vec<DataGridColumn<'_>> = rs
                    .columns
                    .iter()
                    .enumerate()
                    .map(|(col_idx, c)| {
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
                            sort_action: Some(AppCommand::SortResultCol(col_idx).to_id()),
                        }
                    })
                    .collect();
                let cfg = DataGridConfig {
                    total_rows: rs.row_count(),
                    scroll_row: active.scroll_row,
                    visible_rows: vis_rows,
                    row_height: 26.0,
                    sort_col: active.sort_col,
                    zebra: true,
                    scroll_track_action: Some(AppCommand::ResultScrollTrack.to_id()),
                };

                z_data_grid(&cols, &cfg, t, |display_idx, striped| {
                    let actual_idx = active
                        .sorted_indices
                        .as_deref()
                        .and_then(|map| map.get(display_idx).copied())
                        .unwrap_or(display_idx);
                    let formatted: Vec<std::borrow::Cow<'_, str>> = (0..rs.column_count())
                        .map(|col_idx| rs.format_cell(actual_idx, col_idx))
                        .collect();
                    let cells: Vec<(&str, Option<f32>, bool, TextAlign)> = formatted
                        .iter()
                        .zip(cols.iter())
                        .map(|(val, col_def)| {
                            (val.as_ref(), col_def.width, col_def.mono, col_def.align)
                        })
                        .collect();
                    z_data_grid_row(
                        &cells,
                        active.selected_row == Some(actual_idx),
                        striped,
                        26.0,
                        Some(AppCommand::SelectResultRow(actual_idx).to_id()),
                        t,
                    )
                })
            } else {
                z_empty_state(
                    "Batch Completed",
                    "No tabular result sets returned.",
                    Some((s.run_query, AppCommand::RunQuery.to_id())),
                    t,
                )
            }
        }
    };

    col().w_full().flex_1().gap(6.0).child(sub_bar).child(body)
}
