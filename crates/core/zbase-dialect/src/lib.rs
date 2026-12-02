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
pub mod formatter;
mod lexer;
pub mod splitter;

pub use canonical::canonicalize_sql;
pub use formatter::{format_sql, FormatOptions};
pub use splitter::{split_batches, SqlDialectKind};
