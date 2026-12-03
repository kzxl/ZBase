use zbase_core::{ColumnData, ColumnSchema, ColumnType, QueryOutput, ResultSet};

use crate::model::{PlanMetricAxis, PlanMode, PlanSeverity};
use crate::{parse_mssql_showplan, parse_sqlite_eqp};

const SAMPLE_ACTUAL_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<ShowPlanXML xmlns="http://schemas.microsoft.com/sqlserver/2004/07/showplan">
  <BatchSequence><Batch><Statements>
    <StmtSimple StatementText="SELECT o.OrderId, c.Name FROM dbo.Orders o JOIN dbo.Customers c ON o.CustomerId = c.Id WHERE c.Code = @p1 ORDER BY o.CreatedAt" StatementSubTreeCost="2.50" StatementOptmLevel="FULL">
      <QueryPlan DegreeOfParallelism="1">
        <MissingIndexGroups>
          <MissingIndexGroup Impact="84.5">
            <MissingIndex Database="[SalesDb]" Schema="[dbo]" Table="[Orders]">
              <ColumnGroup Usage="EQUALITY"><Column Name="[CustomerId]" /></ColumnGroup>
              <ColumnGroup Usage="INCLUDE"><Column Name="[OrderId]" /><Column Name="[CreatedAt]" /></ColumnGroup>
            </MissingIndex>
          </MissingIndexGroup>
        </MissingIndexGroups>
        <MemoryGrantInfo RequestedMemory="131072" GrantedMemory="131072" MaxUsedMemory="1024" />
        <WaitStats>
          <Wait WaitType="PAGEIOLATCH_SH" WaitTimeMs="42" WaitCount="12" />
        </WaitStats>
        <QueryTimeStats ElapsedTime="180" CpuTime="120" />
        <ParameterList>
          <ColumnReference Column="@p1" ParameterDataType="varchar(20)" ParameterCompiledValue="'A1'" ParameterRuntimeValue="'Z999'" />
        </ParameterList>
        <RelOp NodeId="0" PhysicalOp="Sort" LogicalOp="Sort" EstimateRows="100" EstimateIO="0.10" EstimateCPU="0.65" EstimatedTotalSubtreeCost="2.50" Parallel="0">
          <Warnings><SpillToTempDb SpillLevel="1" /></Warnings>
          <RunTimeInformation>
            <RunTimeCountersPerThread ActualRows="15000" ActualExecutions="1" ActualElapsedms="180" ActualCPUms="120" ActualLogicalReads="10" />
          </RunTimeInformation>
          <Sort>
            <RelOp NodeId="1" PhysicalOp="Nested Loops" LogicalOp="Inner Join" EstimateRows="100" EstimateIO="0.0" EstimateCPU="0.05" EstimatedTotalSubtreeCost="1.75" Parallel="0">
              <RunTimeInformation>
                <RunTimeCountersPerThread ActualRows="15000" ActualExecutions="1" ActualElapsedms="110" ActualCPUms="80" />
              </RunTimeInformation>
              <NestedLoops>
                <RelOp NodeId="2" PhysicalOp="Clustered Index Scan" LogicalOp="Clustered Index Scan" EstimateRows="20" EstimateIO="0.90" EstimateCPU="0.10" EstimatedTotalSubtreeCost="1.00" Parallel="0">
                  <Warnings PlanAffectingConvert="1" />
                  <RunTimeInformation>
                    <RunTimeCountersPerThread ActualRows="15000" ActualExecutions="1" ActualElapsedms="65" ActualCPUms="50" ActualLogicalReads="12000" ActualPhysicalReads="80" />
                  </RunTimeInformation>
                  <IndexScan>
                    <Object Schema="[dbo]" Table="[Orders]" Index="[PK_Orders]" />
                    <Predicate><ScalarOperator ScalarString="CONVERT_IMPLICIT(nvarchar(20), [Code], 0)=@p1" /></Predicate>
                  </IndexScan>
                </RelOp>
                <RelOp NodeId="3" PhysicalOp="Key Lookup" LogicalOp="Key Lookup" EstimateRows="10" EstimateIO="0.60" EstimateCPU="0.10" EstimatedTotalSubtreeCost="0.70" Parallel="0">
                  <RunTimeInformation>
                    <RunTimeCountersPerThread ActualRows="15000" ActualExecutions="15000" ActualElapsedms="30" ActualCPUms="20" ActualLogicalReads="45000" />
                  </RunTimeInformation>
                  <IndexScan Lookup="true">
                    <Object Schema="[dbo]" Table="[Customers]" Index="[PK_Customers]" />
                  </IndexScan>
                </RelOp>
              </NestedLoops>
            </RelOp>
          </Sort>
        </RelOp>
      </QueryPlan>
    </StmtSimple>
  </Statements></Batch></BatchSequence>
