use crate::app::command::{AppCommand, DrawerKind};
use crate::app::keybindings::map_key_to_command;
use crate::app::state::{ActiveOverlay, QueryExecState, RightDrawer};
use crate::app::ZBaseApp;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};
use zero_ui::{run_headless_smoke_test, KeyCode, KeyModifiers, UiContext, ZTheme};

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("zbase_adv_{tag}_{nanos}"))
}

#[test]
fn advanced_commands_are_bijective_and_keybindings_map_correctly() {
    let cmds = [
        AppCommand::ToggleRightDrawer(DrawerKind::DbaMonitor),
        AppCommand::FormatActiveSql,
        AppCommand::ExportActiveMarkdown,
        AppCommand::ExportActiveSqlInsert,
        AppCommand::GenerateCreateTableDdl,
        AppCommand::GenerateInsertTemplate,
        AppCommand::GenerateUpdateTemplate,
        AppCommand::GenerateDeleteTemplate,
        AppCommand::CancelRunningQuery,
        AppCommand::CycleQueryTimeout,
        AppCommand::GitDeploySelectedToTab,
        AppCommand::GitSnapshotTables,
        AppCommand::ToggleSnippetsModal,
        AppCommand::FocusSnippetFilter,
        AppCommand::SaveCurrentTabAsSnippet,
        AppCommand::SelectSnippet(3),
        AppCommand::DeleteSnippet(7),
        AppCommand::TriggerAutocomplete,
        AppCommand::AcceptAutocomplete(2),
        AppCommand::DismissAutocomplete,
        AppCommand::SaveActiveSqlFile,
        AppCommand::LoadActiveSqlFile,
        AppCommand::NavigateDepTarget(1),
        AppCommand::NavigateDepCaller(4),
        AppCommand::RefreshDbaMonitor,
    ];
    for cmd in cmds {
        let id = cmd.to_id();
        assert_ne!(id, 0, "missing tag for {cmd:?}");
        assert_eq!(AppCommand::from_id(id), Some(cmd));
    }

    let app = ZBaseApp::new();
    let ctx = UiContext::new(ZTheme::obsidian_dark());
    assert_eq!(
        map_key_to_command(
            KeyCode::KeyF,
            KeyModifiers {
                shift: true,
                alt: true,
                ..Default::default()
            },
            &app,
            &ctx,
        ),
        Some(AppCommand::FormatActiveSql)
    );
    assert_eq!(
        map_key_to_command(
            KeyCode::Space,
            KeyModifiers {
                ctrl: true,
                ..Default::default()
            },
            &app,
            &ctx,
        ),
        Some(AppCommand::TriggerAutocomplete)
    );
    assert_eq!(
        map_key_to_command(
            KeyCode::KeyS,
            KeyModifiers {
                ctrl: true,
                shift: true,
                ..Default::default()
            },
            &app,
            &ctx,
        ),
        Some(AppCommand::ToggleSnippetsModal)
    );
}

