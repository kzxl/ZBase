use crate::app::command::AppCommand;
use crate::app::state::RightDrawer;
use crate::app::ZBaseApp;
use zbase_core::ParameterDirection;
use zbase_git::DriftKind;
use zero_ui::{
    box_el, col, row, text, z_button_primary, z_button_secondary, z_card, z_checkbox,
    z_skeleton_rows, z_status_pill, z_text_input_state, z_toggle_button, Color, CursorKind,
    Element, StatusTone, UiContext,
};

pub fn view_drawer(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let body = match app.right_drawer {
        RightDrawer::None => return box_el(),
        RightDrawer::SpInspector => view_sp_inspector(app, ctx),
        RightDrawer::TableSchema => view_table_schema(app, ctx),
        RightDrawer::DependencyGraph => view_dep_graph(app, ctx),
        RightDrawer::GitDiff => view_git_diff(app, ctx),
        RightDrawer::DbaMonitor => super::monitor_drawer::view_dba_monitor(app, ctx),
        RightDrawer::AiAssistant => super::v4::ai_drawer::view_ai_drawer(app, ctx),
    };

    col()
        .w(app.drawer_width)
        .h_full()
        .no_shrink()
        .bg(t.bg_card)
        .p(10.0)
        .gap(8.0)
        .child(body)
}

fn view_sp_inspector(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let mut param_col = col().w_full().gap(6.0);
    if app.drawer.sp_params.is_empty() {
        param_col = param_col.child(text("No parameters").font_size(11.5).color(t.text_muted));
    } else {
        for (idx, p) in app.drawer.sp_params.iter().enumerate() {
            let dir_badge = match p.def.direction {
                ParameterDirection::In => "IN",
                ParameterDirection::Out => "OUT",
                ParameterDirection::InOut => "INOUT",
            };
            let header = row()
                .w_full()
                .justify_between()
                .items_center()
                .child(text(&p.def.name).font_size(11.5).mono().color(t.text_primary))
                .child(
                    row()
                        .gap(6.0)
                        .items_center()
                        .child(
                            text(&p.def.sql_type)
                                .font_size(11.0)
                                .mono()
                                .color(t.primary_accent),
                        )
                        .child(z_status_pill(dir_badge, StatusTone::Neutral, t)),
                );

            let mut item_col = col().w_full().gap(4.0).child(header);
            if p.def.direction != ParameterDirection::Out {
                item_col = item_col.child(
                    row()
                        .w_full()
                        .gap(6.0)
                        .items_center()
                        .child(col().flex_1().min_w(0.0).child(z_text_input_state(
                            &p.input,
                            "NULL",
                            AppCommand::FocusSpParam(idx).to_id(),
                            t,
                        )))
                        .child(z_toggle_button(
                            "NULL",
                            p.is_null,
                            AppCommand::ToggleSpParamNull(idx).to_id(),
                            t,
                        )),
                );
            }
            param_col = param_col.child(item_col);
        }
    }

    col()
        .w_full()
        .gap(8.0)
        .child(
            z_card(Some("Visual SP Runner"), Some(&app.selected_sp_key), t)
                .child(z_checkbox(
                    "Dry-Run (BEGIN TRAN ... ROLLBACK)",
                    app.sp_dry_run,
                    AppCommand::ToggleDryRun.to_id(),
                    t,
                ))
                .child(param_col)
                .child(
                    row()
                        .w_full()
                        .gap(6.0)
                        .child(z_button_primary(
                            "Open EXEC in Tab",
                            AppCommand::InsertSpExecToTab.to_id(),
                            t,
                        ))
                        .child(z_button_secondary(
                            "Open Source",
                            AppCommand::OpenSpSourceToTab.to_id(),
                            t,
                        )),
                ),
        )
        .child(
            z_card(Some("Generated T-SQL Harness"), None, t).child(
                text(&app.drawer.sp_exec_preview)
                    .font_size(11.0)
                    .mono()
                    .color(t.text_secondary),
            ),
        )
}

