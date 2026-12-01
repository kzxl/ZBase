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

pub mod canonical;
pub mod splitter;

pub use canonical::canonicalize_sql;
pub use splitter::{split_batches, SqlDialectKind};
