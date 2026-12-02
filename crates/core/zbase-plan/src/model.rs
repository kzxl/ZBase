use serde::{Deserialize, Serialize};

/// Whether the plan contains optimizer estimates only or runtime counters as well.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlanMode {
    Estimated,
    Actual,
}

/// Active visualization axis for operator heatbars and hotspot ranking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PlanMetricAxis {
    #[default]
    CostPct,
    ExclusiveTimeMs,
    LogicalReads,
    RowMismatch,
}

impl PlanMetricAxis {
    pub fn label(self) -> &'static str {
        match self {
            Self::CostPct => "Cost %",
            Self::ExclusiveTimeMs => "Time ms",
            Self::LogicalReads => "Reads",
            Self::RowMismatch => "Est vs Act",
        }
    }
}

/// Severity level for DBA diagnostic findings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PlanSeverity {
    Info,
    Warning,
    Critical,
}

impl PlanSeverity {
    pub fn rank(self) -> u8 {
        match self {
            Self::Critical => 0,
            Self::Warning => 1,
            Self::Info => 2,
        }
    }
}

/// Normalized operator node in an execution plan tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanNode {
    pub node_id: usize,
    pub parent_id: Option<usize>,
    pub depth: usize,
    pub physical_op: String,
    pub logical_op: String,
    pub target_object: Option<String>,
    pub est_rows: f64,
    pub est_cost_pct: f64,
    pub est_subtree_cost: f64,
    pub act_rows: Option<u64>,
    pub act_executions: Option<u64>,
    pub exclusive_time_ms: Option<f64>,
    pub subtree_time_ms: Option<f64>,
    pub exclusive_cpu_ms: Option<f64>,
    pub logical_reads: Option<u64>,
    pub physical_reads: Option<u64>,
    pub parallel: bool,
    pub predicate: Option<String>,
    pub warnings: Vec<String>,
}

/// Missing index recommendation synthesized from optimizer MissingIndexGroups.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MissingIndexAdvice {
    pub table: String,
    pub impact_pct: f64,
    pub equality_cols: Vec<String>,
    pub inequality_cols: Vec<String>,
    pub include_cols: Vec<String>,
    pub create_ddl: String,
}

/// DBA heuristic finding on an operator or overall statement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanDiagnostic {
    pub rule_id: String,
    pub severity: PlanSeverity,
    pub node_id: Option<usize>,
    pub title: String,
    pub detail: String,
    pub fix_hint: String,
}

/// Per-query wait statistic reported in MSSQL Actual execution plans.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaitStatEntry {
    pub wait_type: String,
    pub wait_time_ms: u64,
    pub wait_count: u64,
}

/// Compiled vs runtime parameter value for parameter-sniffing inspection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParameterDiff {
    pub name: String,
    pub data_type: String,
    pub compiled_value: Option<String>,
    pub runtime_value: Option<String>,
}

/// High-level KPI rollups displayed in the Plan Summary strip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct PlanSummary {
    pub total_est_cost: f64,
    pub total_elapsed_ms: Option<f64>,
    pub total_cpu_ms: Option<f64>,
    pub total_logical_reads: Option<u64>,
    pub memory_grant_kb: Option<u64>,
    pub used_memory_kb: Option<u64>,
    pub degree_of_parallelism: Option<u32>,
    pub bottleneck_node_id: Option<usize>,
    pub bottleneck_op: Option<String>,
    pub non_trivial_reason: Option<String>,
}

/// Complete analyzed execution plan report (MSSQL Showplan XML or SQLite EQP).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExecutionPlanReport {
    pub engine: String,
    pub mode: PlanMode,
    pub statement_text: String,
    pub nodes: Vec<PlanNode>,
    pub missing_indexes: Vec<MissingIndexAdvice>,
    pub diagnostics: Vec<PlanDiagnostic>,
    pub wait_stats: Vec<WaitStatEntry>,
    pub parameter_diffs: Vec<ParameterDiff>,
    pub summary: PlanSummary,
    pub raw_plan: String,
}

impl ExecutionPlanReport {
    /// Returns `[0.0, 1.0]` normalized intensity for a node under the selected metric axis.
    pub fn node_bar_ratio(&self, node: &PlanNode, axis: PlanMetricAxis) -> f32 {
        let raw = match axis {
            PlanMetricAxis::CostPct => (node.est_cost_pct / 100.0).clamp(0.0, 1.0),
            PlanMetricAxis::ExclusiveTimeMs => {
                let max_t = self
                    .nodes
                    .iter()
                    .filter_map(|n| n.exclusive_time_ms)
                    .fold(0.0_f64, f64::max);
                if max_t > 0.0 {
                    node.exclusive_time_ms.unwrap_or(0.0) / max_t
                } else {
                    0.0
                }
            }
            PlanMetricAxis::LogicalReads => {
                let max_r = self
                    .nodes
                    .iter()
                    .filter_map(|n| n.logical_reads)
                    .max()
                    .unwrap_or(0);
                if max_r > 0 {
                    node.logical_reads.unwrap_or(0) as f64 / max_r as f64
                } else {
                    0.0
                }
            }
            PlanMetricAxis::RowMismatch => {
                let factor = Self::row_mismatch_factor(node).unwrap_or(1.0);
                // Log10 scale saturating at 1000x mismatch -> ratio 1.0
                if factor <= 1.0 {
                    0.0
                } else {
                    (factor.log10() / 3.0).clamp(0.0, 1.0)
                }
            }
        };
        raw.clamp(0.0, 1.0) as f32
    }

    /// Computes `max(est, act) / min(est, act).max(1.0)` when Actual rows exist.
    pub fn row_mismatch_factor(node: &PlanNode) -> Option<f64> {
        let act = node.act_rows? as f64;
        let est = node.est_rows.max(0.0);
        let big = act.max(est);
        let small = act.min(est).max(1.0);
        Some(big / small)
    }
}
