# ZBase Architecture Specification

`ZBase` is a fast, lightweight, multi-database desktop workbench and CLI toolkit written in pure Rust. It prioritizes **SQL Server (MSSQL)** productivity—visual Stored Procedure execution, sub-20ms full-text object search, dependency graphs, and Git-backed drift detection—while bundling native drivers for **PostgreSQL**, **MySQL/MariaDB**, **SQLite**, and **MongoDB**, and keeping the extension seam ready for Phase 2 `ZEXT v1` plugins.

---

## 1. Crate Dependency DAG

```text
Layer 3 (Frontends)    :       zbase-app (ZeroUI MVU)                 zbase-cli (Headless)
                                      \                                    /
Layer 2 (Drivers)      : zbase-mssql  zbase-postgres  zbase-mysql  zbase-sqlite  zbase-mongo
                                  \         |              |            |          /
Layer 1 (Services)     :       zbase-plan          zbase-catalog           zbase-git
                                         \               |               /
Layer 0 (Pure Core)    :               zbase-core  <---  zbase-dialect
```

- **Strict Unidirectional Boundaries**:
  - `zbase-app/src/ui/` (including `ui/v3/`, `ui/v4/`, and `ui/result_grid/`) only reads `&ZBaseApp` and `&UiContext`; it never touches drivers, SQLite, or filesystem APIs.
  - `zbase-app/src/engine/` bridges `zbase-core`, `zbase-catalog`, `zbase-git`, `zbase-plan`, and all five driver crates (`zbase-mssql`, `zbase-postgres`, `zbase-mysql`, `zbase-sqlite`, `zbase-mongo`).
  - `zbase-dialect` has zero network or I/O dependencies so lexer, cached syntax highlighter, formatter, autocomplete, editor text ops, variable substitution, and cursor-aware batch splitter run standalone.

---

## 2. Inherited `ZeroRust` Invariants (`A1`–`A6`)

`zbase-app` adheres to `ZeroRust`'s Desktop App Architecture (`A1`–`A6`):

1. **`A1` — Unidirectional Data Flow & Bijective `AppCommand`**: Every click, tab switch, tree selection, drawer toggle, and hotkey resolves to a single `enum AppCommand` segmented across `app/command/{tags,tags_ext,tags_v3,tags_v4,codec,codec_ext,codec_ext2,codec_v3,codec_v4,mod}.rs` with bijective `to_id() -> ActionId` and `from_id(ActionId) -> Option<Self>`, verified by unit tests.
2. **`A2` — 4-Layer MVU Modules (`zbase-app/src/`)**:
   - `platform/`: Config serialization, `rfd` native file pickers (`file_dialog.rs`, gated off in headless smoke-tests/tests), and 8-language UI strings (`i18n`, `i18n_ext`, `i18n_v3*`).
   - `engine/`: Active control session (`worker.rs`), per-tab concurrent execution lanes (`query_pool.rs`, `query_pool_lane.rs`), `CatalogIndex` (FTS5), `zbase-git` drift helper, `virtual_worker.rs`, `plan_worker.rs`, and `diff_worker.rs`.
   - `app/`: Algebraic state ADTs, `AppCommand`, pure `keybindings`, V3 feature slices (`app/v3/`), and V4 extensions (`app/v4/`: TLS/SSH connect, virtual export/profiler/import, per-tab Manual TX, editor undo/redo/highlight cache, grid pin/hide & copy formats, MongoDB DocTree, AI assistant, table data diff/sync).
   - `ui/`: Pure declarative views (`&ZBaseApp`, `&UiContext`) -> `Element` (`ui/result_grid/`, `ui/v3/`, `ui/v4/`).
3. **`A3` — Algebraic State Machines**: Mutually exclusive modes use enums (`SessionState`, `RightDrawer`, `ActiveOverlay`, `TxState`)—never overlapping booleans.
4. **`A4` — Non-Blocking UI & Dual-Channel Streaming**:
   - **Coalescing (`send_latest` / drop-oldest)**: Used for interactive FTS5 Quick Search, autocomplete, and diff previews so stale keystroke work is discarded via `GenerationGate`.
   - **Lossless Batched & Spilled Streaming + Per-Tab Lanes**: Control/metadata ops run on `DbWorkerHandle`, while independent tab queries/plans/transactions run concurrently in per-tab `QueryPool` dedicated threads. Large datasets stream into compressed disk-backed `SpilledColumnStore` or `RemotePagedStore` (`VirtualGridSource`) and wake the UI via `UiWaker`.
5. **`A5` — Zero-Panic Production Code & `< 450 LOC/file`**: Every crate root enables `#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::todo, clippy::unimplemented))]`. Every `.rs` file stays strictly `< 450 LOC`.
6. **`A6` — Binary Packaging & Headless Default**: `default-members` excludes `zbase-app` for fast headless workspace tests (`cargo test`), while full CI also tests `cargo test -p zbase-app`, `cargo clippy --workspace --no-deps --all-targets -- -D warnings`, and `cargo run -p zbase-app -- --smoke-test`. Release builds use `opt-level = "s"`, Fat LTO, `panic = "abort"`, `strip = true`, with `opt-level = 3` on `zbase-core` and `zbase-dialect`.

---

## 3. Multi-Driver Core, Transport Security & Pure Analytics (`zbase-core`)

Instead of flattening all databases to a lowest-common-denominator interface, `zbase-core` defines:

- **Mandatory Core (`DbDriver`, `DbSession`)**: Connection metadata (`SslMode`, `SshTunnelConfig`), TLS (`rustls` + `webpki-roots` for Postgres & MySQL, Schannel for MSSQL), SSH bastion port forwarding (`SshTunnelGuard` / `TunneledSession`), batch query execution returning columnar `ResultSet` + ordered `QueryMessage`s, hierarchical `CatalogNode` browsing, table & Foreign Key (`TableForeignKeyInfo`) introspection, query cancellation handles, and `EnvGuard` (`check_sql` + `analyze_sql`).
- **Optional Capability Extensions (`ProgrammableExt`, `MonitorExt`)**: Exposes `ProgrammableObject` definitions (`Procedure`, `View`, `Function`, `Trigger`), `ParameterDef` metadata, `ObjectDependency` edges, `CREATE OR ALTER` synthesis, live session/storage monitoring, and session termination.
- **Pure-Rust Analytics, Virtual Grid, AI & Diff Modules**: `virtual_store`, `virtual_export` / `virtual_profiler`, `bulk_import`, `profiler`, `er_diagram`, `er_export`, `result_diff`, `schema_diff`, `data_diff` (PK-keyed SHA-256 table data diff + transactional sync SQL), `ai_assistant` (metadata-only Ollama & OpenAI-compatible `rustls` client), `codegen`, `grid_edit`, `import_data`, `export*`, and encrypted `vault`.

---

## 4. Phase 2 `ZEXT v1` Plugin Roadmap

With MSSQL, PostgreSQL, MySQL/MariaDB, SQLite, and MongoDB built in as native workspace drivers, specialized or C-ABI-bound database adapters (such as Oracle `ODPI-C`, ODBC, ClickHouse, or Redis) will be packaged as lazy-loaded `ZEXT v1` extensions (`extensions/zext.db.<name>/manifest.json` + `bin/<os>-<arch>/`) via `zero-ext-abi`, keeping the core `zbase` binary compact with zero external DLLs required at startup.
