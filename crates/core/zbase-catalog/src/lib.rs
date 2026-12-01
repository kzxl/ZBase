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

pub mod history;
pub mod store;

pub use history::{HistoryEntry, HistoryStore};
pub use store::{CatalogIndex, SearchHit};
