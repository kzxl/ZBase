use crate::app::command::AppCommand;
use crate::app::state::{ActiveOverlay, ResultTabView};
use crate::app::v3::profiler_diff::current_tab_result_set;
use crate::app::ZBaseApp;
use crate::platform::config::Language;
use crate::platform::i18n_v3::v3_strings;
use std::collections::HashSet;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};
use zbase_core::{
    compute_quick_column_stats, export_erd_pdf_file, export_erd_svg_file, ErExportTheme,
    ErLayoutMode, ModelLang,
};
use zero_ui::{
    run_headless_smoke_test, AppEvent, KeyCode, Rect, TextMeasurer, UiContext, UiTree,
    ZApplication, ZTheme,
};

#[test]
fn v3_commands_are_bijective_and_all_eight_languages_cover_v3_strings() {
    let cmds = [
        AppCommand::OpenColumnProfiler,
        AppCommand::SelectProfileColumn(0),
        AppCommand::SelectProfileColumn(5),
        AppCommand::ShowProfilerTab,
        AppCommand::PinResultBaseline,
        AppCommand::CompareWithBaseline,
        AppCommand::ClearResultBaseline,
        AppCommand::ShowResultDiffTab,
        AppCommand::OpenErDiagramModal,
        AppCommand::CopyErMermaid,
        AppCommand::ErCanvasInteract,
        AppCommand::FocusErSearch,
        AppCommand::ToggleErHideSystem,
        AppCommand::ToggleErOnlyRelated,
        AppCommand::ToggleErSnapGrid,
        AppCommand::ToggleErExpandAll,
        AppCommand::ToggleErFullscreen,
        AppCommand::ErZoomIn,
        AppCommand::ErZoomOut,
        AppCommand::ErZoomReset,
        AppCommand::ErFitView,
        AppCommand::ErResetLayout,
        AppCommand::ExportErSvg,
        AppCommand::ExportErPng,
        AppCommand::ExportErPdf,
        AppCommand::SetErLayoutMode(ErLayoutMode::Layered),
        AppCommand::SetErLayoutMode(ErLayoutMode::PrefixCluster),
        AppCommand::SetErLayoutMode(ErLayoutMode::Grid),
        AppCommand::JumpToFkRow,
        AppCommand::ToggleReadOnlyLock,
        AppCommand::EstimateSafetyImpact,
        AppCommand::ConfirmSafeRun,
        AppCommand::ToggleSqlVarsBar,
        AppCommand::FocusSqlVar(0),
        AppCommand::FocusSqlVar(3),
        AppCommand::RunBenchmark(5),
        AppCommand::RunBenchmark(10),
        AppCommand::OpenCodegenModal(false),
        AppCommand::OpenCodegenModal(true),
        AppCommand::SelectCodegenLang(ModelLang::CSharp),
        AppCommand::SelectCodegenLang(ModelLang::Rust),
        AppCommand::SelectCodegenLang(ModelLang::TypeScript),
        AppCommand::SelectCodegenLang(ModelLang::JsonSchema),
        AppCommand::CopyGeneratedModel,
        AppCommand::ToggleGoToRow,
        AppCommand::FocusGoToRowInput,
        AppCommand::BrowseTableVirtual,
        AppCommand::StopStreamingQuery,
        AppCommand::ToggleToolsMenu,
    ];
    let mut seen = HashSet::new();
    for cmd in cmds {
        assert!(cmd.is_v3_command(), "{cmd:?} must be classified as V3");
        let id = cmd.to_id();
        assert!(seen.insert(id), "Duplicate ActionId {id} for {cmd:?}");
        assert_eq!(AppCommand::from_id(id), Some(cmd));
    }

    for &lang in &Language::ALL {
        let s = v3_strings(lang);
        let all_fields = [
            s.profile_col,
            s.profiler_tab,
            s.distinct_label,
            s.null_pct_label,
            s.avg_p95_label,
            s.top_values_label,
            s.pin_baseline,
            s.diff_baseline,
            s.clear_baseline,
            s.result_diff_tab,
            s.added_label,
            s.modified_label,
            s.removed_label,
            s.unchanged_label,
            s.er_diagram,
            s.copy_mermaid,
            s.jump_fk_row,
            s.read_only_lock,
            s.read_only_unlocked,
            s.safety_title,
            s.estimate_impact,
            s.confirm_execute,
            s.sql_vars_btn,
            s.benchmark_btn,
            s.benchmark_title,
            s.rerun_5x,
            s.rerun_10x,
            s.codegen_title,
            s.copy_model,
            s.ctx_generate_model,
        ];
        for f in all_fields {
            assert!(!f.trim().is_empty(), "Empty V3 translation for {lang:?}");
        }
    }
}

