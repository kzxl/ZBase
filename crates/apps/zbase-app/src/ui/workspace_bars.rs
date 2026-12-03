use crate::app::command::AppCommand;
use crate::app::state::{QueryExecState, QueryTabState, ResultTabView};
use crate::app::v4::doc_tree_ops::result_has_json_like_data;
use crate::app::v4::tx_ops::TxState;
use crate::app::ZBaseApp;
use zbase_core::{DbKind, QueryOutput};
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_button_primary, z_button_secondary, z_icon,
    z_status_pill, z_toggle_button, Color, CursorKind, Element, StatusTone, UiContext, ZIcon,
};

pub(super) fn view_tab_bar(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let s = app.tr();
    let closable = app.tabs.len() > 1;

    let mut tab_strip = row().flex_1().min_w(0.0).h(34.0).gap(2.0).items_center().clip();
    for (idx, tab) in app.tabs.iter().enumerate() {
        let active = idx == app.active_tab;
        let base_label = match tab.bound_database.as_deref() {
            Some(db) => format!("{} [{db}]", tab.title),
            None => tab.title.clone(),
        };
        let label = if tab.tx_state.is_open() {
            format!("{base_label} [TX]")
        } else {
            base_label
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

    row()
        .w_full()
        .h(34.0)
        .px(6.0)
        .gap(4.0)
        .items_center()
        .bg(t.bg_card)
        .border_bottom(1.0, t.border_subtle)
        .child(tab_strip)
        .child(z_button_ghost(s.new_tab, AppCommand::NewTab.to_id(), t))
}

pub(super) fn view_editor_action_bar(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let s = app.tr();
    let v3 = app.tr_v3();
    let is_executing = app
        .tabs
        .get(app.active_tab)
        .is_some_and(|tab| matches!(tab.exec_state, QueryExecState::Executing));

    let primary_btn = if is_executing {
        z_button_secondary(s.stop_query, AppCommand::CancelRunningQuery.to_id(), t)
    } else {
        z_button_primary(s.run_query, AppCommand::RunQuery.to_id(), t)
    };

    let active_tx = app
        .tabs
        .get(app.active_tab)
        .map(|tab| tab.tx_state)
        .unwrap_or(TxState::AutoCommit);

    let mut bar = row()
        .w_full()
        .h(30.0)
        .px(8.0)
        .gap(6.0)
        .items_center()
        .rounded(6.0)
        .bg(t.bg_card)
        .border(1.0, t.border_subtle)
        .clip()
        .child(primary_btn)
        .child(z_button_secondary(
            "Stmt",
            AppCommand::RunStatementAtCursor.to_id(),
            t,
        ))
        .child(z_button_secondary(
            s.est_plan,
            AppCommand::RunEstimatedPlan.to_id(),
            t,
        ))
        .child(z_button_secondary(
            s.act_plan,
            AppCommand::RunActualPlan.to_id(),
            t,
        ))
        .child(box_el().w(1.0).h(16.0).bg(t.border_subtle).no_shrink())
        .child(z_button_ghost(
            s.format_sql,
            AppCommand::FormatActiveSql.to_id(),
            t,
        ))
        .child(z_toggle_button(
            v3.sql_vars_btn,
            app.v2.v3.sql_vars.open,
            AppCommand::ToggleSqlVarsBar.to_id(),
            t,
        ))
        .child(z_button_ghost(
            v3.benchmark_btn,
            AppCommand::RunBenchmark(5).to_id(),
            t,
        ));

    if app.active_db_kind != DbKind::Mongo {
        bar = bar
            .child(box_el().w(1.0).h(16.0).bg(t.border_subtle).no_shrink())
            .child(z_toggle_button(
                if active_tx.is_manual() {
                    "Manual TX"
                } else {
                    "Auto TX"
                },
                active_tx.is_manual(),
                AppCommand::ToggleTxMode.to_id(),
                t,
            ));
        match active_tx {
            TxState::AutoCommit => {}
            TxState::ManualIdle => {
                bar = bar.child(z_button_secondary(
                    "Begin",
                    AppCommand::TxBegin.to_id(),
                    t,
                ));
            }
            TxState::ManualOpen { .. } => {
                bar = bar
                    .child(z_button_primary("Commit", AppCommand::TxCommit.to_id(), t))
                    .child(z_button_secondary(
                        "Rollback",
                        AppCommand::TxRollback.to_id(),
                        t,
                    ));
            }
        }
    }

    bar.child(spacer())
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
        .child(box_el().w(1.0).h(16.0).bg(t.border_subtle).no_shrink())
        .child(z_button_ghost(
            s.history,
            AppCommand::ToggleHistoryModal.to_id(),
            t,
        ))
        .child(z_button_ghost(
            s.snippets,
            AppCommand::ToggleSnippetsModal.to_id(),
            t,
        ))
}

pub(super) fn view_result_sub_bar(
    output: &QueryOutput,
    active: &QueryTabState,
    ctx: &UiContext,
    app: &ZBaseApp,
) -> Element {
    let t = &ctx.theme;
    let s = app.tr();
    let result_view = active.result_view;
    let mut sub_bar = row().w_full().gap(6.0).items_center();

    if let Some(ref vs) = active.virtual_source {
        let rows_txt = crate::ui::result_grid::bars::format_u64_commas(vs.total_rows());
        sub_bar = sub_bar.child(z_toggle_button(
            &format!("Result 1 ({rows_txt})"),
            result_view == ResultTabView::ResultSet(0),
            AppCommand::SelectResultSet(0).to_id(),
            t,
        ));
    } else {
        for (idx, rs) in output.result_sets.iter().enumerate() {
            let is_active = result_view == ResultTabView::ResultSet(idx);
            sub_bar = sub_bar.child(z_toggle_button(
                &format!("Result {} ({})", idx + 1, rs.row_count()),
                is_active,
                AppCommand::SelectResultSet(idx).to_id(),
                t,
            ));
        }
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
    let show_doc_tree = app.active_db_kind == DbKind::Mongo
        || output.result_sets.first().is_some_and(result_has_json_like_data);
    if show_doc_tree {
        sub_bar = sub_bar.child(z_toggle_button(
            "Doc Tree",
            result_view == ResultTabView::DocTree,
            AppCommand::ShowDocTreeTab.to_id(),
            t,
        ));
    }
    if !output.result_sets.is_empty() || active.virtual_source.is_some() {
        sub_bar = sub_bar.child(z_toggle_button(
            v3.profiler_tab,
            result_view == ResultTabView::Profiler,
            AppCommand::OpenColumnProfiler.to_id(),
            t,
        ));
        let col_mods = active.grid_col_prefs.pinned.len() + active.grid_col_prefs.hidden.len();
        let col_lbl = if col_mods > 0 {
            format!("Columns ({col_mods})")
        } else {
            "Columns".into()
        };
        sub_bar = sub_bar.child(z_toggle_button(
            &col_lbl,
            active.grid_col_prefs.picker_open,
            AppCommand::ToggleColumnPicker.to_id(),
            t,
        ));
        if !output.result_sets.is_empty() {
            sub_bar = sub_bar.child(z_button_secondary(
                v3.pin_baseline,
                AppCommand::PinResultBaseline.to_id(),
                t,
            ));
        }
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
    sub_bar
}
