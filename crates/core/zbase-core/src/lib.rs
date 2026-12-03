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

pub mod ai_assistant;
pub mod bulk_import;
pub mod catalog;
pub mod codegen;
pub mod column;
pub mod data_diff;
pub mod ddl;
pub mod driver;
mod driver_uri;
pub mod er_diagram;
pub mod er_export;
pub mod error;
pub mod export;
pub mod export_extra;
pub mod export_xlsx;
pub mod grid_edit;
mod guard;
pub mod import_data;
mod mongo_guard;
pub mod monitor;
pub mod profiler;
pub mod result_diff;
pub mod schema_diff;
pub mod ssh_tunnel;
pub mod value;
pub mod vault;
mod vault_crypto;
pub mod virtual_export;
mod virtual_export_fmt;
pub mod virtual_profiler;
pub mod virtual_store;

pub use ai_assistant::{
    build_ai_prompts, build_schema_context, extract_sql_from_markdown, send_ai_prompt, AiConfig,
    AiProviderKind, AiTaskKind,
};
pub use bulk_import::{
    detect_import_format, preview_import_file, stream_import_batches, ColumnMapping, ImportFormat,
    ImportPreview,
};
pub use catalog::{
    CatalogNode, CatalogNodeKind, DbKind, EnvTier, ObjectDependency, ParameterDef,
    ParameterDirection, ProgrammableKind, ProgrammableObject, TableColumnInfo,
    TableForeignKeyInfo, TableIndexInfo, TableSchemaInfo,
};
pub use codegen::{generate_model_from_result_set, generate_model_from_table, ModelLang};
pub use column::{BoolColumn, BytesColumn, Float64Column, Int64Column, NullBitmap, TextColumn};
pub use data_diff::{
    compute_table_data_diff, generate_data_sync_sql, DataDiffCellDelta, DataDiffReport,
    DataDiffRow, DataDiffStatus,
};
pub use driver::{
    load_profiles, save_profiles, AuthMode, ConnectionProfile, DbDriver, DbSession, EnvGuard,
    ProgrammableExt, RuntimeSecret,
};
pub use er_diagram::{
    build_er_diagram, build_er_diagram_with_options, build_fk_jump_sql, export_mermaid_erd,
    is_system_table, route_er_edges, ErDiagramModel, ErDiagramOptions, ErEdge, ErLayoutMode,
    ErTableNode, PortSide, RoutedErEdge, ER_CARD_WIDTH, ER_HEADER_HEIGHT, ER_ROW_HEIGHT,
};
pub use er_export::{
    crows_foot_geometry, er_content_bounds, er_palette, export_erd_pdf, export_erd_pdf_file,
    export_erd_svg, export_erd_svg_file, CrowsFootGeometry, ErExportTheme, ErPalette, LineSeg,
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
pub use guard::{SqlRiskLevel, SqlSafetyReport};
pub use import_data::{
    import_csv_to_insert_sql, import_file_to_insert_sql, import_json_to_insert_sql,
};
pub use monitor::{
    ActiveSessionInfo, DbaMonitorSnapshot, QueryCancelHandle, TableStorageInfo,
};
pub use profiler::{
    compute_quick_column_stats, profile_column, ColumnProfile, GridQuickStats, NumericStats,
};
pub use result_diff::{diff_result_sets, DiffRowEntry, DiffRowKind, ResultDiffReport};
pub use schema_diff::{
    diff_schemas, ColumnDiffEntry, DiffChangeKind, ProgrammableDiffEntry, SchemaDiffReport,
    TableDiffEntry,
};
pub use ssh_tunnel::{
    rewrite_profile_for_tunnel, SshAuthKind, SshTunnelConfig, SshTunnelGuard, SslMode,
    TunneledSession,
};
pub use value::{
    contains_ascii_ci, ColumnData, ColumnSchema, ColumnType, MessageSeverity, QueryMessage,
    QueryOutput, ResultSet,
};
pub use vault::FileSecretVault;
pub use virtual_export::{export_virtual_source, VirtualExportFormat, MAX_XLSX_DATA_ROWS};
pub use virtual_profiler::profile_virtual_column;
pub use virtual_store::{
    build_count_sql, build_paged_select_sql, CellDisplay, RemotePagedStore, RemoteTableSpec,
    SpilledColumnStore, VirtualGridSource, DEFAULT_CHUNK_MAX_BYTES, DEFAULT_CHUNK_ROWS,
    DEFAULT_FIRST_STREAM_CHUNK, DEFAULT_LRU_CACHE_BYTES, DEFAULT_LRU_CHUNKS,
    DEFAULT_REMOTE_CACHE_BYTES, DEFAULT_REMOTE_LRU_PAGES, DEFAULT_REMOTE_PAGE_SIZE,
    MAX_SPILLED_FILTER_MATCHES, MAX_SPILLED_SORT_ROWS, SPILL_THRESHOLD_ROWS,
};
