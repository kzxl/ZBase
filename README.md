# ZBase

High-performance, pure-Rust multi-database management workbench prioritizing **Microsoft SQL Server (MSSQL)** workflows, visual Stored Procedure management, full-text local catalog indexing, and Git-backed object drift tracking — built on `ZeroRust` (`zero-ui`, `zero-concurrency`).

## Highlights

- **GPU-Accelerated Workbench (`zero-ui` / `wgpu`)**: Multi-tab SQL/T-SQL editor, closable tabs with workspace persistence, sortable/filterable columnar Result Grid, CSV & streaming JSON export, and Obsidian Dark / Clean Light themes.
- **Execution Plan & DBA Diagnostics (`Ctrl+L` / `Ctrl+M`)**: Built-in `zbase-plan` Showplan XML (MSSQL) and `EXPLAIN QUERY PLAN` (SQLite) analyzer with operator cost heatbars, timing/reads metrics, and automated index/scan diagnostics.
- **Visual Stored Procedure Runner & Dependency Graph**: Interactive parameter harness with `BEGIN TRAN ... ROLLBACK` dry-run mode alongside outbound/inbound object dependency tracking.
- **FTS5 Quick Search (`Ctrl+P`) & Git Schema Drift**: Instant SQLite FTS5 catalog search across Stored Procedures and Views, plus unified DB-to-Git diff tracking.
- **Table/View Schema Inspector & Security**: Column types, PK/NULL badges, index inspection, one-click `Generate SELECT` / `Copy Columns`, Query History (`Ctrl+H`), and an encrypted local credential vault.

## Screenshots

### SQL Workbench, Result Grid & Visual SP Runner (Obsidian Dark)
![ZBase Workbench and Visual SP Runner](docs/screenshots/01-workbench-dark.png)

### Execution Plan Analyzer & Object Dependency Graph
![ZBase Execution Plan and Dependency Graph](docs/screenshots/02-execution-plan.png)

### FTS5 Quick Search (`Ctrl+P`) & Git Schema Drift Diff
![ZBase FTS5 Quick Search and Git Drift](docs/screenshots/03-quick-search-git-diff.png)

### Table Schema Inspector & Result Grid (Clean Light)
![ZBase Table Schema Inspector in Clean Light Theme](docs/screenshots/04-light-theme-schema.png)

## Quick Start

```bash
# Run all headless core, dialect, catalog, git, driver, and CLI tests
cargo test

# Run desktop MVU & smoke-test suite
cargo test -p zbase-app
cargo run -p zbase-app -- --smoke-test

# Run CLI demos (FTS5 SP search + Git drift detection)
cargo run -p zbase-cli -- sp-search --demo
cargo run -p zbase-cli -- git-drift --demo
```

## Local Co-Development with `ZeroRust`

`Cargo.toml` pins `ZeroRust` crates by exact Git commit `rev` so CI and standalone clones build reproducibly without sibling directories. For live local editing against `../../ZeroRust`:

```powershell
Copy-Item .cargo/config.local.toml.example .cargo/config.toml
```

`.cargo/config.toml` is gitignored and must never be committed.

## Architecture

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## License

Licensed under the [MIT License](LICENSE).
