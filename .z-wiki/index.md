---
slug: "overview"
title: "ZBase Architecture Overview"
kind: "overview"
updated_by: "agent"
fingerprint: "cca138102c03"
stale: false
---

# ZBase Architecture Overview

## Summary (L0)
ZBase is a pure-Rust multi-DB workbench with a 4-layer MVU desktop/CLI frontend (crates/apps), core analytics/AI/diff/plan crates (crates/core), and 5 native drivers: MSSQL, PostgreSQL, MySQL, SQLite, MongoDB (crates/drivers).

## Architecture Diagram
```mermaid
flowchart TD
    UI["crates/apps :: ui (zero-ui Views & Plan/Grid Renderers)"] --> CMD["crates/apps :: app (ZBaseApp MVU State & AppCommand)"]
    PLT["crates/apps :: platform (Config, 8-Locale i18n, OS/Paths)"] --> CMD
    CMD --> ENG["crates/apps :: engine (WorkbenchEngine & DbWorkerHandle)"]
    CLI["crates/apps :: zbase-cli (Headless CLI)"] --> CORE["crates/core (Traits, Dialect, FTS5 Catalog, Git Drift, Plan Analyzer)"]
    ENG --> CORE
    ENG --> DRV["crates/drivers (MssqlDriver & SqliteDriver)"]
    DRV --> CORE
```

## Modules
| Module | Status | Summary | Link |
| :--- | :---: | :--- | :--- |
| `crates/apps` | FRESH | Desktop zero-ui MVU workbench (zbase-app) with concurrent per-tab QueryPool, Manual TX, TLS/SSH UI, cached editor IDE &  | [Details](./modules/crates--apps.md) |
| `crates/core` | FRESH | Pure-Rust foundation: DbSession, TLS/SSH tunnels, .zcol virtual store/export/profiler, bulk import, AI assistant, table  | [Details](./modules/crates--core.md) |
| `crates/drivers` | FRESH | Five isolated DbDriver/DbSession adapters for MSSQL (mssql-rs), PostgreSQL (tokio-postgres + rustls), MySQL (mysql_async | [Details](./modules/crates--drivers.md) |

## Details (L1)
# ZBase — Architecture Overview

ZBase is a multi-database desktop SQL workbench and CLI suite written in Rust atop `zero-ui` (`wgpu`/`winit`/`taffy`), organized into three workspace tiers (`crates/core`, `crates/drivers`, `crates/apps`) enforcing strict 4-layer MVU separation (`platform/` -> `engine/` -> `app/` -> `ui/`) and zero-panic safety gates.

## Workspace Topology & Responsibilities
- **`crates/core`**: Pure-Rust domain models and headless engines (`zbase-core`, `zbase-dialect`, `zbase-catalog`, `zbase-git`, `zbase-plan`) with zero UI dependencies.
- **`crates/drivers`**: Isolated `DbDriver`/`DbSession` implementations for SQL Server (`zbase-mssql` via `mssql-rs` + Tokio runtime) and SQLite (`zbase-sqlite` via bundled `rusqlite`).
- **`crates/apps`**: Desktop workbench (`zbase-app` binary `zbase` using `zero-ui` + `DedicatedWorker`) and scriptable CLI (`zbase-cli`).

## Non-Negotiable Architectural Invariants
- **Pure Keybindings & Unidirectional MVU (`A1`–`A2`)**: Key handlers never mutate state directly; every interaction routes through bijective `AppCommand` IDs (`to_id` / `from_id`).
- **4-State Lifecycle (`A3`)**: Async queries, plan analysis, and inspector panes expose explicit `Idle` / `Executing` / `Ready` / `Error` states.
- **Non-Blocking DB Worker (`A4`)**: All network/database calls execute inside `DbWorkerHandle` (`DedicatedWorker`) guarded by `GenerationGate` tokens and `UiWaker` notifications.
- **Production Safety & Secret Hygiene**: `EnvGuard` blocks destructive writes on `EnvTier::Prod` and read-only connections; `RuntimeSecret` never serializes into plain profile JSON, while persistent credentials use authenticated encryption (`FileSecretVault`).
- **Zero-Panic & File Size Discipline**: `#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::todo, clippy::unimplemented))]` across crates; every `.rs` source file stays strictly `< 450 LOC`.

## Verification Gates
1. `cargo test` (headless workspace default members including `zbase-core`, `zbase-dialect`, `zbase-catalog`, `zbase-git`, `zbase-plan`, `zbase-mssql`, `zbase-sqlite`, `zbase-cli`)
2. `cargo test -p zbase-app` (GUI logic, vault, grid, connect manager, and execution plan integration tests)
3. `cargo clippy --workspace --no-deps --all-targets -- -D warnings`
4. `cargo run -p zbase-app -- --smoke-test` (headless layout & rendering smoke verification)

