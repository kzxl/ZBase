# ZBase

High-performance, pure-Rust multi-database management workbench prioritizing **Microsoft SQL Server (MSSQL)** workflows, visual Stored Procedure management, full-text local catalog indexing, and Git-backed object drift tracking — built on `ZeroRust` (`zero-ui`, `zero-concurrency`).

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
