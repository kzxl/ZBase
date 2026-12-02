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

pub mod decode;
pub mod metadata;
pub mod monitor;
mod plan;
mod programmable;
mod schema;
pub mod session;
pub mod sp_runner;

pub use session::{build_mssql_config, MssqlSession, DEFAULT_MAX_ROWS};
pub use sp_runner::{
    build_deploy_script, build_exec_script, supports_create_or_alter, to_create_or_alter,
    ParamValue,
};
use zbase_core::{ConnectionProfile, DbDriver, DbError, DbKind, DbSession, RuntimeSecret};

pub struct MssqlDriver;

impl DbDriver for MssqlDriver {
    fn kind(&self) -> DbKind {
        DbKind::Mssql
    }

    fn connect_with_secret(
        &self,
        profile: &ConnectionProfile,
        secret: &RuntimeSecret,
    ) -> Result<Box<dyn DbSession>, DbError> {
        let session = MssqlSession::connect(profile, secret)?;
        Ok(Box::new(session))
    }
}
