---
slug: "crates/drivers"
title: "crates/drivers"
kind: "module"
updated_by: "agent"
fingerprint: "5b8e2c495aef"
stale: false
---

# crates/drivers

> Status: `FRESH` · Author: `agent`

## Summary (L0)
Five isolated DbDriver/DbSession adapters for MSSQL (mssql-rs), PostgreSQL (tokio-postgres + rustls), MySQL (mysql_async + rustls), SQLite (rusqlite), and MongoDB (mongodb) with TLS, streaming decode, and plan capture.

## Architecture Diagram
```mermaid
flowchart LR
  subgraph m_sg_crates["crates"]
    m_crates_drivers["crates/drivers (11f)"]
    m_crates_core["crates/core (1f)"]
    m_crates_apps["crates/apps (1f)"]
  end
  m_crates_drivers -->|86| m_crates_core
  m_crates_apps -->|38| m_crates_drivers
  m_crates_core -->|31| m_crates_drivers
  m_crates_drivers -->|2| m_crates_apps
```

## Details (L1)
# crates/drivers

Five isolated native database driver crates implementing `zbase-core::DbDriver` and `zbase-core::DbSession`: **MSSQL** (`zbase-mssql`), **PostgreSQL** (`zbase-postgres`), **MySQL/MariaDB** (`zbase-mysql`), **SQLite** (`zbase-sqlite`), and **MongoDB** (`zbase-mongo`).

## Driver Summary
- **`zbase-mssql`**: `mssql-rs` transport supporting SQL Auth, Windows Integrated SSPI, TLS/Schannel, named instances, `sys.*` metadata, Visual SP runner/parameters, Showplan XML plans, and streaming keyset paging.
- **`zbase-postgres`**: Pure-Rust `tokio-postgres` + `tokio-rustls` (`ring`, `webpki-roots`, optional PEM CA) with `SslMode::Disable/Prefer/Require/VerifyCa/VerifyFull`, OID typed columnar decoding, catalog/FK introspection, and `EXPLAIN (FORMAT JSON)`.
- **`zbase-mysql`**: Pure-Rust `mysql_async` (`minimal-rust` + `rustls-tls`) honoring `SslMode`, streaming result sets, schema/routine catalog queries, and MySQL/MariaDB `EXPLAIN FORMAT=JSON`.
- **`zbase-sqlite`**: Bundled `rusqlite` driver (`DEFAULT_MAX_ROWS = 50_000`) with streaming `VirtualGridSource`, `PRAGMA` table/FK inspection, and `EXPLAIN QUERY PLAN`.
- **`zbase-mongo`**: Native `mongodb` driver executing JS-style shell scripts (`find`, `aggregate`, `countDocuments`, `replaceOne`, `deleteOne`), collection browsing, and BSON-to-ResultSet projection (paired with the DocTree viewer in `zbase-app`).

## Citations
| Symbol | Kind | Location |
| :--- | :--- | :--- |
| `ColumnarResultBuilder` | type | `crates/drivers/zbase-mssql/src/decode.rs:5` |
| `ParamValue` | type | `crates/drivers/zbase-mssql/src/sp_runner.rs:5` |
| `MssqlDriver` | type | `crates/drivers/zbase-mssql/src/lib.rs:27` |
| `SqliteDriver` | type | `crates/drivers/zbase-sqlite/src/lib.rs:29` |
| `OwnedCell` | type | `crates/drivers/zbase-sqlite/src/decode.rs:50` |
| `SqliteSession` | type | `crates/drivers/zbase-sqlite/src/lib.rs:50` |
| `MssqlSession` | type | `crates/drivers/zbase-mssql/src/session.rs:66` |
| `escape_tsql_literal` | func | `crates/drivers/zbase-mssql/src/schema.rs:4` |
| `inspect_sqlite_table` | func | `crates/drivers/zbase-sqlite/src/schema.rs:4` |
| `collect_result_set` | func | `crates/drivers/zbase-sqlite/src/decode.rs:6` |
| `build_table_columns_sql` | func | `crates/drivers/zbase-mssql/src/schema.rs:8` |
| `run_explain_plan` | func | `crates/drivers/zbase-mssql/src/plan.rs:10` |
