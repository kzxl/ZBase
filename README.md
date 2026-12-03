# ZBase

High-performance, pure-Rust multi-database management workbench prioritizing **Microsoft SQL Server (MSSQL)** workflows alongside built-in **PostgreSQL**, **MySQL/MariaDB**, **SQLite**, and **MongoDB** drivers, visual Stored Procedure management, interactive ER diagrams, virtual 10M+ row grids & analytics, FTS5 local catalog indexing, AI assistance, and two-way Git schema sync — built on `ZeroRust` (`zero-ui`, `zero-concurrency`).

## Highlights

- **5 Built-in Native Drivers**: Native **MSSQL** (SQL Auth, Windows SSPI, TLS, SQL Browser), **PostgreSQL** (`rustls`), **MySQL/MariaDB** (`rustls`), **SQLite**, and **MongoDB** (with collapsible **Document Tree View** & `replaceOne` editor flow), per-tab database binding, runtime cancellation/timeouts, SSH bastion tunnels, and an encrypted ChaCha20-Poly1305/HMAC-SHA256 local credential vault.
- **Concurrent Per-Tab Query Pool & Manual TX Mode**: Isolated worker lanes (`QueryPool`) let independent query tabs execute simultaneously without head-of-line blocking, paired with per-tab **Auto-Commit / Manual TX** mode (`Begin`, `Commit`, `Rollback`, `[TX]` badges, statusbar `OPEN TX`, auto-rollback on tab close).
- **10M-Row Virtual Grid & Streaming Analytics / Bulk Import**: Disk-spilled and remote-paged virtual grids with streaming multi-format export (`CSV`, `JSON`, `Markdown`, `SQL INSERT`, `.xlsx`), chunked 1-column **Column Profiler**, streaming CSV/JSON/JSONL bulk importer with preview & column mapping, and power-user column pin/hide + `Copy as SQL IN (...)` / `JSON` / `CSV`.
- **SQL Editor IDE & GPU Workbench (`zero-ui` / `wgpu`)**: Cached syntax highlighting (FNV-1a), 128-deep coalescing Undo/Redo (`Ctrl+Z` / `Ctrl+Y`), Run Statement at Cursor (`Ctrl+Enter`), horizontal scroll, red error-line gutter & clickable Messages jump, formatter (`Alt+Shift+F`), context autocomplete (`Ctrl+Space`), Find/Replace (`Ctrl+F` / `Ctrl+Shift+H`), Command Palette (`Ctrl+Shift+P`), Snippets (`Ctrl+Shift+S`), OS-native file pickers (`rfd`), and 8-language localization (`En`, `Vi`, `Ja`, `Zh`, `Ko`, `Fr`, `De`, `Es`) in Obsidian Dark / Clean Light themes.
- **BYOK / Ollama AI Assistant & Cross-Env Table Data Diff/Sync**: Privacy-first metadata-only **AI SQL & Plan Assistant** (`Ollama` local or `OpenAI`-compatible HTTPS via `rustls` with Vault-stored keys), **Cross-Env Table Data Diff & Sync** (PK-keyed SHA-256 diff generating transactional sync SQL), Cross-env Schema Diff, interactive GPU ER Diagram with FK Jump, SQL Safety Guard (`RO Lock`, `EnvGuard`), live **SQL Variables Bar**, `5x`/`10x` latency sparkline benchmarks, multi-engine Execution Plan Analyzer (`Ctrl+L`/`Ctrl+M`), DBA Monitor, FTS5 Quick Search (`Ctrl+P`), and 2-way DB ⇄ Git sync.

## Screenshots

### SQL Workbench, Result Grid & Visual SP Runner (Obsidian Dark)
![ZBase Workbench and Visual SP Runner](docs/screenshots/01-workbench-dark.png)

### Execution Plan Analyzer & Object Dependency Graph
![ZBase Execution Plan and Dependency Graph](docs/screenshots/02-execution-plan.png)

### FTS5 Quick Search (`Ctrl+P`) & Git Schema Drift Diff
![ZBase FTS5 Quick Search and Git Drift](docs/screenshots/03-quick-search-git-diff.png)

### Table Schema Inspector & Result Grid (Clean Light)
![ZBase Table Schema Inspector in Clean Light Theme](docs/screenshots/04-light-theme-schema.png)

## Installation & Releases

Download prebuilt binaries for **Windows (`x86_64`)** and **Linux (`x86_64`)** from [GitHub Releases](https://github.com/kzxl/ZBase/releases), or build from source with Rust stable:

```bash
# Build release desktop GUI and CLI binaries
cargo build --release -p zbase-app -p zbase-cli
```

Release history is tracked in [CHANGELOG.md](CHANGELOG.md).

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `F5` | Execute entire tab / selected SQL |
| `Ctrl+Enter` | Execute statement at cursor |
| `Ctrl+Z` / `Ctrl+Y` (`Ctrl+Shift+Z`) | Editor Undo / Redo |
| `Ctrl+Space` | Context-aware SQL autocomplete |
| `Alt+Shift+F` / `Ctrl+/` | Format SQL / Toggle line comment |
| `Ctrl+F` / `Ctrl+Shift+H` | Find / Replace in active tab |
| `Ctrl+L` / `Ctrl+M` | Estimated / Actual Execution Plan |
| `Ctrl+G` | Go to Row in result grid |
| `Ctrl+K` / `Ctrl+Shift+K` | Quick Connect / Full Connect Modal |
| `Ctrl+P` / `Ctrl+Shift+P` | FTS5 Quick Search / Command Palette |
| `Ctrl+T` / `Ctrl+W` | New Query Tab / Close Tab |
| `Ctrl+O` / `Ctrl+S` | Open SQL File / Save Workspace |

## Quick Start

```bash
# Run headless workspace crate tests
cargo test --workspace

# Run full GUI + headless layout smoke-tests (zbase-app is excluded from default-members)
cargo test -p zbase-app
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
