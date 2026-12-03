---
slug: "crates/apps"
title: "crates/apps"
kind: "module"
updated_by: "agent"
fingerprint: "d776542f16f7"
stale: false
---

# crates/apps

> Status: `FRESH` · Author: `agent`

## Summary (L0)
Desktop zero-ui MVU workbench (zbase-app) with concurrent per-tab QueryPool, Manual TX, TLS/SSH UI, cached editor IDE & rfd dialogs, 10M-row grid/import/export, Mongo DocTree, AI assistant, table data diff, and zbase-cli.

## Architecture Diagram
```mermaid
flowchart LR
  subgraph m_sg_crates["crates"]
    m_crates_apps["crates/apps (52f)"]
    m_crates_core["crates/core (1f)"]
    m_crates_drivers["crates/drivers (1f)"]
  end
  m_crates_apps -->|279| m_crates_core
  m_crates_apps -->|38| m_crates_drivers
  m_crates_core -->|6| m_crates_apps
  m_crates_drivers -->|2| m_crates_apps
  classDef hub stroke-width:2px,stroke-dasharray:4 2;
  class m_crates_apps hub;
```

## Details (L1)
# crates/apps

Houses both user-facing binaries: the GPU-accelerated desktop workbench (`zbase-app`) and the headless CLI (`zbase-cli`).

## Layering (`zbase-app`)
Enforces strict 4-layer MVU isolation (`platform/` -> `engine/` -> `app/` -> `ui/`):
- **`platform/`**: Config serialization (`config.rs`, including AI endpoint/model metadata), OS-native file/folder pickers via `rfd` (`file_dialog.rs`, gated off in tests & `--smoke-test`), and 8-language UI strings (`i18n*`).
- **`engine/`**: `WorkbenchEngine`, single control worker (`worker.rs`), per-tab concurrent worker pool (`query_pool.rs`, `query_pool_lane.rs`), streaming/virtual compute bridge (`virtual_worker.rs`), `plan_worker.rs`, and `diff_worker.rs` (with `open_session` SSH tunnel + TLS setup).
- **`app/`**: Algebraic state (`SessionState`, `RightDrawer`, `ActiveOverlay`, `TxState`, `QueryTabState`), segmented bijective `AppCommand` (`app/command/*`), pure `keybindings.rs`, V3 analytics/ERD/safety/codegen/vars slices (`app/v3/`), and V4 features (`app/v4/`: SSL/SSH connect, virtual export/profiler/import, Manual TX mode, 128-deep `EditorHistory`, FNV-1a `EditorHighlightCache`, `GridColumnPrefs` pin/hide & copy formats, Mongo `DocTree`, BYOK/Ollama `AiAssistantState`, and `DataDiffModalState`).
- **`ui/`**: Declarative `zero-ui` views (`workspace.rs`, `workspace_bars.rs`, `sql_editor.rs`, `result_grid/`, `v3/`, `v4/` incl. `doc_tree_view.rs`, `ai_drawer.rs`, `data_diff_modal.rs`, `activity_rail.rs`, `statusbar.rs`).

## `zbase-cli`
Scriptable CLI entrypoint supporting MSSQL, PostgreSQL, MySQL, SQLite, MongoDB, FTS5 SP search, and Git drift checks.

## Citations
| Symbol | Kind | Location |
| :--- | :--- | :--- |
| `Strings` | type | `crates/apps/zbase-app/src/platform/i18n.rs:4` |
| `Language` | type | `crates/apps/zbase-app/src/platform/config.rs:6` |
| `PasswordState` | type | `crates/apps/zbase-app/src/app/connect_state.rs:9` |
| `SessionState` | type | `crates/apps/zbase-app/src/app/state.rs:9` |
| `PendingVaultOp` | type | `crates/apps/zbase-app/src/app/vault_ops.rs:9` |
| `DrawerKind` | type | `crates/apps/zbase-app/src/app/command/mod.rs:11` |
| `SpParamInput` | type | `crates/apps/zbase-app/src/app/drawer_state.rs:11` |
| `WorkerRequest` | type | `crates/apps/zbase-app/src/engine/worker.rs:14` |
| `ConnectEnvFilter` | type | `crates/apps/zbase-app/src/app/connect_state.rs:17` |
| `RightDrawer` | type | `crates/apps/zbase-app/src/app/state.rs:17` |
| `DrawerCache` | type | `crates/apps/zbase-app/src/app/drawer_state.rs:18` |
| `ConnectField` | type | `crates/apps/zbase-app/src/app/command/mod.rs:19` |