#[test]
fn formats_sql_exports_md_and_sql_generates_ddl_crud_and_saves_sql_file() {
    let dir = temp_dir("fmt_exp_ddl");
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    let mut app = ZBaseApp::new();
    app.export_dir = dir.join("exports");
    app.scripts_dir = dir.join("scripts");
    app.bootstrap(&mut ctx);

    app.tabs[0].editor.value = "select id, code from invoices where id = 1".into();
    app.dispatch(AppCommand::FormatActiveSql, &mut ctx);
    assert!(app.tabs[0].editor.value.starts_with("SELECT\n    id,\n    code\nFROM invoices"));

    app.dispatch(AppCommand::ExportActiveMarkdown, &mut ctx);
    app.dispatch(AppCommand::ExportActiveSqlInsert, &mut ctx);
    assert!(app.export_dir.join("Invoices_export.md").exists());
    assert!(app.export_dir.join("Invoices_insert.sql").exists());

    app.dispatch(AppCommand::SaveActiveSqlFile, &mut ctx);
    assert!(app.scripts_dir.join("Invoices.sql").exists());
    app.tabs[0].editor.value = "SELECT 999;".into();
    app.dispatch(AppCommand::LoadActiveSqlFile, &mut ctx);
    assert!(app.tabs[0].editor.value.contains("FROM invoices"));

    app.dispatch(AppCommand::GenerateCreateTableDdl, &mut ctx);
    assert!(app.tabs[app.active_tab].editor.value.contains("CREATE TABLE"));
    app.dispatch(AppCommand::GenerateInsertTemplate, &mut ctx);
    assert!(app.tabs[app.active_tab].editor.value.contains("INSERT INTO"));
    app.dispatch(AppCommand::GenerateUpdateTemplate, &mut ctx);
    assert!(app.tabs[app.active_tab].editor.value.contains("UPDATE"));
    app.dispatch(AppCommand::GenerateDeleteTemplate, &mut ctx);
    assert!(app.tabs[app.active_tab].editor.value.contains("DELETE FROM"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn snippets_modal_and_autocomplete_work_and_render_headlessly() {
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    let mut app = ZBaseApp::new();
    app.bootstrap(&mut ctx);

    app.dispatch(AppCommand::ToggleSnippetsModal, &mut ctx);
    assert_eq!(app.overlay, ActiveOverlay::SnippetsModal);
    assert!(app.snippets_modal.entries.len() >= 3);

    app.snippets_modal.input.value = "My Custom Snippet".into();
    app.dispatch(AppCommand::SaveCurrentTabAsSnippet, &mut ctx);
    assert!(app
        .snippets_modal
        .entries
        .iter()
        .any(|s| s.name == "My Custom Snippet"));

    let (nodes, ..) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(nodes > 0);

    app.dispatch(AppCommand::SelectSnippet(0), &mut ctx);
    assert_eq!(app.overlay, ActiveOverlay::None);

    let tab = &mut app.tabs[app.active_tab];
    tab.editor.value = "SELECT * FROM Inv".into();
    tab.editor.cursor = tab.editor.value.len();
    app.dispatch(AppCommand::TriggerAutocomplete, &mut ctx);
    assert!(app.autocomplete.visible);
    assert!(!app.autocomplete.items.is_empty());

    let (nodes_ac, ..) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(nodes_ac > 0);

    app.dispatch(AppCommand::AcceptAutocomplete(0), &mut ctx);
    assert!(!app.autocomplete.visible);
    assert!(app.tabs[app.active_tab].editor.value.len() > "SELECT * FROM Inv".len());
}

#[test]
fn git_deploy_table_ddl_snapshot_dep_nav_monitor_and_timeout_work() {
    let dir = temp_dir("git_mon");
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    let mut app = ZBaseApp::new();
    app.config_path = dir.join("config.json");
    app.git_repo_dir = dir.join("git");
    app.bootstrap(&mut ctx);

    app.dispatch(AppCommand::GitPullToWorkspace, &mut ctx);
    app.dispatch(AppCommand::GitSnapshotTables, &mut ctx);
    assert!(app
        .git_repo_dir
        .join("databases/ERP_DEV/main/tables/Invoices.sql")
        .exists());

    app.dispatch(AppCommand::GitDeploySelectedToTab, &mut ctx);
    assert!(app.tabs[app.active_tab].editor.value.contains("-- Deploy from Git:"));

    app.selected_sp_key = "dbo.usp_PostInvoice".into();
    app.refresh_drawer_deps();
    assert!(!app.drawer.dep_uses.is_empty());
    app.dispatch(AppCommand::NavigateDepTarget(0), &mut ctx);
    assert_eq!(app.right_drawer, RightDrawer::TableSchema);

    app.dispatch(AppCommand::ToggleRightDrawer(DrawerKind::DbaMonitor), &mut ctx);
    assert_eq!(app.right_drawer, RightDrawer::DbaMonitor);
    assert!(app.drawer.dba_monitor.is_some());
    let (nodes_mon, ..) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(nodes_mon > 0);

    assert_eq!(app.query_timeout_secs, 30);
    app.dispatch(AppCommand::CycleQueryTimeout, &mut ctx);
    assert_eq!(app.query_timeout_secs, 60);
    app.tabs[app.active_tab].exec_state = QueryExecState::Executing;
    app.dispatch(AppCommand::CancelRunningQuery, &mut ctx);
    assert!(matches!(app.tabs[app.active_tab].exec_state, QueryExecState::Error(_)));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sql_editor_renders_syntax_highlighting_with_selection_and_caret_in_dark_and_light() {
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    let mut app = ZBaseApp::new();
    app.bootstrap(&mut ctx);

    {
        let tab = &mut app.tabs[app.active_tab];
        tab.editor.value =
            "SELECT TOP 10 COUNT(*), @UserId\nFROM dbo.Invoices -- note\nWHERE Note = 'ok';"
                .into();
        tab.editor.set_focused(true);
        tab.editor.cursor = 14;
    }
    let (nodes_dark, ..) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(nodes_dark > 0);

    {
        let tab = &mut app.tabs[app.active_tab];
        tab.editor.anchor = Some(0);
        tab.editor.cursor = 6;
    }
    ctx.theme = ZTheme::clean_light();
    let (nodes_light, ..) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(nodes_light > 0);
}

#[test]
fn all_eight_languages_cover_new_ui_strings_and_render_cleanly() {
    use crate::platform::config::Language;
    use crate::platform::i18n;

    for lang in Language::ALL {
        let s = i18n::strings(lang);
        for field in [
            s.stop_query,
            s.snippets,
            s.dba_monitor,
            s.format_sql,
            s.save_sql,
            s.export_md,
            s.export_sql,
            s.sql_placeholder,
            s.lines_unit,
            s.timeout_label,
            s.timeout_desc,
            s.timeout_off,
            s.snippets_title,
            s.save_tab,
            s.filter_snippets,
            s.no_snippets,
            s.monitor_sessions,
            s.monitor_storage,
            s.monitor_refresh,
            s.monitor_empty_sessions,
            s.monitor_empty_tables,
            s.monitor_loading,
            s.git_deploy_tab,
            s.git_table_ddl,
        ] {
            assert!(!field.trim().is_empty(), "empty i18n string in {lang:?}");
        }
    }

    let vi = i18n::strings(Language::Vi);
    assert_eq!(vi.format_sql, "Định Dạng");
    assert_eq!(vi.dba_monitor, "Giám Sát");
    assert_eq!(vi.snippets, "Mẫu SQL");

    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    let mut app = ZBaseApp::new();
    app.bootstrap(&mut ctx);

    for lang in [Language::Vi, Language::Ja] {
        app.dispatch(AppCommand::SelectLanguage(lang), &mut ctx);
        app.dispatch(AppCommand::ToggleSnippetsModal, &mut ctx);
        let (n1, ..) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
        assert!(n1 > 0);
        app.dispatch(AppCommand::CloseOverlay, &mut ctx);
        app.dispatch(AppCommand::ToggleSettingsModal, &mut ctx);
        let (n2, ..) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
        assert!(n2 > 0);
        app.dispatch(AppCommand::CloseOverlay, &mut ctx);
        app.dispatch(AppCommand::ToggleRightDrawer(DrawerKind::DbaMonitor), &mut ctx);
        let (n3, ..) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
        assert!(n3 > 0);
    }
}
