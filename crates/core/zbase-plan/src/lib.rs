#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::todo,
        clippy::unimplemented
    )
)]

pub mod diagnostics;
pub mod model;
pub mod mongo_json;
mod mssql_sections;
pub mod mssql_xml;
pub mod mysql_json;
pub mod postgres_json;
pub mod sqlite_eqp;

pub use model::{
    ExecutionPlanReport, MissingIndexAdvice, PlanDiagnostic, PlanMetricAxis, PlanMode, PlanNode,
    PlanSeverity, PlanSummary, ParameterDiff, WaitStatEntry,
};
pub use mongo_json::parse_mongo_explain_json;
pub use mssql_xml::parse_mssql_showplan;
pub use mysql_json::parse_mysql_explain_json;
pub use postgres_json::parse_postgres_explain_json;
pub use sqlite_eqp::{parse_sqlite_eqp, parse_sqlite_eqp_raw};

#[cfg(test)]
mod tests;

