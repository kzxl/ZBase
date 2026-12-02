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

pub mod autocomplete;
pub mod canonical;
pub mod formatter;
pub mod highlight;
mod lexer;
pub mod splitter;

pub use autocomplete::{
    active_token_start, suggest_completions, CompletionCatalog, CompletionItem, CompletionKind,
};
pub use canonical::canonicalize_sql;
pub use formatter::{format_sql, FormatOptions};
pub use highlight::{highlight_sql_lines, HighlightSpan, SqlHighlightKind};
pub use splitter::{split_batches, SqlDialectKind};