#[test]
fn v3_profiler_quick_stats_result_diff_er_fk_codegen_safety_vars_and_bench_work() {
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    // 1. Run baseline query & verify Quick Column Aggregates + Column Profiler + GPU Charts render.
    let rs = current_tab_result_set(&app.tabs[app.active_tab]).expect("initial query result");
    let stats = compute_quick_column_stats(rs, rs.column_count().saturating_sub(1), None);
    assert!(stats.is_some());

    app.dispatch(AppCommand::PinResultBaseline, &mut ctx);
    assert!(app.v2.v3.result_diff.baseline.is_some());

    app.dispatch(AppCommand::OpenColumnProfiler, &mut ctx);
    assert_eq!(app.tabs[app.active_tab].result_view, ResultTabView::Profiler);
    assert!(app.v2.v3.profiler.profile.is_some());
    app.dispatch(AppCommand::SelectProfileColumn(2), &mut ctx);
    let (n_prof, ..) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(n_prof > 60);

    // 2. Result Set Diff: run a filtered query and diff against pinned baseline.
    app.dispatch(AppCommand::NewTab, &mut ctx);
    let t_idx = app.active_tab;
    app.tabs[t_idx].editor.value = "SELECT Id, Code, Branch, Status, Amount FROM Invoices WHERE Status = 'POSTED';".into();
    app.dispatch(AppCommand::RunQuery, &mut ctx);
    app.dispatch(AppCommand::CompareWithBaseline, &mut ctx);
    assert_eq!(app.tabs[app.active_tab].result_view, ResultTabView::ResultDiff);
    let rep = app.v2.v3.result_diff.report.as_ref().expect("diff report");
    assert!(rep.removed + rep.modified + rep.added + rep.unchanged > 0);
    let (n_diff, ..) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(n_diff > 60);
    app.dispatch(AppCommand::ClearResultBaseline, &mut ctx);
    assert!(app.v2.v3.result_diff.baseline.is_none());

    // 3. ER Diagram Modal + Mermaid Export + FK Jump (StockLedger.InvoiceId -> Invoices.Id).
    app.dispatch(AppCommand::OpenErDiagramModal, &mut ctx);
    assert!(matches!(app.overlay, ActiveOverlay::ErDiagramModal));
    assert!(app.v2.v3.er_diagram.mermaid.contains("erDiagram"));
    let model = app.v2.v3.er_diagram.model.as_ref().expect("ER diagram model");
    assert!(!model.nodes.is_empty());
    assert!(!model.edges.is_empty());
    let (n_er, ..) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(n_er > 60);
    app.dispatch(AppCommand::CloseOverlay, &mut ctx);

    app.dispatch(AppCommand::NewTab, &mut ctx);
    let ledger_tab = app.active_tab;
    app.tabs[ledger_tab].editor.value = "SELECT Id, InvoiceId, Sku, Qty FROM StockLedger;".into();
    app.dispatch(AppCommand::RunQuery, &mut ctx);
    app.tabs[ledger_tab].selected_cell = Some((0, 1));
    let tabs_before_fk = app.tabs.len();
    app.dispatch(AppCommand::JumpToFkRow, &mut ctx);
    assert_eq!(app.tabs.len(), tabs_before_fk + 1);
    assert!(app.tabs[app.active_tab].title.contains("Invoices"));
    let fk_rs = current_tab_result_set(&app.tabs[app.active_tab]).expect("FK jump result");
    assert_eq!(fk_rs.row_count(), 1);

    // 4. Data Model Codegen across all 4 languages (C#, Rust, TypeScript, JSON Schema).
    app.dispatch(AppCommand::OpenCodegenModal(true), &mut ctx);
    assert!(matches!(app.overlay, ActiveOverlay::CodegenModal));
    assert!(app.v2.v3.codegen.code.contains("public sealed record"));
    for lang in [
        ModelLang::Rust,
        ModelLang::TypeScript,
        ModelLang::JsonSchema,
        ModelLang::CSharp,
    ] {
        app.dispatch(AppCommand::SelectCodegenLang(lang), &mut ctx);
        assert!(!app.v2.v3.codegen.code.trim().is_empty());
    }
    let (n_cg, ..) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(n_cg > 60);
    app.dispatch(AppCommand::CopyGeneratedModel, &mut ctx);
    app.dispatch(AppCommand::CloseOverlay, &mut ctx);

    // 5. Smart Safety Guard: Read-Only Lock + Missing WHERE confirmation + Impact Estimate.
    app.dispatch(AppCommand::NewTab, &mut ctx);
    let safe_tab = app.active_tab;
    app.tabs[safe_tab].editor.value = "DELETE FROM Invoices;".into();
    app.dispatch(AppCommand::ToggleReadOnlyLock, &mut ctx);
    assert!(app.v2.v3.read_only_lock);
    app.dispatch(AppCommand::RunQuery, &mut ctx);
    assert!(!matches!(app.overlay, ActiveOverlay::SafetyConfirmModal));
    assert!(app.tabs[safe_tab].output().is_none());

    app.dispatch(AppCommand::ToggleReadOnlyLock, &mut ctx);
    assert!(!app.v2.v3.read_only_lock);
    app.dispatch(AppCommand::RunQuery, &mut ctx);
    assert!(matches!(app.overlay, ActiveOverlay::SafetyConfirmModal));
    app.dispatch(AppCommand::EstimateSafetyImpact, &mut ctx);
    let est = app.v2.v3.safety.estimated_rows.as_deref().unwrap_or("");
    assert!(est.contains("row(s)"), "unexpected impact estimate: {est}");
    let (n_safe, ..) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(n_safe > 60);
    app.dispatch(AppCommand::CloseOverlay, &mut ctx);

    // 6. SQL Variables Bar substitution + 5x GPU Benchmark Sparkline.
    app.dispatch(AppCommand::NewTab, &mut ctx);
    let var_tab = app.active_tab;
    app.tabs[var_tab].editor.value = "SELECT Id, Code, Amount FROM Invoices WHERE Id = @inv_id;".into();
    app.dispatch(AppCommand::ToggleSqlVarsBar, &mut ctx);
    assert!(app.v2.v3.sql_vars.open);
    assert_eq!(app.v2.v3.sql_vars.entries.len(), 1);
    app.dispatch(AppCommand::FocusSqlVar(0), &mut ctx);
    app.update(AppEvent::TextInput("1".into()), &mut ctx);
    assert_eq!(app.v2.v3.sql_vars.entries[0].input.value, "1");
    app.update(AppEvent::KeyPress(KeyCode::Enter), &mut ctx);
    let var_rs = current_tab_result_set(&app.tabs[var_tab]).expect("var query result");
    assert_eq!(var_rs.row_count(), 1);

    app.dispatch(AppCommand::RunBenchmark(5), &mut ctx);
    assert!(matches!(app.overlay, ActiveOverlay::BenchmarkModal));
    let b_stats = app.v2.v3.benchmark.stats.as_ref().expect("benchmark stats");
    assert_eq!(b_stats.runs, 5);
    assert!(b_stats.min_ms <= b_stats.p50_ms && b_stats.p50_ms <= b_stats.p95_ms);
    let (n_bench, ..) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(n_bench > 60);
    app.dispatch(AppCommand::CloseOverlay, &mut ctx);

    // 7. Render across all 8 UI languages with V3 controls enabled.
    for &lang in &Language::ALL {
        app.dispatch(AppCommand::SelectLanguage(lang), &mut ctx);
        let (nodes, ..) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
        assert!(nodes > 60);
    }
}

