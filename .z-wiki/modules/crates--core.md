---
slug: "crates/core"
title: "crates/core"
kind: "module"
updated_by: "agent"
fingerprint: "3a05b566c223"
stale: false
---

# crates/core

> Status: `FRESH` · Author: `agent`

## Summary (L0)
Pure-Rust foundation: DbSession, TLS/SSH tunnels, .zcol virtual store/export/profiler, bulk import, AI assistant, table data diff, SQL dialect parser/cursor splitter (zbase-dialect), FTS5 catalog, Git sync, and Plan analyzer.

## Architecture Diagram
```mermaid
flowchart LR
  subgraph m_sg_crates["crates"]
    m_crates_core["crates/core (23f)"]
    m_crates_drivers["crates/drivers (1f)"]
    m_crates_apps["crates/apps (1f)"]
  end
  m_crates_apps -->|279| m_crates_core
  m_crates_drivers -->|86| m_crates_core
  m_crates_core -->|31| m_crates_drivers
  m_crates_core -->|6| m_crates_apps
```

## Details (L1)
# crates/core

Pure-Rust, UI-agnostic core libraries defining database abstractions, TLS/SSH transports, 10M-row spilled virtual stores, AI SQL assistant, PK-keyed data diffing, SQL dialect parsing/splitting, FTS5 metadata indexing, Git drift comparison, and execution plan diagnostics.

## Sub-Crates & Exports
- **`zbase-core`**:
  - `driver.rs` & `ssh_tunnel.rs`: `DbDriver`, `DbSession`, `ProgrammableExt`, `MonitorExt`, `EnvGuard`, `ConnectionProfile` (`SslMode`, `SshTunnelConfig`), `SshTunnelGuard`, `TunneledSession`.
  - `virtual_store.rs`, `virtual_export.rs`, `virtual_profiler.rs`, `bulk_import.rs`: Compressed Zstd `.zcol` chunked storage, `RemotePagedStore`, streaming virtual export (CSV/JSON/Markdown/SQL INSERT/XLSX), chunked column profiling, and streaming CSV/JSON/JSONL bulk import.
  - `ai_assistant.rs` & `data_diff.rs`: Metadata-only Ollama/OpenAI-compatible HTTPS client (`rustls` + `webpki-roots`), and PK-keyed SHA-256 table data diff & transactional sync SQL generator.
  - `vault.rs`, `profiler.rs`, `er_diagram.rs`, `codegen.rs`, `schema_diff.rs`, `result_diff.rs`, `grid_edit.rs`, `export*.rs`.
- **`zbase-dialect`**:
  - `splitter.rs`: Batch splitter (`split_batches`, `extract_statement_at_cursor`, `SqlDialectKind`) honoring `GO`, `;`, and MongoDB `{}` nesting outside strings/comments.
  - `highlight.rs`, `formatter.rs`, `autocomplete.rs`, `canonical.rs`, `variables.rs`, `editor_ops.rs`.
- **`zbase-catalog`**, **`zbase-git`**, **`zbase-plan`**: FTS5 search & query history, 2-way DB ⇄ Git canonical SHA-256 drift detection, and Showplan XML / PG / MySQL / SQLite EQP analyzers.

## Citations
| Symbol | Kind | Location |
| :--- | :--- | :--- |
| `SqlDialectKind` | type | `crates/core/zbase-dialect/src/splitter.rs:2` |
| `DbKind` | type | `crates/core/zbase-core/src/catalog.rs:4` |
| `DbError` | type | `crates/core/zbase-core/src/error.rs:5` |
| `ColumnType` | type | `crates/core/zbase-core/src/value.rs:5` |
| `PlanMode` | type | `crates/core/zbase-plan/src/model.rs:5` |
| `SearchHit` | type | `crates/core/zbase-catalog/src/store.rs:6` |
| `HistoryEntry` | type | `crates/core/zbase-catalog/src/history.rs:10` |
| `DriftKind` | type | `crates/core/zbase-git/src/sync.rs:10` |
| `PlanMetricAxis` | type | `crates/core/zbase-plan/src/model.rs:12` |
| `AuthMode` | type | `crates/core/zbase-core/src/driver.rs:13` |
| `VaultFile` | type | `crates/core/zbase-core/src/vault.rs:13` |
| `CatalogIndex` | type | `crates/core/zbase-catalog/src/store.rs:14` |
