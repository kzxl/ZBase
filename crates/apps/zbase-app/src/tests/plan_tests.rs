use crate::app::command::AppCommand;
use crate::app::keybindings::map_key_to_command;
use crate::app::state::ResultTabView;
use crate::app::ZBaseApp;
use zbase_plan::{parse_mssql_showplan, PlanMetricAxis, PlanMode};
use zero_ui::{run_headless_smoke_test, KeyCode, KeyModifiers, UiContext, ZTheme};

#[test]
fn plan_commands_are_bijective_and_ctrl_l_ctrl_m_mapped() {
    let cmds = [
        AppCommand::RunEstimatedPlan,
        AppCommand::RunActualPlan,
        AppCommand::ShowPlanTab,
        AppCommand::SetPlanMetricAxis(PlanMetricAxis::CostPct),
        AppCommand::SetPlanMetricAxis(PlanMetricAxis::ExclusiveTimeMs),
        AppCommand::SetPlanMetricAxis(PlanMetricAxis::LogicalReads),
        AppCommand::SetPlanMetricAxis(PlanMetricAxis::RowMismatch),
        AppCommand::CopyMissingIndexDdl(0),
        AppCommand::CopyMissingIndexDdl(3),
    ];
    for cmd in cmds {
        assert_eq!(AppCommand::from_id(cmd.to_id()), Some(cmd));
    }

    let app = ZBaseApp::new();
    let ctx = UiContext::new(ZTheme::obsidian_dark());
    let ctrl = KeyModifiers {
        ctrl: true,
        ..Default::default()
    };
    assert_eq!(
        map_key_to_command(KeyCode::KeyL, ctrl, &app, &ctx),
        Some(AppCommand::RunEstimatedPlan)
    );
    assert_eq!(
        map_key_to_command(KeyCode::KeyM, ctrl, &app, &ctx),
        Some(AppCommand::RunActualPlan)
    );
}

#[test]
fn triggers_estimated_and_actual_plan_on_demo_sqlite_and_renders_plan_tab() {
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);
    app.tabs[0].editor.value = "SELECT * FROM Invoices ORDER BY Amount DESC;".into();

    // Estimated plan (Ctrl+L)
    app.dispatch(AppCommand::RunEstimatedPlan, &mut ctx);
    let tab = &app.tabs[0];
    assert_eq!(tab.result_view, ResultTabView::ExecutionPlan);
    let est = tab.execution_plan.as_ref().expect("estimated plan");
    assert_eq!(est.mode, PlanMode::Estimated);
    assert_eq!(est.engine, "SQLite");
    assert!(!est.nodes.is_empty());

    // Actual plan (Ctrl+M) returns rows + plan
    app.dispatch(AppCommand::RunActualPlan, &mut ctx);
    let act = app.tabs[0].execution_plan.as_ref().expect("actual plan");
    assert_eq!(act.mode, PlanMode::Actual);
    assert!(app.tabs[0].output().is_some_and(|o| !o.result_sets.is_empty()));

    // Axis switcher & headless layout smoke check
    app.dispatch(
        AppCommand::SetPlanMetricAxis(PlanMetricAxis::ExclusiveTimeMs),
        &mut ctx,
    );
    assert_eq!(app.tabs[0].plan_axis, PlanMetricAxis::ExclusiveTimeMs);

    let (nodes, quads, texts, _) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(nodes > 50);
    assert!(quads > 10);
    assert!(texts > 10);
}