#[test]
fn er_diagram_supports_zoom_pan_drag_layouts_and_svg_png_pdf_export() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp_root = std::env::temp_dir().join(format!("zbase_erd_{nanos}"));
    let _ = fs::create_dir_all(&temp_root);

    let mut app = ZBaseApp::new();
    app.config_path = temp_root.join("config.json");
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    app.dispatch(AppCommand::OpenErDiagramModal, &mut ctx);
    assert!(matches!(app.overlay, ActiveOverlay::ErDiagramModal));
    let (nodes_open, quads_open, texts_open, _) =
        run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(nodes_open > 40 && quads_open > 10 && texts_open > 10);

    // Verify zoom-to-cursor keeps world point under pointer invariant.
    let rect = Rect::new(40.0, 120.0, 1000.0, 600.0);
    app.v2.v3.er_diagram.viewport_rect = rect;
    let cursor_pt = (540.0, 420.0);
    let z0 = app.v2.v3.er_diagram.zoom;
    let w_before = (
        (cursor_pt.0 - rect.x - app.v2.v3.er_diagram.pan_x) / z0,
        (cursor_pt.1 - rect.y - app.v2.v3.er_diagram.pan_y) / z0,
    );
    app.update(
        AppEvent::MouseWheel {
            delta_y: 1.0,
            x: cursor_pt.0,
            y: cursor_pt.1,
        },
        &mut ctx,
    );
    let z1 = app.v2.v3.er_diagram.zoom;
    assert!(z1 > z0);
    let w_after = (
        (cursor_pt.0 - rect.x - app.v2.v3.er_diagram.pan_x) / z1,
        (cursor_pt.1 - rect.y - app.v2.v3.er_diagram.pan_y) / z1,
    );
    assert!((w_before.0 - w_after.0).abs() < 0.01);
    assert!((w_before.1 - w_after.1).abs() < 0.01);

    // Drag first node and verify 16px snap-to-grid + persistence.
    let (n0_x, n0_y, n0_key) = {
        let n0 = &app
            .v2
            .v3
            .er_diagram
            .model
            .as_ref()
            .expect("model")
            .nodes[0];
        (n0.x, n0.y, n0.key.clone())
    };
    let screen_n0 = (
        rect.x + app.v2.v3.er_diagram.pan_x + (n0_x + 20.0) * z1,
        rect.y + app.v2.v3.er_diagram.pan_y + (n0_y + 12.0) * z1,
    );
    let canvas_act = AppCommand::ErCanvasInteract.to_id();
    app.update(
        AppEvent::PointerDown {
            action: canvas_act,
            x: screen_n0.0,
            y: screen_n0.1,
            rect,
        },
        &mut ctx,
    );
    assert_eq!(app.v2.v3.er_diagram.selected_node, Some(0));
    app.update(
        AppEvent::PointerDrag {
            action: canvas_act,
            x: screen_n0.0 + 42.0 * z1,
            y: screen_n0.1 + 35.0 * z1,
            dx: 42.0 * z1,
            dy: 35.0 * z1,
            rect,
        },
        &mut ctx,
    );
    app.update(
        AppEvent::PointerUp {
            action: canvas_act,
            x: screen_n0.0 + 42.0 * z1,
            y: screen_n0.1 + 35.0 * z1,
            rect,
        },
        &mut ctx,
    );
    let moved_n0 = &app
        .v2
        .v3
        .er_diagram
        .model
        .as_ref()
        .expect("model")
        .nodes[0];
    assert_eq!((moved_n0.x % 16.0).abs(), 0.0);
    assert!(app.v2.v3.er_diagram.manual_positions.contains_key(&n0_key));
    assert!(temp_root.join("erd_layouts.json").exists());

    // Double click expands/toggles columns, and layout switches + search work.
    app.update(
        AppEvent::DoubleClick {
            action: Some(canvas_act),
            x: rect.x + app.v2.v3.er_diagram.pan_x + (moved_n0.x + 20.0) * z1,
            y: rect.y + app.v2.v3.er_diagram.pan_y + (moved_n0.y + 12.0) * z1,
        },
        &mut ctx,
    );
    assert!(app.v2.v3.er_diagram.expanded_keys.contains(&n0_key));

    for mode in ErLayoutMode::ALL {
        app.dispatch(AppCommand::SetErLayoutMode(mode), &mut ctx);
        assert_eq!(app.v2.v3.er_diagram.layout_mode, mode);
    }
    app.dispatch(AppCommand::ToggleErHideSystem, &mut ctx);
    app.dispatch(AppCommand::ToggleErFullscreen, &mut ctx);
    app.dispatch(AppCommand::FocusErSearch, &mut ctx);
    app.update(AppEvent::TextInput("Invoices".into()), &mut ctx);
    app.update(AppEvent::KeyPress(KeyCode::Enter), &mut ctx);
    assert!(app.v2.v3.er_diagram.selected_node.is_some());

    // Export SVG, 2x PNG, and PDF files and validate headers.
    let model = app.v2.v3.er_diagram.model.as_ref().expect("model");
    let svg_path = temp_root.join("erd.svg");
    export_erd_svg_file(model, ErExportTheme::Dark, &svg_path).expect("svg export");
    let svg_raw = fs::read_to_string(&svg_path).expect("read svg");
    assert!(svg_raw.starts_with("<svg ") && svg_raw.contains("Invoices"));

    let png_path = temp_root.join("erd.png");
    let (pw, ph) =
        crate::app::v3::erd_export_png::export_erd_png_file(model, ErExportTheme::Light, 2.0, &png_path)
            .expect("png export");
    assert!(pw > 400 && ph > 300);
    let png_bytes = fs::read(&png_path).expect("read png");
    assert_eq!(&png_bytes[..8], b"\x89PNG\r\n\x1a\n");

    let pdf_path = temp_root.join("erd.pdf");
    export_erd_pdf_file(model, ErExportTheme::Print, &pdf_path).expect("pdf export");
    let pdf_bytes = fs::read(&pdf_path).expect("read pdf");
    assert!(pdf_bytes.starts_with(b"%PDF-1.4"));
    assert!(String::from_utf8_lossy(&pdf_bytes).trim_end().ends_with("%%EOF"));

    let _ = fs::remove_dir_all(&temp_root);
}

