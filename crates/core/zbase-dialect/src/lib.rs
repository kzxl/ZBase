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
pub mod editor_ops;
pub mod formatter;
pub mod highlight;
mod lexer;
pub mod mongo_format;
pub mod splitter;
pub mod variables;

pub use autocomplete::{
    active_token_start, suggest_completions, CompletionCatalog, CompletionItem, CompletionKind,
};
pub use canonical::canonicalize_sql;
pub use editor_ops::{
    find_all_occurrences, pretty_format_xml, replace_all_occurrences, toggle_line_comment,
};
pub use formatter::{format_sql, FormatOptions};
pub use highlight::{highlight_sql_lines, HighlightSpan, SqlHighlightKind};
pub use splitter::{extract_statement_at_cursor, split_batches, SqlDialectKind};
pub use variables::{
    compute_benchmark_stats, extract_sql_variables, substitute_sql_variables, BenchmarkStats,
};
