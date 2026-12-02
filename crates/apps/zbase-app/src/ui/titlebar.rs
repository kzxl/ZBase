use crate::app::command::{AppCommand, DrawerKind};
use crate::app::state::{QueryExecState, SessionState};
use crate::app::ZBaseApp;
use zbase_core::EnvTier;
use zero_ui::{
    box_el, col, row, spacer, z_button_ghost, z_button_primary, z_button_secondary, z_icon,
    z_select, z_status_pill, z_toggle_button, z_window_titlebar, ActionId, CursorKind, Element,
    StatusTone, UiContext, ZIcon,
};

pub fn view_titlebar(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let s = app.tr();

    let (env_label, env_tone) = match &app.session_state {
        SessionState::Ready { label, env } => {
            let tone = match env {
                EnvTier::Dev => StatusTone::Success,
                EnvTier::Staging => StatusTone::Warning,
                EnvTier::Prod => StatusTone::Danger,
            };
            (label.as_str(), tone)
        }
        SessionState::Connecting { label } => (label.as_str(), StatusTone::Info),
        SessionState::Disconnected => ("Disconnected", StatusTone::Neutral),
        SessionState::Error(_) => ("Error", StatusTone::Danger),
    };

    let db_opts: Vec<(&str, ActionId)> = app
        .available_databases
        .iter()
        .enumerate()
        .map(|(i, db)| (db.as_str(), AppCommand::SelectDatabase(i).to_id()))
        .collect();

    let mut toolbar = row()
        .w_full()
        .h(38.0)
        .px(12.0)
        .gap(8.0)
        .items_center()
        .bg(t.bg_card)
        .border_bottom(1.0, t.border_subtle)
        .child(
            row()
                .gap(4.0)
                .px(4.0)
                .py(2.0)
                .rounded(6.0)
                .items_center()
                .hover_bg(t.bg_hover)
                .active_bg(t.bg_active)
                .cursor(CursorKind::Pointer)
                .on_click(AppCommand::ToggleQuickConnect.to_id())
                .child(z_status_pill(env_label, env_tone, t))
                .child(z_icon(ZIcon::ChevronDown, 10.0, t.text_muted)),
        );

    if !db_opts.is_empty() {
        toolbar = toolbar.child(box_el().w(150.0).child(z_select(
            "",
            &app.active_db,
            app.db_picker_open,
            AppCommand::ToggleDbPicker.to_id(),
            &db_opts,
            t,
        )));
    }

    let is_executing = app
        .tabs
        .get(app.active_tab)
        .is_some_and(|tab| matches!(tab.exec_state, QueryExecState::Executing));

    let mut toolbar = toolbar
        .child(z_button_secondary(
            s.connect,
            AppCommand::OpenConnectModal.to_id(),
            t,
        ))
        .child(z_button_primary(
            s.run_query,
            AppCommand::RunQuery.to_id(),
            t,
        ));
    if is_executing {
        toolbar = toolbar.child(z_button_secondary(
            s.stop_query,
            AppCommand::CancelRunningQuery.to_id(),
            t,
        ));
    }
    let v3 = app.tr_v3();
    let ro_locked = app.v2.v3.read_only_lock;
    let toolbar = toolbar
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
        .child(z_button_secondary(
            s.quick_search,
            AppCommand::ToggleQuickSearch.to_id(),
            t,
        ))
        .child(z_button_secondary(
            s.history,
            AppCommand::ToggleHistoryModal.to_id(),
            t,
        ))
        .child(z_button_secondary(
            s.snippets,
            AppCommand::ToggleSnippetsModal.to_id(),
            t,
        ))
        .child(z_button_secondary(
            v3.er_diagram,
            AppCommand::OpenErDiagramModal.to_id(),
            t,
        ))
        .child(z_toggle_button(
            v3.sql_vars_btn,
            app.v2.v3.sql_vars.open,
            AppCommand::ToggleSqlVarsBar.to_id(),
            t,
        ))
        .child(z_button_secondary(
            v3.benchmark_btn,
            AppCommand::RunBenchmark(5).to_id(),
            t,
        ))
        .child(z_toggle_button(
            if ro_locked {
                v3.read_only_lock
            } else {
                v3.read_only_unlocked
            },
            ro_locked,
            AppCommand::ToggleReadOnlyLock.to_id(),
            t,
        ))
        .child(spacer())
        .child(z_toggle_button(
            s.sp_inspector,
            app.right_drawer.matches_kind(DrawerKind::SpInspector),
            AppCommand::ToggleRightDrawer(DrawerKind::SpInspector).to_id(),
            t,
        ))
        .child(z_toggle_button(
            s.schema_inspector,
            app.right_drawer.matches_kind(DrawerKind::TableSchema),
            AppCommand::ToggleRightDrawer(DrawerKind::TableSchema).to_id(),
            t,
        ))
        .child(z_toggle_button(
            s.dep_graph,
            app.right_drawer.matches_kind(DrawerKind::DependencyGraph),
            AppCommand::ToggleRightDrawer(DrawerKind::DependencyGraph).to_id(),
            t,
        ))
        .child(z_toggle_button(
            s.git_diff,
            app.right_drawer.matches_kind(DrawerKind::GitDiff),
            AppCommand::ToggleRightDrawer(DrawerKind::GitDiff).to_id(),
            t,
        ))
        .child(z_toggle_button(
            s.dba_monitor,
            app.right_drawer.matches_kind(DrawerKind::DbaMonitor),
            AppCommand::ToggleRightDrawer(DrawerKind::DbaMonitor).to_id(),
            t,
        ))
        .child(z_button_ghost(
            s.settings,
            AppCommand::ToggleSettingsModal.to_id(),
            t,
        ))
        .child(z_button_ghost(
            if t.is_dark { s.theme_light } else { s.theme_dark },
            AppCommand::ToggleTheme.to_id(),
            t,
        ));

    col()
        .w_full()
        .child(z_window_titlebar(
            s.app_title,
            AppCommand::WindowDrag.to_id(),
            AppCommand::WindowMinimize.to_id(),
            AppCommand::WindowMaximize.to_id(),
            AppCommand::WindowClose.to_id(),
            ctx.maximized,
            t,
        ))
        .child(toolbar)
}