#[test]
fn renders_mssql_showplan_report_and_handles_copy_missing_index() {
    let xml = r#"<ShowPlanXML xmlns="http://schemas.microsoft.com/sqlserver/2004/07/showplan">
      <BatchSequence><Batch><Statements>
        <StmtSimple StatementText="SELECT Id FROM dbo.Orders WHERE CustomerId = 1" StatementSubTreeCost="1.25">
          <QueryPlan DegreeOfParallelism="1">
            <MissingIndexGroups>
              <MissingIndexGroup Impact="72.4">
                <MissingIndex Database="[App]" Schema="[dbo]" Table="[Orders]">
                  <ColumnGroup Usage="EQUALITY"><Column Name="[CustomerId]" /></ColumnGroup>
                </MissingIndex>
              </MissingIndexGroup>
            </MissingIndexGroups>
            <RelOp NodeId="0" PhysicalOp="Clustered Index Scan" LogicalOp="Clustered Index Scan" EstimateRows="250" EstimateIO="1.2" EstimateCPU="0.05" EstimatedTotalSubtreeCost="1.25" Parallel="0">
              <RunTimeInformation><RunTimeCountersPerThread ActualRows="250" ActualExecutions="1" ActualElapsedms="18" ActualCPUms="12" ActualLogicalReads="6400" /></RunTimeInformation>
              <IndexScan><Object Schema="[dbo]" Table="[Orders]" Index="[PK_Orders]" /></IndexScan>
            </RelOp>
          </QueryPlan>
        </StmtSimple>
      </Statements></Batch></BatchSequence>
    </ShowPlanXML>"#;

    let report = parse_mssql_showplan(xml, PlanMode::Actual).expect("parse mssql xml");
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);
    app.tabs[0].execution_plan = Some(report);
    app.tabs[0].result_view = ResultTabView::ExecutionPlan;

    app.dispatch(AppCommand::CopyMissingIndexDdl(0), &mut ctx);
    assert!(app
        .notice
        .as_ref()
        .is_some_and(|n| n.message.contains("CREATE INDEX DDL")));

    let (nodes, quads, texts, _) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(nodes > 50);
    assert!(quads > 10);
    assert!(texts > 10);
}

#[test]
fn estimated_plan_preserves_existing_results_and_virtual_grid_tab_switching() {
    use std::sync::{Arc, Mutex};
    use zbase_core::{
        ColumnData, ColumnSchema, ColumnType, DbKind, RemotePagedStore, RemoteTableSpec, ResultSet,
        VirtualGridSource,
    };
    use zero_ui::StatusTone;

    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);
    assert!(app.tabs[0].output().is_some_and(|o| !o.result_sets.is_empty()));

    // Case 1: Est. Plan switches to Plan view without wiping existing ResultSet.
    app.tabs[0].editor.value = "SELECT * FROM Invoices ORDER BY Amount DESC;".into();
    app.dispatch(AppCommand::RunEstimatedPlan, &mut ctx);
    assert_eq!(app.tabs[0].result_view, ResultTabView::ExecutionPlan);
    assert!(app.tabs[0].execution_plan.is_some());
    assert!(app.tabs[0].output().is_some_and(|o| !o.result_sets.is_empty()));

    app.dispatch(AppCommand::SelectResultSet(0), &mut ctx);
    assert_eq!(app.tabs[0].result_view, ResultTabView::ResultSet(0));
    assert!(app.tabs[0].active_result_set().is_some());

    // Case 2: Failing Est. Plan preserves prior Ready results instead of replacing with Error.
    app.tabs[0].editor.value = "SELECT * FROM nonexistent_table_xyz;".into();
    app.dispatch(AppCommand::RunEstimatedPlan, &mut ctx);
    assert!(app.tabs[0].output().is_some_and(|o| !o.result_sets.is_empty()));
    assert!(app
        .notice
        .as_ref()
        .is_some_and(|n| n.tone == StatusTone::Danger));

    // Case 3: VirtualGridSource results stay intact and render Result 1 + Plan buttons headlessly.
    let cols = vec![ColumnSchema {
        name: "id".into(),
        col_type: ColumnType::Int64,
    }];
    let first_page = ResultSet {
        columns: cols.clone(),
        data: vec![ColumnData::from_i64(vec![Some(1), Some(2)])],
    };
    let spec = RemoteTableSpec {
        schema: "dbo".into(),
        table: "Invoices".into(),
        db_kind: DbKind::Sqlite,
        pk_columns: vec!["id".into()],
    };
    let store = RemotePagedStore::new(spec, cols, 250, Some(first_page));
    let source = VirtualGridSource::RemotePaged(Arc::new(Mutex::new(store)));
    app.apply_virtual_table_opened(0, source);
    app.tabs[0].editor.value = "SELECT * FROM Invoices;".into();

    app.dispatch(AppCommand::RunEstimatedPlan, &mut ctx);
    assert_eq!(app.tabs[0].result_view, ResultTabView::ExecutionPlan);
    assert!(app.tabs[0].virtual_source.is_some());
    let (plan_nodes, _, _, _) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(plan_nodes > 50);

    app.dispatch(AppCommand::SelectResultSet(0), &mut ctx);
    assert_eq!(app.tabs[0].result_view, ResultTabView::ResultSet(0));
    let (grid_nodes, _, _, _) = run_headless_smoke_test(&app, &ctx, 1280.0, 800.0);
    assert!(grid_nodes > 50);
}