#[test]
fn ide_layout_tools_menu_activity_rail_and_mongo_context_render() {
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);
    assert!(!app.tools_menu_open);
    let (closed_nodes, _, _, _) = run_headless_smoke_test(&app, &ctx, 1360.0, 840.0);
    app.dispatch(AppCommand::ToggleToolsMenu, &mut ctx);
    assert!(app.tools_menu_open);
    let (open_nodes, _, _, _) = run_headless_smoke_test(&app, &ctx, 1360.0, 840.0);
    assert!(open_nodes > closed_nodes);
    app.update(AppEvent::KeyPress(KeyCode::Escape), &mut ctx);
    assert!(!app.tools_menu_open);
    app.dispatch(AppCommand::ToggleToolsMenu, &mut ctx);
    app.dispatch(AppCommand::OpenErDiagramModal, &mut ctx);
    assert!(!app.tools_menu_open);
    assert!(matches!(app.overlay, ActiveOverlay::ErDiagramModal));
    app.dispatch(AppCommand::CloseOverlay, &mut ctx);
    app.active_db_kind = zbase_core::DbKind::Mongo;
    app.active_db = "analytics".into();
    let (mongo_nodes, _, _, _) = run_headless_smoke_test(&app, &ctx, 1360.0, 840.0);
    assert!(mongo_nodes > 40);
    struct M;
    impl TextMeasurer for M {
        fn measure(&mut self, t: &str, fs: f32, _: bool, _: bool, _: Option<f32>) -> (f32, f32) {
            ((t.len() as f32 * fs * 0.6).max(6.0), (fs * 1.35).ceil())
        }
    }
    let check = |app: &ZBaseApp, ctx: &UiContext, ids: &[u64], min_h: f32| {
        let mut tree = UiTree::new();
        tree.build_and_layout(app.view(ctx), 1360.0, 840.0, &mut M);
        let rects: Vec<_> = ids.iter().map(|id| tree.action_rect(*id).expect("item rect")).collect();
        for (i, r) in rects.iter().enumerate() {
            assert!(r.h >= min_h && r.w >= 180.0, "squished rect {r:?}");
            assert!(i == 0 || r.y >= rects[i - 1].y + min_h - 0.5, "overlapping rows: {rects:?}");
        }
    };
    app.available_databases = (0..5).map(|i| format!("db_{i}")).collect();
    app.db_picker_open = true;
    let db_ids: Vec<_> = (0..5).map(|i| AppCommand::SelectDatabase(i).to_id()).collect();
    check(&app, &ctx, &db_ids, 24.0);
    app.dispatch(AppCommand::ToggleToolsMenu, &mut ctx);
    check(&app, &ctx, &[AppCommand::OpenErDiagramModal.to_id(), AppCommand::OpenSchemaDiffModal.to_id(), AppCommand::OpenImportDataModal.to_id(), AppCommand::ToggleCommandPalette.to_id()], 26.0);
    app.dispatch(AppCommand::OpenConnectModal, &mut ctx);
    app.dispatch(AppCommand::ToggleConnectKindPicker, &mut ctx);
    let kind_ids = [zbase_core::DbKind::Mssql, zbase_core::DbKind::Postgres, zbase_core::DbKind::Mysql, zbase_core::DbKind::Mongo, zbase_core::DbKind::Sqlite].map(|k| AppCommand::SelectConnectKind(k).to_id());
    check(&app, &ctx, &kind_ids, 26.0);
}
