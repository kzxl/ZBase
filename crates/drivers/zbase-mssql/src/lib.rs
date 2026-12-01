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

pub mod metadata;
pub mod sp_runner;

pub use sp_runner::{build_exec_script, to_create_or_alter, ParamValue};
use zbase_core::{ConnectionProfile, DbDriver, DbError, DbKind, DbSession};

pub struct MssqlDriver;

impl DbDriver for MssqlDriver {
    fn kind(&self) -> DbKind {
        DbKind::Mssql
    }

    fn connect(&self, _profile: &ConnectionProfile) -> Result<Box<dyn DbSession>, DbError> {
        Err(DbError::Unsupported(
            "TDS network transport scheduled for Phase 1b".into(),
        ))
    }
}
