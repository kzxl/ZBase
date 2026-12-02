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
pub mod ddl;
pub mod driver;
pub mod error;
pub mod export;
pub mod export_extra;
pub mod export_xlsx;
pub mod grid_edit;
mod guard;
pub mod import_data;
pub mod monitor;
pub mod schema_diff;
pub mod value;
pub mod vault;
mod vault_crypto;

pub use catalog::{
    CatalogNode, CatalogNodeKind, DbKind, EnvTier, ObjectDependency, ParameterDef,
    ParameterDirection, ProgrammableKind, ProgrammableObject, TableColumnInfo, TableIndexInfo,
    TableSchemaInfo,
};
pub use driver::{
    load_profiles, save_profiles, AuthMode, ConnectionProfile, DbDriver, DbSession, EnvGuard,
    ProgrammableExt, RuntimeSecret,
};
pub use error::DbError;
pub use export::{export_csv, export_csv_file, export_json, export_json_file};
pub use export_extra::{
    export_markdown, export_markdown_file, export_sql_insert, export_sql_insert_file,
};
pub use export_xlsx::{export_xlsx, export_xlsx_file};
pub use grid_edit::{
    build_staged_dml_sql, format_tsv_rows, project_result_set, StagedCellEdit, StagedRowDelete,
};
pub use import_data::{
    import_csv_to_insert_sql, import_file_to_insert_sql, import_json_to_insert_sql,
};
pub use monitor::{
    ActiveSessionInfo, DbaMonitorSnapshot, QueryCancelHandle, TableStorageInfo,
};
pub use schema_diff::{
    diff_schemas, ColumnDiffEntry, DiffChangeKind, ProgrammableDiffEntry, SchemaDiffReport,
    TableDiffEntry,
};
pub use value::{
    ColumnData, ColumnSchema, ColumnType, MessageSeverity, QueryMessage, QueryOutput, ResultSet,
};
pub use vault::FileSecretVault;
