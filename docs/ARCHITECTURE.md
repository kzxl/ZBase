# ZBase Architecture Specification

`ZBase` is a fast, lightweight, multi-database desktop workbench and CLI toolkit written in pure Rust. It prioritizes **SQL Server (MSSQL)** productivity—visual Stored Procedure execution, sub-20ms full-text object search, dependency graphs, and Git-backed drift detection—while keeping the core driver seam clean for PostgreSQL, MySQL/MariaDB, SQLite, and Phase 2 `ZEXT v1` plugins.

---

## 1. Crate Dependency DAG

```text
Layer 3 (Frontends)    :   zbase-app (ZeroUI MVU)        zbase-cli (Headless)
                                   \                          /
Layer 2 (Drivers)      :      zbase-mssql      zbase-sqlite     (+ pg/mysql)
                                   \              |          /
Layer 1 (Services)     :       zbase-catalog    zbase-git    (zbase-vault)
                                         \          |          /
Layer 0 (Pure Core)    :            zbase-core  <---  zbase-dialect
```

- **Strict Unidirectional Boundaries**:
  - `zbase-app/src/ui/` only reads `&ZBaseApp` and `UiContext`; it never touches drivers, SQLite, or filesystem APIs.
  - `zbase-app/src/engine/` bridges `zbase-core`, `zbase-catalog`, `zbase-git`, and driver crates (`zbase-sqlite`, `zbase-mssql`).
  - `zbase-dialect` has zero network or I/O dependencies so lexer/batch-splitter/canonicalizer benchmarks and tests run standalone.

---

## 2. Inherited `ZeroRust` Invariants (`A1`–`A6`)

`zbase-app` adheres to `ZeroRust`'s Desktop App Architecture (`A1`–`A6`):

1. **`A1` — Unidirectional Data Flow & Bijective `AppCommand`**: Every click, tab switch, tree selection, drawer toggle, and hotkey resolves to a single `enum AppCommand` with bijective `to_id() -> ActionId` and `from_id(ActionId) -> Option<Self>`, verified by unit tests.
2. **`A2` — 4-Layer MVU Modules (`zbase-app/src/`)**:
   - `platform/`: Config serialization and localized UI strings (`i18n`).
   - `engine/`: Active `DbSession`, `CatalogIndex` (FTS5), `zbase-git` drift helper, and worker dispatch bridge.
   - `app/`: Algebraic state ADTs, `AppCommand`, pure `keybindings`, and `ZApplication::update`.
   - `ui/`: Pure declarative views (`&ZBaseApp`, `&UiContext`) -> `Element`.
3. **`A3` — Algebraic State Machines**: Mutually exclusive modes use enums (`SessionState`, `RightDrawer`, `ActiveOverlay`)—never overlapping booleans.
4. **`A4` — Non-Blocking UI & Dual-Channel Streaming**:
   - **Coalescing (`send_latest` / drop-oldest)**: Used for interactive FTS5 Quick Search, autocomplete, and diff previews so stale keystroke work is discarded via `GenerationGate`.
   - **Lossless Batched Streaming**: Used for query result chunks and `PRINT`/error messages. Workers append typed chunks into a columnar `ResultSet` buffer and wake the UI via `UiWaker` without dropping rows.
5. **`A5` — Zero-Panic Production Code & `< 450 LOC/file`**: Every crate root enables `#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::todo, clippy::unimplemented))]`. Every `.rs` file stays strictly `< 450 LOC`.
6. **`A6` — Binary Packaging & Headless Default**: `default-members` excludes `zbase-app` for fast headless CI. Release builds use `opt-level = "s"`, Fat LTO, `panic = "abort"`, `strip = true`, with `opt-level = 3` on `zbase-core`, `zbase-dialect`, and `similar`.

---

## 3. MSSQL-First Core & Capability Traits

Instead of flattening all databases to a lowest-common-denominator interface, `zbase-core` defines:

- **Mandatory Core (`DbDriver`, `DbSession`)**: Connection metadata, batch query execution returning columnar `ResultSet` + ordered `QueryMessage`s, hierarchical `CatalogNode` browsing, and `EnvGuard` safety checks. `zbase-mssql` uses Microsoft's official `mssql-rs` / `mssql-tds` transport (supporting SQL Auth, Windows SSPI/GSSAPI, TLS/Schannel, and SQL Browser).
- **Optional Capability Extensions (`ProgrammableExt`)**: Exposes `ProgrammableObject` definitions (`Procedure`, `View`, `Function`, `Trigger`), `ParameterDef` metadata (`IN`/`OUT`/`INOUT`), `ObjectDependency` edges (`Uses` / `Used By`), and idempotent `CREATE OR ALTER` script synthesis.

---

## 4. Visual SP Management, FTS5 Catalog & Git Sync

- **Local FTS5 Index (`zbase-catalog`)**: Syncs `sys.sql_modules` and `sys.sql_expression_dependencies` into a bundled SQLite `FTS5` virtual table (`objects_fts`) and `dependencies` table for sub-20ms full-body code search and impact analysis without querying production servers on every keystroke.
- **Visual SP Runner (`zbase-mssql`)**: Builds typed `EXEC` scripts from `sys.parameters` with optional `DryRun` mode (`BEGIN TRAN; ... ROLLBACK TRAN;`) to test write procedures safely.
- **DB ⇄ Git Sync (`zbase-git`)**:
  - Maps programmable objects deterministically to `databases/<db_alias>/<schema>/<kind_dir>/<name>.sql` with path traversal protection.
  - Normalizes line endings, `SET ANSI_NULLS`/`SET QUOTED_IDENTIFIER` headers, and `CREATE`/`ALTER` verbs via `zbase-dialect::canonicalize_sql` before SHA-256 comparison (`DriftKind`: `InSync`, `ModifiedOnDb`, `NewOnDb`, `DeletedOnDb`).
  - Tables are treated as read-only DDL snapshots for diff/review; schema mutations belong in ordered migrations rather than destructive overwrites.

---

## 5. Phase 2 `ZEXT v1` Plugin Roadmap

Heavy or C-ABI-bound database drivers (such as Oracle `ODPI-C`, ODBC, or optional PostgreSQL/MySQL/MongoDB adapters) will be packaged as lazy-loaded `ZEXT v1` extensions (`extensions/zext.db.<name>/manifest.json` + `bin/<os>-<arch>/`) via `zero-ext-abi`, keeping the core `zbase` binary compact with zero DLLs loaded at startup.
