use crate::app::command::{AppCommand, DrawerKind};
use crate::app::state::{ActiveOverlay, RightDrawer};
use crate::app::ZBaseApp;
use zero_ui::{run_headless_smoke_test, UiContext, ZTheme};

#[test]
fn app_command_action_id_roundtrip_is_bijective() {
    let all = [
        AppCommand::RunQuery,
        AppCommand::NewTab,
        AppCommand::CloseTab(0),
        AppCommand::CloseTab(42),
        AppCommand::SelectTab(0),
        AppCommand::SelectTab(7),
        AppCommand::FocusEditor,
        AppCommand::SelectTreeNode(0),
        AppCommand::SelectTreeNode(99),
        AppCommand::ToggleTreeFolder(3),
        AppCommand::ToggleRightDrawer(DrawerKind::SpInspector),
        AppCommand::ToggleRightDrawer(DrawerKind::DependencyGraph),
        AppCommand::ToggleRightDrawer(DrawerKind::GitDiff),
        AppCommand::ToggleQuickSearch,
        AppCommand::FocusSearchInput,
        AppCommand::SelectSearchHit(5),
        AppCommand::CloseOverlay,
        AppCommand::ToggleTheme,
        AppCommand::ToggleLanguage,
        AppCommand::ToggleDryRun,
        AppCommand::DismissNotice,
        AppCommand::SidebarSplit,
        AppCommand::DrawerSplit,
        AppCommand::WindowDrag,
        AppCommand::WindowMinimize,
        AppCommand::WindowMaximize,
        AppCommand::WindowClose,
        AppCommand::ResultScrollTrack,
    ];

    for cmd in all {
        let id = cmd.to_id();
        assert_eq!(AppCommand::from_id(id), Some(cmd));
    }
    assert_eq!(AppCommand::from_id(0), None);
    assert_eq!(AppCommand::from_id(999_999), None);
}

#[test]
fn algebraic_drawers_and_overlays_enforce_mutual_exclusion() {
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    assert_eq!(app.right_drawer, RightDrawer::SpInspector);
    app.dispatch(AppCommand::ToggleRightDrawer(DrawerKind::GitDiff), &mut ctx);
    assert_eq!(app.right_drawer, RightDrawer::GitDiff);
    app.dispatch(AppCommand::ToggleRightDrawer(DrawerKind::GitDiff), &mut ctx);
    assert_eq!(app.right_drawer, RightDrawer::None);

    app.dispatch(AppCommand::ToggleQuickSearch, &mut ctx);
    assert_eq!(app.overlay, ActiveOverlay::QuickSearch);
    app.dispatch(AppCommand::CloseOverlay, &mut ctx);
    assert_eq!(app.overlay, ActiveOverlay::None);
}

#[test]
fn headless_smoke_test_renders_sql_workbench() {
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    assert!(app.active_row_count() >= 4);
    let (nodes, quads, texts, _imgs) = run_headless_smoke_test(&app, &ctx, 1360.0, 840.0);
    assert!(nodes > 20);
    assert!(quads > 5);
    assert!(texts > 5);
}