fn view_dep_graph(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;

    let mut uses_card = z_card(Some("Uses (Outbound)"), Some(&app.selected_sp_key), t);
    if app.drawer.dep_uses.is_empty() {
        uses_card = uses_card.child(text("No outbound references").font_size(11.5).color(t.text_muted));
    } else {
        for (idx, dep) in app.drawer.dep_uses.iter().enumerate() {
            uses_card = uses_card.child(
                row()
                    .w_full()
                    .px(4.0)
                    .py(2.0)
                    .rounded(4.0)
                    .hover_bg(t.bg_hover)
                    .cursor(CursorKind::Pointer)
                    .justify_between()
                    .items_center()
                    .on_click(AppCommand::NavigateDepTarget(idx).to_id())
                    .child(text(&dep.callee_key).font_size(12.0).mono().color(t.text_primary))
                    .child(z_status_pill(&dep.relation, StatusTone::Info, t)),
            );
        }
    }

    let mut callers_card = z_card(Some("Used By (Inbound)"), Some(&app.selected_sp_key), t);
    if app.drawer.dep_used_by.is_empty() {
        callers_card =
            callers_card.child(text("No inbound callers").font_size(11.5).color(t.text_muted));
    } else {
        for (idx, dep) in app.drawer.dep_used_by.iter().enumerate() {
            callers_card = callers_card.child(
                row()
                    .w_full()
                    .px(4.0)
                    .py(2.0)
                    .rounded(4.0)
                    .hover_bg(t.bg_hover)
                    .cursor(CursorKind::Pointer)
                    .justify_between()
                    .items_center()
                    .on_click(AppCommand::NavigateDepCaller(idx).to_id())
                    .child(text(&dep.caller_key).font_size(12.0).mono().color(t.text_primary))
                    .child(z_status_pill(&dep.relation, StatusTone::Warning, t)),
            );
        }
    }

    col().w_full().gap(8.0).child(uses_card).child(callers_card)
}

fn view_git_diff(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let s = app.tr();
    let mut drift_card = z_card(
        Some("DB <-> Git Drift"),
        Some(&app.git_repo_dir.display().to_string()),
        t,
    )
    .child(
        row()
            .w_full()
            .gap(6.0)
            .child(z_button_primary(
                "Pull SPs to Git",
                AppCommand::GitPullToWorkspace.to_id(),
                t,
            ))
            .child(z_button_secondary(
                s.git_deploy_tab,
                AppCommand::GitDeploySelectedToTab.to_id(),
                t,
            ))
            .child(z_button_secondary(
                s.git_table_ddl,
                AppCommand::GitSnapshotTables.to_id(),
                t,
            )),
    );

    if app.git_drifts.is_empty() {
        drift_card = drift_card.child(
            text("No objects scanned yet.")
                .font_size(11.5)
                .color(t.text_muted),
        );
    } else {
        for (idx, entry) in app.git_drifts.iter().take(8).enumerate() {
            let tone = match entry.kind {
                DriftKind::InSync => StatusTone::Success,
                DriftKind::ModifiedOnDb => StatusTone::Warning,
                DriftKind::NewOnDb => StatusTone::Info,
                DriftKind::DeletedOnDb => StatusTone::Danger,
            };
            let selected = idx == app.drawer.selected_drift;
            drift_card = drift_card.child(
                row()
                    .w_full()
                    .px(6.0)
                    .py(3.0)
                    .rounded(4.0)
                    .bg(if selected {
                        t.selection_bg
                    } else {
                        Color::TRANSPARENT
                    })
                    .hover_bg(t.bg_hover)
                    .cursor(CursorKind::Pointer)
                    .justify_between()
                    .items_center()
                    .on_click(AppCommand::SelectDriftEntry(idx).to_id())
                    .child(
                        text(&entry.object_key)
                            .font_size(11.5)
                            .mono()
                            .truncate()
                            .color(t.text_primary),
                    )
                    .child(z_status_pill(entry.kind.as_str(), tone, t)),
            );
        }
    }

    col()
        .w_full()
        .gap(8.0)
        .child(drift_card)
        .child(
            z_card(Some(&app.drawer.git_diff_title), None, t).child(
                text(&app.drawer.git_diff_text)
                    .font_size(11.0)
                    .mono()
                    .color(t.text_secondary),
            ),
        )
}