</ShowPlanXML>"#;

#[test]
fn mssql_actual_plan_parses_exclusive_metrics_and_rules() {
    let report = parse_mssql_showplan(SAMPLE_ACTUAL_XML, PlanMode::Estimated).expect("parse xml");
    assert_eq!(report.mode, PlanMode::Actual);
    assert_eq!(report.nodes.len(), 4);

    // Root Sort subtree 180ms minus Nested Loops child 110ms = 70ms exclusive!
    let sort = &report.nodes[0];
    assert_eq!(sort.node_id, 0);
    assert_eq!(sort.exclusive_time_ms, Some(70.0));
    assert!((sort.est_cost_pct - 30.0).abs() < 0.01);

    // Nested Loops 110ms minus children (65 + 30) = 15ms
    assert_eq!(report.nodes[1].exclusive_time_ms, Some(15.0));
    assert_eq!(report.nodes[2].exclusive_time_ms, Some(65.0));
    assert_eq!(report.nodes[3].logical_reads, Some(45_000));

    // Missing Index DDL synthesis
    assert_eq!(report.missing_indexes.len(), 1);
    let mi = &report.missing_indexes[0];
    assert!(mi.create_ddl.contains("CREATE NONCLUSTERED INDEX [IX_Orders_CustomerId]"));
    assert!(mi.create_ddl.contains("ON [SalesDb].[dbo].[Orders] ([CustomerId])"));
    assert!(mi.create_ddl.contains("INCLUDE ([OrderId], [CreatedAt])"));

    // Wait stats + parameters
    assert_eq!(report.wait_stats[0].wait_type, "PAGEIOLATCH_SH");
    assert_eq!(report.parameter_diffs.len(), 1);

    assert!(report.diagnostics.iter().any(|d| d.rule_id == "ZBP001"));
    let rules: Vec<&str> = report.diagnostics.iter().map(|d| d.rule_id.as_str()).collect();
    for expected in ["ZBP001", "ZBP002", "ZBP003", "ZBP004", "ZBP005", "ZBP006", "ZBP007", "ZBP008", "ZBP009"] {
        assert!(rules.contains(&expected), "missing rule {expected} in {rules:?}");
    }
    assert_eq!(report.diagnostics[0].severity, PlanSeverity::Critical);
    assert_eq!(report.summary.bottleneck_node_id, Some(0));

    // Axis bar ratio sanity
    assert!((report.node_bar_ratio(sort, PlanMetricAxis::ExclusiveTimeMs) - 1.0).abs() < 1e-5);
    assert!(report.node_bar_ratio(&report.nodes[2], PlanMetricAxis::RowMismatch) > 0.5);
}

#[test]
fn sqlite_eqp_builds_tree_and_flags_scan_and_temp_btree() {
    let output = QueryOutput {
        result_sets: vec![ResultSet {
            columns: vec![
                ColumnSchema { name: "id".into(), col_type: ColumnType::Int64 },
                ColumnSchema { name: "parent".into(), col_type: ColumnType::Int64 },
                ColumnSchema { name: "notused".into(), col_type: ColumnType::Int64 },
                ColumnSchema { name: "detail".into(), col_type: ColumnType::Text },
            ],
            data: vec![
                ColumnData::from_i64(vec![Some(2), Some(4), Some(5)]),
                ColumnData::from_i64(vec![Some(0), Some(0), Some(0)]),
                ColumnData::from_i64(vec![Some(0), Some(0), Some(0)]),
                ColumnData::from_text(vec![
                    Some("SCAN orders".into()),
                    Some("SEARCH customers USING INDEX idx_cust (id=?)".into()),
                    Some("USE TEMP B-TREE FOR ORDER BY".into()),
                ]),
            ],
        }],
        affected_rows: 0,
        elapsed_ms: 14,
        messages: Vec::new(),
    };

    let report = parse_sqlite_eqp("SELECT * FROM orders", &output, PlanMode::Actual).expect("parse eqp");
    assert_eq!(report.engine, "SQLite");
    assert_eq!(report.nodes.len(), 3);
    assert_eq!(report.nodes[0].physical_op, "Scan");
    assert_eq!(report.nodes[0].target_object.as_deref(), Some("orders"));
    assert_eq!(report.nodes[1].physical_op, "Index Search");
    assert_eq!(report.nodes[2].physical_op, "Temp B-Tree Sort");

    let rules: Vec<&str> = report.diagnostics.iter().map(|d| d.rule_id.as_str()).collect();
    assert!(rules.contains(&"ZBP002"));
    assert!(rules.contains(&"ZBP010"));
}
