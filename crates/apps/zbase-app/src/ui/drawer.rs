use crate::app::command::AppCommand;
use crate::app::state::RightDrawer;
use crate::app::ZBaseApp;
use zbase_git::DriftKind;
use zero_ui::{
    box_el, col, row, text, z_button_primary, z_button_secondary, z_card, z_checkbox,
    z_status_pill, Element, StatusTone, UiContext,
};

pub fn view_drawer(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let body = match app.right_drawer {
        RightDrawer::None => return box_el(),
        RightDrawer::SpInspector => view_sp_inspector(app, ctx),
        RightDrawer::DependencyGraph => view_dep_graph(app, ctx),
        RightDrawer::GitDiff => view_git_diff(app, ctx),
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
    let sp_idx = app.engine.find_sp_index(&app.selected_sp_key);
    let preview = app.engine.sample_sp_exec_preview(sp_idx, app.sp_dry_run);
    let mut param_col = col().w_full().gap(4.0);
    if let Some(sp) = app.engine.sample_sp(sp_idx) {
        if sp.parameters.is_empty() {
            param_col = param_col.child(text("No parameters").font_size(11.5).color(t.text_muted));
        } else {
            for p in &sp.parameters {
                param_col = param_col.child(
                    row()
                        .w_full()
                        .justify_between()
                        .child(text(&p.name).font_size(12.0).mono().color(t.text_primary))
                        .child(
                            text(&p.sql_type)
                                .font_size(11.5)
                                .mono()
                                .color(t.primary_accent),
                        ),
                );
            }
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
                .child(z_button_secondary(
                    "Open EXEC in Tab",
                    AppCommand::InsertSpExecToTab.to_id(),
                    t,
                )),
        )
        .child(
            z_card(Some("Generated T-SQL Harness"), None, t).child(
                text(preview)
                    .font_size(11.0)
                    .mono()
                    .color(t.text_secondary),
            ),
        )
}

fn view_dep_graph(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let (uses, used_by) = app.engine.dependencies_for(&app.selected_sp_key);

    let mut uses_card = z_card(Some("Uses (Outbound)"), Some(&app.selected_sp_key), t);
    if uses.is_empty() {
        uses_card = uses_card.child(text("No outbound references").font_size(11.5).color(t.text_muted));
    } else {
        for dep in uses {
            uses_card = uses_card.child(
                row()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(text(dep.callee_key).font_size(12.0).mono().color(t.text_primary))
                    .child(z_status_pill(&dep.relation, StatusTone::Info, t)),
            );
        }
    }

    let mut callers_card = z_card(Some("Used By (Inbound)"), Some(&app.selected_sp_key), t);
    if used_by.is_empty() {
        callers_card =
            callers_card.child(text("No inbound callers").font_size(11.5).color(t.text_muted));
    } else {
        for dep in used_by {
            callers_card = callers_card.child(
                row()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(text(dep.caller_key).font_size(12.0).mono().color(t.text_primary))
                    .child(z_status_pill(&dep.relation, StatusTone::Warning, t)),
            );
        }
    }

    col().w_full().gap(8.0).child(uses_card).child(callers_card)
}

fn view_git_diff(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let diff = app.engine.sample_git_diff();
    let mut drift_card = z_card(
        Some("DB <-> Git Drift"),
        Some(&app.git_repo_dir.display().to_string()),
        t,
    )
    .child(z_button_primary(
        "Pull SPs to Git",
        AppCommand::GitPullToWorkspace.to_id(),
        t,
    ));

    if app.git_drifts.is_empty() {
        drift_card = drift_card.child(
            text("No objects scanned yet.")
                .font_size(11.5)
                .color(t.text_muted),
        );
    } else {
        for entry in app.git_drifts.iter().take(6) {
            let tone = match entry.kind {
                DriftKind::InSync => StatusTone::Success,
                DriftKind::ModifiedOnDb => StatusTone::Warning,
                DriftKind::NewOnDb => StatusTone::Info,
                DriftKind::DeletedOnDb => StatusTone::Danger,
            };
            drift_card = drift_card.child(
                row()
                    .w_full()
                    .justify_between()
                    .items_center()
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
            z_card(Some("Sample Unified Diff"), None, t).child(
                text(diff)
                    .font_size(11.0)
                    .mono()
                    .color(t.text_secondary),
            ),
        )
}
