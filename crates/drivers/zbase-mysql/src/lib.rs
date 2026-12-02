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
pub mod monitor;
mod programmable;
mod schema;
pub mod session;

pub use session::{build_mysql_opts, MysqlSession, DEFAULT_MAX_ROWS};
use zbase_core::{ConnectionProfile, DbDriver, DbError, DbKind, DbSession, RuntimeSecret};

pub struct MysqlDriver;

impl DbDriver for MysqlDriver {
    fn kind(&self) -> DbKind {
        DbKind::Mysql
    }

    fn connect_with_secret(
        &self,
        profile: &ConnectionProfile,
        secret: &RuntimeSecret,
    ) -> Result<Box<dyn DbSession>, DbError> {
        let session = MysqlSession::connect(profile, secret)?;
        Ok(Box::new(session))
    }
}
