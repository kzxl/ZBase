# ZBase

High-performance, pure-Rust multi-database management workbench prioritizing **Microsoft SQL Server (MSSQL)** workflows alongside built-in **PostgreSQL**, **MySQL/MariaDB**, and **SQLite** drivers, visual Stored Procedure management, interactive ER diagrams, data profiling, FTS5 local catalog indexing, and two-way Git schema sync — built on `ZeroRust` (`zero-ui`, `zero-concurrency`).

## Highlights

- **4 Built-in Pure-Rust Drivers**: Native **MSSQL** (SQL Auth, Windows SSPI, TLS, SQL Browser), **PostgreSQL**, **MySQL/MariaDB**, and **SQLite** with per-tab database binding, runtime cancellation/timeouts, and an encrypted local credential vault.
- **GPU-Accelerated SQL Workbench (`zero-ui` / `wgpu`)**: Multi-tab SQL/T-SQL editor with syntax highlighting & line-number gutter, formatter (`Alt+Shift+F`), context autocomplete (`Ctrl+Space`), Find/Replace (`Ctrl+F` / `Ctrl+Shift+H`), line comments (`Ctrl+/`), Command Palette (`Ctrl+Shift+P`), Snippets (`Ctrl+Shift+S`), custom `.sql` Open/Save (`Ctrl+O`), 4-zone right-click context menus, JSON/XML Cell Inspector, and 8-language localization (`En`, `Vi`, `Ja`, `Zh`, `Ko`, `Fr`, `De`, `Es`) in Obsidian Dark / Clean Light themes.
- **Data Analytics, GPU Charts & Result Diff**: Instant **Column Profiler** with KPI cards, distribution histograms, and donut charts (`z_donut_chart`), live **Grid Quick Aggregates** (`Sum` / `Avg` / `Min` / `Max` / `Nulls`), and **Result Set Diff** (`Pin Baseline` / `Diff` highlighting added, modified, and removed rows).
- **Interactive GPU ER Diagram & FK Jump**: Cross-driver Foreign Key inspection, interactive GPU canvas ER graph with PK/FK cards and Mermaid ERD export, plus 1-click **`Go to Referenced Row (FK)`** navigation from any grid cell.
- **Safety Guard, SQL Variables & Latency Benchmark**: Smart SQL Safety Guard (`DROP` / `TRUNCATE` / missing-`WHERE` confirmation modal with **Estimate Affected Rows**), 1-click Titlebar **`RO Lock`** read-only toggle, live **SQL Variables Bar** (`@var`, `:var`, `{{var}}`), and `5x` / `10x` **Query Benchmark** rendered with a GPU latency sparkline (`z_sparkline_auto`) and `Min` / `P50` / `P95` / `Max` KPIs.
- **Schema Diff, Codegen, Import/Export & Git Sync**: Multi-language **Data Model Code Generator** (`C#`, `Rust`, `TypeScript`, `JSON Schema`), Cross-environment Schema Diff & migration scripts, Staged Grid Edits (transactional dry-run DML), CSV/JSON Import, 5-format Export (`CSV`, `JSON`, `Markdown`, `SQL INSERT`, `.xlsx`), multi-engine Execution Plan Analyzer (`Ctrl+L` / `Ctrl+M`), DBA Monitor with 2-step Session Kill, FTS5 Quick Search (`Ctrl+P`), and 2-way DB ⇄ Git sync.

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
# Run full workspace test suite & strict lint checks
cargo test --workspace
cargo clippy --workspace --no-deps --all-targets -- -D warnings

# Run desktop smoke-test (headless GPU UI layout verification)
cargo run -p zbase-app -- --smoke-test

# Run CLI demos (FTS5 SP search, Git drift, plan, export, monitor)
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
