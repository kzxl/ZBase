# Changelog

All notable changes to **ZBase** are documented in this file.

## [0.1.0] - 2026-12-03

First public release of **ZBase**, a pure-Rust multi-database desktop workbench and CLI built on `ZeroUI-rs` and `ZeroCore-rs`.

### Added
- **5 Built-in Database Drivers**:
  - **Microsoft SQL Server (`zbase-mssql`)**: SQL Auth, Windows SSPI, TLS/Schannel, named instances, `sys.*` object introspection, Visual SP runner with parameter typing & `DryRun`, Showplan XML plans, and keyset virtual paging.
  - **PostgreSQL (`zbase-postgres`)**: Pure-Rust `tokio-postgres` + `tokio-rustls` transport (`SslMode::Disable/Prefer/Require/VerifyCa/VerifyFull`, custom CA PEM), OID columnar decoding, FK introspection, and `EXPLAIN (FORMAT JSON)`.
  - **MySQL / MariaDB (`zbase-mysql`)**: Pure-Rust `mysql_async` with `rustls-tls` (`SslMode`), catalog introspection, and `EXPLAIN FORMAT=JSON`.
  - **SQLite (`zbase-sqlite`)**: Bundled `rusqlite` runtime, `PRAGMA` introspection, and `EXPLAIN QUERY PLAN`.
  - **MongoDB (`zbase-mongo`)**: Native `mongodb` driver supporting JS shell-style scripts (`find`, `aggregate`, `countDocuments`, `replaceOne`, `deleteOne`) and collection browsing.
- **Transport Security & Encrypted Vault**:
  - SSH bastion port forwarding (`SshTunnelGuard` / `TunneledSession`) supporting agent, password, and private-key auth with Vault-isolated `ssh:<id>` secrets.
  - ChaCha20 + HMAC-SHA256 encrypted credential vault (`FileSecretVault`).
- **Concurrent Per-Tab Execution & Manual Transactions**:
  - Dedicated `QueryPool` worker lanes per tab so long-running queries do not block other tabs or metadata browsing.
  - Per-tab **Auto-Commit / Manual TX** mode (`Begin`, `Commit`, `Rollback`, `[TX]` tab badges, `OPEN TX` statusbar pill, automatic rollback on tab close).
- **10M+ Row Virtual Grid, Analytics & Streaming Import**:
  - Disk-spilled compressed `.zcol` storage (`SpilledColumnStore`) and `RemotePagedStore` for multi-million-row result sets.
  - Streaming chunked export (`CSV`, `JSON`, `Markdown`, `SQL INSERT`, `.xlsx`) and chunked 1-column **Column Profiler**.
  - Streaming CSV / JSON / JSONL **Bulk Importer** with preview, column mapping, and cancellation.
  - Grid column Pin/Hide & Column Picker, plus `Copy Column as SQL IN (...)`, `Copy Row as JSON`, and `Copy Row as CSV`.
- **MongoDB Document Tree View**:
  - Collapsible color-coded JSON/BSON tree (`Doc Tree`), search filter, Expand/Collapse All, and 1-click **Edit Document** generating `replaceOne(...)` tabs.
- **SQL Editor IDE & Native OS Dialogs**:
  - Cursor-aware statement execution (`Ctrl+Enter`), FNV-1a cached syntax highlighting, 128-deep coalescing Undo/Redo (`Ctrl+Z` / `Ctrl+Y`), horizontal scroll, red error-line gutter, and clickable **Line N** jumps from Messages.
  - Native OS file/folder pickers via `rfd` across script open/save, data import, Git workspace settings, CA PEM, and SSH key fields.
- **BYOK / Ollama AI Assistant & Cross-Env Table Data Diff**:
  - Privacy-first metadata-only **AI SQL & Plan Assistant** supporting local Ollama and OpenAI-compatible HTTPS endpoints (`rustls` + `webpki-roots`), with API keys isolated in the encrypted Vault.
  - **Cross-Env Table Data Diff & Sync** comparing source and target rows by composite Primary Key (SHA-256) and generating transactional sync SQL (`INSERT` / `UPDATE` / `DELETE`).
- **Workbench Productivity & CLI**:
  - GPU ER Diagram with FK jump & SVG/PNG/PDF/Mermaid export, Schema Diff, Codegen (`C#`, `Rust`, `TypeScript`, `JSON Schema`), SQL Safety Guard (`RO Lock`, `EnvGuard`), live SQL Variables Bar, `5x`/`10x` latency benchmarks, FTS5 Quick Search (`Ctrl+P`), 2-way Git schema sync, DBA Monitor, 8 UI languages, and headless `zbase-cli`.
