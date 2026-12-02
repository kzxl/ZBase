use thiserror::Error;

/// Unified error type across all ZBase core services and database drivers.
#[derive(Debug, Error)]
pub enum DbError {
    #[error("connection failed: {0}")]
    Connection(String),

    #[error("query execution failed: {0}")]
    Query(String),

    #[error("blocked by environment safety guard: {0}")]
    GuardBlocked(String),

    #[error("query cancelled")]
    Cancelled,

    #[error("query timed out after {0}s")]
    Timeout(u64),

    #[error("unsupported operation: {0}")]
    Unsupported(String),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("invalid argument: {0}")]
    InvalidArgument(String),
}
