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
pub mod tls;

pub use session::{build_postgres_config, PostgresSession, DEFAULT_MAX_ROWS};
use zbase_core::{ConnectionProfile, DbDriver, DbError, DbKind, DbSession, RuntimeSecret};

pub struct PostgresDriver;

impl DbDriver for PostgresDriver {
    fn kind(&self) -> DbKind {
        DbKind::Postgres
    }

    fn connect_with_secret(
        &self,
        profile: &ConnectionProfile,
        secret: &RuntimeSecret,
    ) -> Result<Box<dyn DbSession>, DbError> {
        let session = PostgresSession::connect(profile, secret)?;
        Ok(Box::new(session))
    }
}
