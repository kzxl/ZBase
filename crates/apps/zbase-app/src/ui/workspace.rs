use crate::app::command::AppCommand;
use crate::app::state::{compute_result_visible_rows, QueryExecState, QueryTabState, ResultTabView};
use crate::app::v4::editor_ext::extract_error_lines;
use crate::app::ZBaseApp;
use zbase_core::{DbKind, MessageSeverity, QueryOutput};
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_button_secondary, z_card, z_empty_state,
    z_error_state, z_icon, z_skeleton_rows, z_splitter_h, z_status_pill, z_text_input_state,
    CursorKind, Element, StatusTone, UiContext, ZIcon,
};

pub fn view_workspace(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let s = app.tr();
    let tab_bar = super::workspace_bars::view_tab_bar(app, ctx);

    let Some(active) = app.tabs.get(app.active_tab) else {
        return col().flex_1().h_full().p(12.0).child(tab_bar);
    };

    let editor_el = super::sql_editor::view_sql_editor_enhanced(
        &active.editor,
        s.sql_placeholder,
        s.lines_unit,
        app.editor_rows,
        AppCommand::FocusEditor.to_id(),
        t,
        active.highlight_cache.cached_lines(&active.editor.value),
        &active.error_lines,
        active.editor_scroll_x,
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
        QueryExecState::Error(err) => {
            let err_lines = extract_error_lines(err);
            let mut wrap = col().w_full().gap(6.0).child(z_error_state(
                "Query Execution Error",
                err,
                Some((s.run_query, AppCommand::RunQuery.to_id())),
                t,
            ));
            if !err_lines.is_empty() {
                let mut jump_row = row().w_full().gap(6.0).items_center().child(
                    text("Jump to error line:")
                        .font_size(11.0)
                        .color(t.text_muted),
                );
                for ln in err_lines {
                    jump_row = jump_row.child(z_button_secondary(
                        &format!("Line {ln}"),
                        AppCommand::JumpToEditorLine(ln).to_id(),
                        t,
                    ));
                }
                wrap = wrap.child(jump_row);
            }
            wrap
        }
        QueryExecState::Ready(output) => view_ready_output(output, active, vis_rows, ctx, app),
    };

    let ctx_status = if app.active_db_kind == DbKind::Mongo {
        format!("MongoDB: {}", app.active_db)
    } else {
        format!("Active SP: {}", app.selected_sp_key)
    };
    let mut info_row = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(
            text(ctx_status)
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
    root_col = root_col
        .child(super::workspace_bars::view_editor_action_bar(app, ctx))
        .child(editor_el);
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
    let v3 = app.tr_v3();
    let result_view = active.result_view;
    let sub_bar = super::workspace_bars::view_result_sub_bar(output, active, ctx, app);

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
                    let mut line_row = row()
                        .w_full()
                        .gap(8.0)
                        .items_center()
                        .child(z_status_pill(badge, tone, t))
                        .child(
                            text(&msg.text)
                                .font_size(12.0)
                                .mono()
                                .flex_1()
                                .color(t.text_primary),
                        );
                    for ln in extract_error_lines(&msg.text) {
                        line_row = line_row.child(z_button_ghost(
                            &format!("Line {ln}"),
                            AppCommand::JumpToEditorLine(ln).to_id(),
                            t,
                        ));
                    }
                    card = card.child(line_row);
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
                let cols = active.active_columns();
                if !cols.is_empty() {
                    super::v3::profiler_view::view_profiler_virtual(&cols, app, ctx)
                } else {
                    z_empty_state(v3.profiler_tab, "No tabular result sets to profile.", None, t)
                }
            }
        }
        ResultTabView::ResultDiff => super::v3::result_diff_view::view_result_diff(app, ctx),
        ResultTabView::DocTree => {
            if let Some(rs) = output.result_sets.first() {
                super::v4::doc_tree_view::view_doc_tree(rs, active, ctx, app)
            } else {
                z_empty_state("No Documents", "Document Tree view requires an in-memory result set.", None, t)
            }
        }
    };

    col().w_full().flex_1().gap(6.0).child(sub_bar).child(body)
}
