use crate::app::command::AppCommand;
use crate::app::state::{compute_result_visible_rows, QueryExecState, QueryTabState, ResultTabView};
use crate::app::ZBaseApp;
use zbase_core::{MessageSeverity, QueryOutput};
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_button_secondary, z_card, z_empty_state,
    z_error_state, z_icon, z_skeleton_rows, z_splitter_h, z_status_pill, z_text_input_state,
    z_toggle_button, Color, CursorKind, Element, StatusTone, UiContext, ZIcon,
};

pub fn view_workspace(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let s = app.tr();
    let closable = app.tabs.len() > 1;

    let mut tab_strip = row().flex_1().min_w(0.0).h(34.0).gap(2.0).items_center().clip();
    for (idx, tab) in app.tabs.iter().enumerate() {
        let active = idx == app.active_tab;
        let label = match tab.bound_database.as_deref() {
            Some(db) => format!("{} [{db}]", tab.title),
            None => tab.title.clone(),
        };
        let mut tab_head = row()
            .h(30.0)
            .px(10.0)
            .gap(6.0)
            .items_center()
            .hover_bg(t.bg_hover)
            .cursor(CursorKind::Pointer)
            .on_click(AppCommand::SelectTab(idx).to_id())
            .child(
                text(&label)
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
        .gap(4.0)
        .items_center()
        .bg(t.bg_card)
        .border_bottom(1.0, t.border_subtle)
        .child(tab_strip)
        .child(spacer())
        .child(z_button_ghost(
            s.format_sql,
            AppCommand::FormatActiveSql.to_id(),
            t,
        ))
        .child(z_button_ghost(
            app.tr_ext().import_data,
            AppCommand::OpenImportDataModal.to_id(),
            t,
        ))
        .child(z_button_ghost(
            app.tr_ext().schema_diff,
            AppCommand::OpenSchemaDiffModal.to_id(),
            t,
        ))
        .child(z_button_ghost(
            app.tr_ext().open_file,
            AppCommand::OpenSqlFileModal(false).to_id(),
            t,
        ))
        .child(z_button_ghost(
            s.save_sql,
            AppCommand::OpenSqlFileModal(true).to_id(),
            t,
        ))
        .child(z_button_ghost(s.new_tab, AppCommand::NewTab.to_id(), t));

    let Some(active) = app.tabs.get(app.active_tab) else {
        return col().flex_1().h_full().p(12.0).child(tab_bar);
    };

    let editor_el = super::sql_editor::view_sql_editor(
        &active.editor,
        s.sql_placeholder,
        s.lines_unit,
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
        QueryExecState::Executing => {
            if let Some(ref vs) = active.virtual_source {
                crate::ui::result_grid::view_virtual_grid(vs, active, vis_rows, ctx, app)
            } else {
                z_skeleton_rows(8, t)
            }
        }
        QueryExecState::Error(err) => z_error_state(
            "Query Execution Error",
            err,
            Some((s.run_query, AppCommand::RunQuery.to_id())),
            t,
        ),
        QueryExecState::Ready(output) => view_ready_output(output, active, vis_rows, ctx, app),
    };

    let mut info_row = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(
            text(format!("Active SP: {}", app.selected_sp_key))
                .font_size(11.5)
                .mono()
                .color(t.text_muted),
        )
        .child(spacer());

    if active.virtual_source.is_some() || active.active_result_set().is_some() {
        info_row = info_row.child(box_el().w(170.0).child(z_text_input_state(
            &active.grid_filter,
            s.filter_results,
            AppCommand::FocusGridFilter.to_id(),
            t,
        )));
        if !active.grid_filter.value.is_empty() {
            info_row = info_row.child(
                box_el()
                    .w(22.0)
                    .h(22.0)
                    .rounded(4.0)
                    .bg(t.bg_input)
                    .hover_bg(t.bg_hover)
                    .items_center()
                    .justify_center()
                    .cursor(CursorKind::Pointer)
                    .on_click(AppCommand::ClearGridFilter.to_id())
                    .child(z_icon(ZIcon::Close, 10.0, t.text_muted)),
            );
        }
        info_row = info_row.child(z_button_ghost(
            "Go to Row",
            AppCommand::ToggleGoToRow.to_id(),
            t,
        ));
        if active.virtual_streaming {
            info_row = info_row.child(z_button_ghost(
                "Stop",
                AppCommand::StopStreamingQuery.to_id(),
                t,
            ));
        }
    }

    info_row = info_row.child(
        text(format!(
            "Rows: {}",
            crate::ui::result_grid::bars::format_u64_commas(app.active_row_count_u64())
        ))
        .font_size(11.5)
        .mono()
        .color(t.text_secondary),
    );

    let ac_strip = if app.autocomplete.visible && !app.autocomplete.items.is_empty() {
        let mut strip = row()
            .w_full()
            .gap(4.0)
            .px(4.0)
            .py(3.0)
            .rounded(4.0)
            .bg(t.bg_card)
            .border(1.0, t.border_subtle)
            .items_center();
        for (idx, item) in app.autocomplete.items.iter().take(6).enumerate() {
            strip = strip.child(z_button_ghost(
                &format!("[{}] {}", item.kind.badge(), item.label),
                AppCommand::AcceptAutocomplete(idx).to_id(),
                t,
            ));
        }
        strip = strip.child(spacer()).child(z_button_ghost(
            "Esc",
            AppCommand::DismissAutocomplete.to_id(),
            t,
        ));
        Some(strip)
    } else {
        None
    };

    let mut root_col = col()
        .flex_1()
        .min_w(0.0)
        .h_full()
        .p(10.0)
        .gap(6.0)
        .child(tab_bar);
    if let Some(find_bar) = super::find_bar::view_find_bar(app, ctx) {
        root_col = root_col.child(find_bar);
    }
    if let Some(vars_bar) = super::v3::bench_vars::view_sql_vars_bar(app, ctx) {
        root_col = root_col.child(vars_bar);
    }
    root_col = root_col.child(editor_el);
    if let Some(strip) = ac_strip {
        root_col = root_col.child(strip);
    }
    root_col = root_col
        .child(z_splitter_h(AppCommand::EditorSplit.to_id(), t))
        .child(info_row);

    if active.go_to_row_open {
        let total = active.effective_row_count_u64();
        let goto_bar = row()
            .w_full()
            .px(8.0)
            .py(4.0)
            .gap(8.0)
            .rounded(6.0)
            .bg(t.bg_card)
            .border(1.0, t.border_default)
            .items_center()
            .child(
                text(format!(
                    "Go to Row (1..={}):",
                    crate::ui::result_grid::bars::format_u64_commas(total.max(1))
                ))
                .font_size(11.5)
                .mono()
                .color(t.text_secondary),
            )
            .child(box_el().w(160.0).child(z_text_input_state(
                &active.go_to_row_input,
                "e.g. 9500000",
                AppCommand::FocusGoToRowInput.to_id(),
                t,
            )))
            .child(
                text("Enter to jump · Esc to close")
                    .font_size(10.5)
                    .color(t.text_muted),
            )
            .child(spacer())
            .child(z_button_ghost(
                "Esc",
                AppCommand::ToggleGoToRow.to_id(),
                t,
            ));
        root_col = root_col.child(goto_bar);
    }

    root_col.child(result_el)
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

    sub_bar = sub_bar.child(z_toggle_button(
        &format!("{} ({})", s.messages, output.messages.len()),
        result_view == ResultTabView::Messages,
        AppCommand::ShowMessagesTab.to_id(),
        t,
    ));
    if let Some(ref plan) = active.execution_plan {
        sub_bar = sub_bar.child(z_toggle_button(
            &format!("Plan ({})", plan.nodes.len()),
            result_view == ResultTabView::ExecutionPlan,
            AppCommand::ShowPlanTab.to_id(),
            t,
        ));
    }
    let v3 = app.tr_v3();
    if !output.result_sets.is_empty() {
        sub_bar = sub_bar
            .child(z_toggle_button(
                v3.profiler_tab,
                result_view == ResultTabView::Profiler,
                AppCommand::OpenColumnProfiler.to_id(),
                t,
            ))
            .child(z_button_secondary(
                v3.pin_baseline,
                AppCommand::PinResultBaseline.to_id(),
                t,
            ));
    }
    if app.v2.v3.result_diff.baseline.is_some() {
        sub_bar = sub_bar
            .child(z_toggle_button(
                v3.diff_baseline,
                result_view == ResultTabView::ResultDiff,
                AppCommand::CompareWithBaseline.to_id(),
                t,
            ))
            .child(z_button_ghost(
                v3.clear_baseline,
                AppCommand::ClearResultBaseline.to_id(),
                t,
            ));
    }
    sub_bar = sub_bar
        .child(spacer())
        .child(z_button_secondary(
            "Copy Cell",
            AppCommand::CopySelectedCell.to_id(),
            t,
        ))
        .child(z_button_secondary(
            s.copy_row,
            AppCommand::CopySelectedRow.to_id(),
            t,
        ))
        .child(z_button_secondary(
            "Copy w/ Hdr",
            AppCommand::CopySelectedRowWithHeaders.to_id(),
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
        ))
        .child(z_button_secondary(
            s.export_md,
            AppCommand::ExportActiveMarkdown.to_id(),
            t,
        ))
        .child(z_button_secondary(
            s.export_sql,
            AppCommand::ExportActiveSqlInsert.to_id(),
            t,
        ))
        .child(z_button_secondary(
            app.tr_ext().export_xlsx,
            AppCommand::ExportActiveXlsx.to_id(),
            t,
        ));
    let staged_cnt = active.staged_edits.len() + active.staged_deletes.len();
    if staged_cnt > 0 {
        let se = app.tr_ext();
        sub_bar = sub_bar
            .child(z_status_pill(
                &format!("{} ({staged_cnt})", se.staged_label),
                StatusTone::Warning,
                t,
            ))
            .child(z_button_secondary(
                se.preview_dml,
                AppCommand::PreviewStagedDml.to_id(),
                t,
            ))
            .child(z_button_ghost(
                se.clear_staged,
                AppCommand::ClearStagedGridEdits.to_id(),
                t,
            ));
    }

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
        ResultTabView::ExecutionPlan => {
            if let Some(ref plan) = active.execution_plan {
                super::plan_view::view_execution_plan(plan, active.plan_axis, ctx)
            } else {
                z_empty_state(
                    "No Execution Plan",
                    "Press Ctrl+L (Estimated) or Ctrl+M (Actual) to analyze the query.",
                    Some((s.est_plan, AppCommand::RunEstimatedPlan.to_id())),
                    t,
                )
            }
        }
        ResultTabView::ResultSet(idx) => {
            if let Some(ref vs) = active.virtual_source {
                crate::ui::result_grid::view_virtual_grid(vs, active, vis_rows, ctx, app)
            } else if let Some(rs) = output
                .result_sets
                .get(idx)
                .or_else(|| output.result_sets.first())
            {
                crate::ui::result_grid::view_result_grid(rs, active, vis_rows, ctx, app)
            } else {
                z_empty_state(
                    "Batch Completed",
                    "No tabular result sets returned.",
                    Some((s.run_query, AppCommand::RunQuery.to_id())),
                    t,
                )
            }
        }
        ResultTabView::Profiler => {
            if let Some(rs) = output.result_sets.first() {
                super::v3::profiler_view::view_profiler(rs, app, ctx)
            } else {
                z_empty_state(v3.profiler_tab, "No tabular result sets to profile.", None, t)
            }
        }
        ResultTabView::ResultDiff => super::v3::result_diff_view::view_result_diff(app, ctx),
    };

    col().w_full().flex_1().gap(6.0).child(sub_bar).child(body)
}
