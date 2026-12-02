use crate::app::command::AppCommand;
use crate::app::state::{ActiveOverlay, ResultTabView};
use crate::app::v3::profiler_diff::current_tab_result_set;
use crate::app::ZBaseApp;
use crate::platform::config::Language;
use crate::platform::i18n_v3::v3_strings;
use std::collections::HashSet;
use zbase_core::{compute_quick_column_stats, ModelLang};
use zero_ui::{run_headless_smoke_test, AppEvent, KeyCode, UiContext, ZApplication, ZTheme};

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
