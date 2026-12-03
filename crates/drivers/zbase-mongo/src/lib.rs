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
pub mod exec;
pub mod monitor;
pub mod options;
pub mod parser;
mod parser_lex;
pub mod relax;
mod schema;
pub mod session;

pub use options::build_mongo_client_options;
pub use parser::{parse_mongo_script, MongoCommand};
pub use session::{MongoSession, DEFAULT_MAX_ROWS};
use zbase_core::{ConnectionProfile, DbDriver, DbError, DbKind, DbSession, RuntimeSecret};

pub struct MongoDriver;

impl DbDriver for MongoDriver {
    fn kind(&self) -> DbKind {
        DbKind::Mongo
    }

    fn connect_with_secret(
        &self,
        profile: &ConnectionProfile,
        secret: &RuntimeSecret,
    ) -> Result<Box<dyn DbSession>, DbError> {
        let session = MongoSession::connect(profile, secret)?;
        Ok(Box::new(session))
    }
}
