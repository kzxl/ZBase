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

pub mod catalog;
pub mod driver;
pub mod error;
pub mod value;

pub use catalog::{
    CatalogNode, CatalogNodeKind, DbKind, EnvTier, ObjectDependency, ParameterDef,
    ParameterDirection, ProgrammableKind, ProgrammableObject,
};
pub use driver::{
    load_profiles, save_profiles, AuthMode, ConnectionProfile, DbDriver, DbSession, EnvGuard,
    ProgrammableExt, RuntimeSecret,
};
pub use error::DbError;
pub use value::{
    ColumnData, ColumnSchema, ColumnType, MessageSeverity, QueryMessage, QueryOutput, ResultSet,
};
