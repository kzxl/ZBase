# ZBase Architecture Specification

`ZBase` is a fast, lightweight, multi-database desktop workbench and CLI toolkit written in pure Rust. It prioritizes **SQL Server (MSSQL)** productivity—visual Stored Procedure execution, sub-20ms full-text object search, dependency graphs, and Git-backed drift detection—while bundling native pure-Rust drivers for **PostgreSQL**, **MySQL/MariaDB**, and **SQLite**, and keeping the extension seam ready for Phase 2 `ZEXT v1` plugins.

---

## 1. Crate Dependency DAG

```text
Layer 3 (Frontends)    :      zbase-app (ZeroUI MVU)              zbase-cli (Headless)
                                    \                                  /
Layer 2 (Drivers)      :   zbase-mssql   zbase-postgres   zbase-mysql   zbase-sqlite
                                    \          |              |           /
Layer 1 (Services)     :       zbase-plan    zbase-catalog    zbase-git
                                         \          |          /
Layer 0 (Pure Core)    :            zbase-core  <---  zbase-dialect
```

- **Strict Unidirectional Boundaries**:
  - `zbase-app/src/ui/` (including `ui/v3/` and `ui/result_grid/`) only reads `&ZBaseApp` and `&UiContext`; it never touches drivers, SQLite, or filesystem APIs.
  - `zbase-app/src/engine/` bridges `zbase-core`, `zbase-catalog`, `zbase-git`, `zbase-plan`, and all four driver crates (`zbase-mssql`, `zbase-postgres`, `zbase-mysql`, `zbase-sqlite`).
  - `zbase-dialect` has zero network or I/O dependencies so lexer, highlighter, formatter, autocomplete, editor text ops, variable substitution, and batch splitter run standalone.

---

## 2. Inherited `ZeroRust` Invariants (`A1`–`A6`)

`zbase-app` adheres to `ZeroRust`'s Desktop App Architecture (`A1`–`A6`):

1. **`A1` — Unidirectional Data Flow & Bijective `AppCommand`**: Every click, tab switch, tree selection, drawer toggle, and hotkey resolves to a single `enum AppCommand` with bijective `to_id() -> ActionId` and `from_id(ActionId) -> Option<Self>`, verified by unit tests.
2. **`A2` — 4-Layer MVU Modules (`zbase-app/src/`)**:
   - `platform/`: Config serialization and 8-language UI strings (`i18n`, `i18n_ext`, `i18n_v3*`).
   - `engine/`: Active `DbSession`, `CatalogIndex` (FTS5), `zbase-git` drift helper, and async worker dispatch bridge (`worker.rs`, `plan_worker.rs`, `diff_worker.rs`).
   - `app/`: Algebraic state ADTs, `AppCommand` (segmented across `app/command/`), pure `keybindings`, and modular feature slices (`app/v3/` for profiler, result diff, ER diagram, codegen, safety guard, SQL variables, and benchmark).
   - `ui/`: Pure declarative views (`&ZBaseApp`, `&UiContext`) -> `Element` (`ui/result_grid/`, `ui/v3/`).
3. **`A3` — Algebraic State Machines**: Mutually exclusive modes use enums (`SessionState`, `RightDrawer`, `ActiveOverlay`)—never overlapping booleans.
4. **`A4` — Non-Blocking UI & Dual-Channel Streaming**:
   - **Coalescing (`send_latest` / drop-oldest)**: Used for interactive FTS5 Quick Search, autocomplete, and diff previews so stale keystroke work is discarded via `GenerationGate`.
   - **Lossless Batched Streaming**: Used for query result chunks and `PRINT`/error messages. Workers append typed chunks into a columnar `ResultSet` buffer and wake the UI via `UiWaker` without dropping rows.
5. **`A5` — Zero-Panic Production Code & `< 450 LOC/file`**: Every crate root enables `#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::todo, clippy::unimplemented))]`. Every `.rs` file stays strictly `< 450 LOC`.
6. **`A6` — Binary Packaging & Headless Default**: `default-members` excludes `zbase-app` for fast headless CI. Release builds use `opt-level = "s"`, Fat LTO, `panic = "abort"`, `strip = true`, with `opt-level = 3` on `zbase-core`, `zbase-dialect`, and `similar`.