fn view_table_schema(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    if app.drawer.table_schema_loading {
        return z_card(Some("Table Schema"), Some("Inspecting metadata..."), t)
            .child(z_skeleton_rows(6, t));
    }
    if let Some(ref err) = app.drawer.table_schema_error {
        return z_card(Some("Table Schema"), None, t)
            .child(text(err).font_size(11.5).color(t.danger));
    }
    let Some(ref info) = app.drawer.table_schema else {
        return z_card(Some("Table Schema"), None, t).child(
            text("Click any Table or View in Explorer to inspect columns and indexes.")
                .font_size(11.5)
                .color(t.text_muted),
        );
    };

    let key = info.key();
    let mut cols_card = z_card(Some(&key), Some("Columns"), t)
        .child(
            row()
                .w_full()
                .gap(6.0)
                .child(z_button_primary(
                    "Generate SELECT",
                    AppCommand::GenerateSelectFromSchema.to_id(),
                    t,
                ))
                .child(z_button_secondary(
                    "Copy Columns",
                    AppCommand::CopySchemaColumns.to_id(),
                    t,
                )),
        )
        .child(
            row()
                .w_full()
                .gap(4.0)
                .child(z_button_secondary(
                    "DDL",
                    AppCommand::GenerateCreateTableDdl.to_id(),
                    t,
                ))
                .child(z_button_secondary(
                    "INSERT",
                    AppCommand::GenerateInsertTemplate.to_id(),
                    t,
                ))
                .child(z_button_secondary(
                    "UPDATE",
                    AppCommand::GenerateUpdateTemplate.to_id(),
                    t,
                ))
                .child(z_button_secondary(
                    "DELETE",
                    AppCommand::GenerateDeleteTemplate.to_id(),
                    t,
                )),
        );

    for c in info.columns.iter().take(24) {
        let mut badges = row()
            .gap(4.0)
            .items_center()
            .child(
                text(&c.sql_type)
                    .font_size(11.0)
                    .mono()
                    .color(t.primary_accent),
            );
        if c.is_primary_key {
            badges = badges.child(z_status_pill("PK", StatusTone::Warning, t));
        }
        badges = badges.child(z_status_pill(
            if c.nullable { "NULL" } else { "REQ" },
            if c.nullable {
                StatusTone::Neutral
            } else {
                StatusTone::Info
            },
            t,
        ));
        cols_card = cols_card.child(
            row()
                .w_full()
                .justify_between()
                .items_center()
                .child(
                    text(&c.name)
                        .font_size(11.5)
                        .mono()
                        .truncate()
                        .color(t.text_primary),
                )
                .child(badges),
        );
    }

    let mut idx_card = z_card(Some("Indexes"), None, t);
    if info.indexes.is_empty() {
        idx_card = idx_card.child(text("No indexes.").font_size(11.5).color(t.text_muted));
    } else {
        for ix in info.indexes.iter().take(10) {
            let (flag, tone) = if ix.is_primary_key {
                ("PK", StatusTone::Warning)
            } else if ix.is_unique {
                ("UQ", StatusTone::Success)
            } else {
                ("IX", StatusTone::Neutral)
            };
            let label = format!("{} ({})", ix.name, ix.columns.join(", "));
            idx_card = idx_card.child(
                row()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(
                        text(label)
                            .font_size(11.0)
                            .mono()
                            .truncate()
                            .color(t.text_secondary),
                    )
                    .child(z_status_pill(flag, tone, t)),
            );
        }
    }

    col().w_full().gap(8.0).child(cols_card).child(idx_card)
}
