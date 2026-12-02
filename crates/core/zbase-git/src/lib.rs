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

pub mod deploy;
pub mod sync;

pub use deploy::{
    build_deploy_from_git, compute_table_ddl_drift, table_ddl_rel_path, write_table_ddl_snapshots,
};
pub use sync::{
    canonical_sha256, compute_drift, object_rel_path, pull_objects_to_dir, unified_diff,
    DriftEntry, DriftKind,
};