---

## 3. Multi-Driver Core, Capability Traits & Pure Analytics (`zbase-core`)

Instead of flattening all databases to a lowest-common-denominator interface, `zbase-core` defines:

- **Mandatory Core (`DbDriver`, `DbSession`)**: Connection metadata, batch query execution returning columnar `ResultSet` + ordered `QueryMessage`s, hierarchical `CatalogNode` browsing, table & Foreign Key (`TableForeignKeyInfo`) introspection across all four drivers, query cancellation handles, and `EnvGuard` (`check_sql` + `analyze_sql` with impact preview SQL). `zbase-mssql` uses Microsoft's official `mssql-rs` / `mssql-tds` transport (SQL Auth, Windows SSPI/GSSAPI, TLS/Schannel, SQL Browser); PostgreSQL, MySQL, and SQLite run pure-Rust native transports.
- **Optional Capability Extensions (`ProgrammableExt`, `MonitorExt`)**: Exposes `ProgrammableObject` definitions (`Procedure`, `View`, `Function`, `Trigger`), `ParameterDef` metadata (`IN`/`OUT`/`INOUT`), `ObjectDependency` edges (`Uses` / `Used By`), `CREATE OR ALTER` script synthesis, live session/storage monitoring, and remote session termination.
- **Pure-Rust Analytics, Diff, Codegen & I/O Modules**: `profiler` (column distributions & grid quick stats), `er_diagram` (graph layout, Mermaid ERD export, FK row jump SQL), `result_diff` (baseline row/cell diffing), `schema_diff` (cross-env table/programmable diff & migration synthesis), `codegen` (`C#`, `Rust`, `TypeScript`, `JSON Schema`), `grid_edit` (staged PK-guarded DML), `import_data` (CSV/JSON), `export`/`export_extra`/`export_xlsx`, and encrypted `vault` storage.

---

## 4. Visual SP Management, Execution Plans, FTS5 Catalog & Git Sync

- **Execution Plan Analyzer (`zbase-plan`)**: Parses MSSQL Showplan XML, PostgreSQL/MySQL `EXPLAIN` JSON, and SQLite `EXPLAIN QUERY PLAN` into a unified operator tree with exclusive timing/cost/reads metrics, scan/row-mismatch diagnostics, and missing-index DDL hints.
- **Local FTS5 Index (`zbase-catalog`)**: Syncs database modules, dependencies, query history, and reusable SQL snippets into bundled SQLite `FTS5` tables for sub-20ms full-body search without querying production servers on every keystroke.
- **Visual SP Runner (`zbase-mssql`)**: Builds typed `EXEC` scripts from `sys.parameters` with optional `DryRun` mode (`BEGIN TRAN; ... ROLLBACK TRAN;`) to test write procedures safely.
- **2-Way DB ⇄ Git Sync (`zbase-git`)**:
  - Maps programmable objects and table DDL snapshots deterministically under the configured Git workspace directory with path traversal protection.
  - Normalizes line endings, `SET ANSI_NULLS`/`SET QUOTED_IDENTIFIER` headers, and `CREATE`/`ALTER` verbs via `zbase-dialect::canonicalize_sql` before SHA-256 comparison (`DriftKind`: `InSync`, `ModifiedOnDb`, `NewOnDb`, `DeletedOnDb`), and supports direct DB-to-Git pull sync and script deployment.

---

## 5. Phase 2 `ZEXT v1` Plugin Roadmap

With MSSQL, PostgreSQL, MySQL/MariaDB, and SQLite built in as pure-Rust workspace drivers, heavy or C-ABI-bound database adapters (such as Oracle `ODPI-C`, ODBC, or MongoDB) will be packaged as lazy-loaded `ZEXT v1` extensions (`extensions/zext.db.<name>/manifest.json` + `bin/<os>-<arch>/`) via `zero-ext-abi`, keeping the core `zbase` binary compact with zero DLLs loaded at startup.
