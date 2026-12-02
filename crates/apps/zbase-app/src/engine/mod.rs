pub mod plan_worker;
pub mod worker;

use std::path::Path;
use std::sync::Arc;
use plan_worker::collect_catalog_nodes;
use worker::{test_connection_probe, DbWorkerHandle, WorkerResponse};
use zbase_catalog::{CatalogIndex, HistoryEntry, HistoryStore, SearchHit, SnippetStore, SqlSnippet};
use zbase_core::{
    CatalogNode, ConnectionProfile, DbDriver, DbError, DbSession, DbaMonitorSnapshot,
    ObjectDependency, ParameterDef, ParameterDirection, ProgrammableKind, ProgrammableObject,
    QueryOutput, RuntimeSecret, TableSchemaInfo,
};
use zbase_plan::ExecutionPlanReport;
use zbase_sqlite::SqliteDriver;
use zero_concurrency::GenerationGate;
use zero_ui::UiWaker;

/// Headless workbench service bridge connecting `zbase-app` to drivers, worker thread, FTS5 catalog, and Git diff.
pub struct WorkbenchEngine {
    demo_session: Option<Box<dyn DbSession>>,
    worker: Option<DbWorkerHandle>,
    catalog: Option<CatalogIndex>,
    history: Option<HistoryStore>,
    snippets: Option<SnippetStore>,
    demo_sps: Vec<ProgrammableObject>,
    pub search_gate: Arc<GenerationGate>,
}

impl Default for WorkbenchEngine {
    fn default() -> Self {
        Self {
            demo_session: None,
            worker: None,
            catalog: None,
            history: None,
            snippets: None,
            demo_sps: sample_mssql_sps(),
            search_gate: Arc::new(GenerationGate::new()),
        }
    }
}

impl WorkbenchEngine {
    pub fn bootstrap_demo(&mut self) -> Result<Vec<CatalogNode>, DbError> {
        let session = create_demo_sqlite_session()?;
        let nodes = collect_catalog_nodes(session.as_ref());

        let catalog = CatalogIndex::open_in_memory()?;
        catalog.upsert_objects(&self.demo_sps)?;
        catalog.replace_dependencies(&sample_dependencies())?;

        self.demo_session = Some(session);
        self.catalog = Some(catalog);
        if self.history.is_none() {
            self.history = HistoryStore::open_in_memory().ok();
        }
        if self.snippets.is_none() {
            if let Ok(store) = SnippetStore::open_in_memory() {
                let _ = store.seed_defaults_if_empty();
                self.snippets = Some(store);
            }
        }
        Ok(nodes)
    }

    pub fn open_snippets_file(&mut self, path: &Path) {
        if let Ok(store) = SnippetStore::open(path) {
            let _ = store.seed_defaults_if_empty();
            self.snippets = Some(store);
        }
    }

    pub fn save_snippet(&self, name: &str, category: &str, sql: &str) -> Result<i64, DbError> {
        let Some(ref store) = self.snippets else {
            return Err(DbError::Connection("snippet store unavailable".into()));
        };
        store.save(name, category, sql)
    }

    pub fn list_snippets(&self, filter: &str, limit: usize) -> Vec<SqlSnippet> {
        self.snippets
            .as_ref()
            .and_then(|s| s.list(filter, limit).ok())
            .unwrap_or_default()
    }

    pub fn delete_snippet(&self, id: i64) -> bool {
        self.snippets
            .as_ref()
            .and_then(|s| s.delete(id).ok())
            .unwrap_or(false)
    }

    pub fn open_history_file(&mut self, path: &Path) {
        if let Ok(store) = HistoryStore::open(path) {
            self.history = Some(store);
        }
    }

    pub fn record_history(
        &self,
        database: &str,
        sql: &str,
        elapsed_ms: u64,
        row_count: usize,
        error: Option<&str>,
    ) {
        if let Some(ref store) = self.history {
            let _ = store.record(database, sql, elapsed_ms, row_count, error);
        }
    }

    pub fn recent_history(&self, filter: &str, limit: usize) -> Vec<HistoryEntry> {
        self.history
            .as_ref()
            .and_then(|s| s.recent(filter, limit).ok())
            .unwrap_or_default()
    }

    pub fn clear_history(&self) {
        if let Some(ref store) = self.history {
            let _ = store.clear();
        }
    }

    pub fn start_worker(&mut self, waker: Option<UiWaker>) {
        if self.worker.is_none() {
            let initial = create_demo_sqlite_session().ok();
            let handle = DbWorkerHandle::spawn(initial);
            if let Some(w) = waker {
                handle.attach_waker(w);
            }
            self.worker = Some(handle);
        } else if let (Some(ref handle), Some(w)) = (&self.worker, waker) {
            handle.attach_waker(w);
        }
    }

    pub fn has_worker(&self) -> bool {
        self.worker.is_some()
    }

    pub fn dispatch_connect(&self, profile: ConnectionProfile, secret: RuntimeSecret) -> bool {
        if let Some(ref worker) = self.worker {
            worker.send_connect(profile, secret);
            true
        } else {
            false
        }
    }

    pub fn dispatch_test_connection(
        &self,
        profile: ConnectionProfile,
        secret: RuntimeSecret,
    ) -> bool {
        if let Some(ref worker) = self.worker {
            worker.send_test_connection(profile, secret);
            true
        } else {
            false
        }
    }

    pub fn test_connection_sync(
        &self,
        profile: &ConnectionProfile,
        secret: &RuntimeSecret,
    ) -> (bool, String) {
        test_connection_probe(profile, secret)
    }

    pub fn dispatch_switch_database(&self, database: String) -> bool {
        if let Some(ref worker) = self.worker {
            worker.send_switch_database(database);
            true
        } else {
            false
        }
    }

    pub fn dispatch_execute(&self, tab_idx: usize, sql: String, timeout_secs: Option<u64>) -> bool {
        if let Some(ref worker) = self.worker {
            worker.send_execute(tab_idx, sql, timeout_secs);
            true
        } else {
            false
        }
    }

    pub fn cancel_active_query(&self) -> bool {
        self.worker
            .as_ref()
            .is_some_and(DbWorkerHandle::cancel_active_query)
    }

    pub fn dispatch_dba_monitor(&self) -> bool {
        if let Some(ref worker) = self.worker {
            worker.send_fetch_dba_monitor();
            true
        } else {
            false
        }
    }

    pub fn dba_monitor_sync(&self) -> Result<DbaMonitorSnapshot, DbError> {
        let Some(ref session) = self.demo_session else {
            return Err(DbError::Connection("no active database session".into()));
        };
        session.monitor_snapshot()
    }

    pub fn dispatch_inspect_table(&self, schema: String, table: String) -> bool {
        if let Some(ref worker) = self.worker {
            worker.send_inspect_table(schema, table);
            true
        } else {
            false
        }
    }

    pub fn dispatch_refresh_catalog(&self) -> bool {
        if let Some(ref worker) = self.worker {
            worker.send_refresh_catalog();
            true
        } else {
            false
        }
    }

    pub fn dispatch_explain_plan(&self, tab_idx: usize, sql: String, actual: bool) -> bool {
        if let Some(ref worker) = self.worker {
            worker.send_explain_plan(tab_idx, sql, actual);
            true
        } else {
            false
        }
    }

    pub fn refresh_catalog_sync(&self) -> Vec<CatalogNode> {
        self.demo_session
            .as_deref()
            .map(collect_catalog_nodes)
            .unwrap_or_default()
    }

    pub fn poll_worker(&self) -> Vec<WorkerResponse> {
        let Some(ref worker) = self.worker else {
            return Vec::new();
        };
        let active_gen = worker.gate.current();
        worker
            .drain_responses()
            .into_iter()
            .filter(|resp| match resp {
                WorkerResponse::Connected { gen_token, .. }
                | WorkerResponse::CatalogSynced { gen_token, .. }
                | WorkerResponse::ConnectFailed { gen_token, .. }
                | WorkerResponse::QueryDone { gen_token, .. }
                | WorkerResponse::QueryFailed { gen_token, .. }
                | WorkerResponse::TableSchemaLoaded { gen_token, .. }
                | WorkerResponse::TableSchemaFailed { gen_token, .. }
                | WorkerResponse::TestConnectionResult { gen_token, .. }
                | WorkerResponse::CatalogRefreshed { gen_token, .. }
                | WorkerResponse::PlanDone { gen_token, .. }
                | WorkerResponse::DbaMonitorLoaded { gen_token, .. } => *gen_token == active_gen,
            })
            .collect()
    }

    pub fn replace_catalog_objects(
        &mut self,
        objects: Vec<ProgrammableObject>,
        deps: &[ObjectDependency],
    ) {
        if let Ok(idx) = CatalogIndex::open_in_memory() {
            let _ = idx.upsert_objects(&objects);
            let _ = idx.replace_dependencies(deps);
            self.catalog = Some(idx);
        }
        if !objects.is_empty() {
            self.demo_sps = objects;
        }
    }

    pub fn execute_sql_sync(&self, sql: &str) -> Result<QueryOutput, DbError> {
        let Some(ref session) = self.demo_session else {
            return Err(DbError::Connection("no active database session".into()));
        };
        session.execute(sql)
    }

    pub fn explain_plan_sync(
        &self,
        sql: &str,
        actual: bool,
    ) -> Result<(QueryOutput, ExecutionPlanReport), DbError> {
        let Some(ref session) = self.demo_session else {
            return Err(DbError::Connection("no active database session".into()));
        };
        plan_worker::analyze_session_plan(session.as_ref(), sql, actual)
    }

    pub fn inspect_table_sync(&self, schema: &str, table: &str) -> Result<TableSchemaInfo, DbError> {
        let Some(ref session) = self.demo_session else {
            return Err(DbError::Connection("no active database session".into()));
        };
        session.inspect_table(schema, table)
    }

    pub fn search_catalog(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>, DbError> {
        let Some(ref catalog) = self.catalog else {
            return Ok(Vec::new());
        };
        catalog.search(query, limit)
    }

    pub fn dependencies_for(&self, key: &str) -> (Vec<ObjectDependency>, Vec<ObjectDependency>) {
        let Some(ref catalog) = self.catalog else {
            return (Vec::new(), Vec::new());
        };
        let uses = catalog.uses(key).unwrap_or_default();
        let used_by = catalog.used_by(key).unwrap_or_default();
        (uses, used_by)
    }

    pub fn sample_sp(&self, index: usize) -> Option<&ProgrammableObject> {
        self.demo_sps.get(index)
    }

    pub fn programmable_objects(&self) -> &[ProgrammableObject] {
        &self.demo_sps
    }

    pub fn find_sp_index(&self, key: &str) -> usize {
        self.demo_sps
            .iter()
            .position(|sp| sp.key().eq_ignore_ascii_case(key))
            .unwrap_or(0)
    }
}

pub(crate) fn create_demo_sqlite_session() -> Result<Box<dyn DbSession>, DbError> {
    let profile = ConnectionProfile::sqlite_memory("ERP_DEV (Sample)");
    let session = SqliteDriver.connect(&profile)?;
    session.execute(
        "CREATE TABLE Invoices (Id INTEGER PRIMARY KEY, Code TEXT, Branch TEXT, Amount REAL, Status TEXT);
         INSERT INTO Invoices VALUES
           (1, 'INV-2026-001', 'HCM-01', 1450.00, 'POSTED'),
           (2, 'INV-2026-002', 'HN-02', 820.50, 'PENDING'),
           (3, 'INV-2026-003', 'HCM-01', 3190.25, 'POSTED'),
           (4, 'INV-2026-004', 'DN-01', 540.00, 'DRAFT');
         CREATE TABLE StockLedger (Id INTEGER PRIMARY KEY, InvoiceId INTEGER, Sku TEXT, Qty INTEGER);
         INSERT INTO StockLedger VALUES
           (10, 1, 'SKU-SERVO-A1', -4),
           (11, 3, 'SKU-PLC-M4', -2);
         CREATE VIEW vw_PostedInvoices AS SELECT Id, Code, Branch, Amount FROM Invoices WHERE Status = 'POSTED';",
    )?;
    Ok(session)
}

fn sample_mssql_sps() -> Vec<ProgrammableObject> {
    vec![
        ProgrammableObject {
            schema: "dbo".into(),
            name: "usp_PostInvoice".into(),
            kind: ProgrammableKind::Procedure,
            definition: "CREATE PROCEDURE dbo.usp_PostInvoice\n    @InvoiceId INT,\n    @OutStatus NVARCHAR(64) OUTPUT\nAS\nBEGIN\n    INSERT INTO dbo.StockLedger (InvoiceId, Qty)\n    SELECT Id, Qty FROM dbo.InvoiceLines WHERE InvoiceId = @InvoiceId;\n    SET @OutStatus = N'POSTED';\nEND;\n".into(),
            parameters: vec![
                ParameterDef {
                    name: "@InvoiceId".into(),
                    sql_type: "INT".into(),
                    direction: ParameterDirection::In,
                    has_default: false,
                    default_expr: Some("1001".into()),
                },
                ParameterDef {
                    name: "@OutStatus".into(),
                    sql_type: "NVARCHAR(64)".into(),
                    direction: ParameterDirection::Out,
                    has_default: false,
                    default_expr: None,
                },
            ],
        },
        ProgrammableObject {
            schema: "dbo".into(),
            name: "vw_PostedInvoices".into(),
            kind: ProgrammableKind::View,
            definition: "CREATE VIEW dbo.vw_PostedInvoices AS\nSELECT Id, Code, Branch, Amount FROM dbo.Invoices WHERE Status = 'POSTED';\n".into(),
            parameters: Vec::new(),
        },
    ]
}

fn sample_dependencies() -> Vec<ObjectDependency> {
    vec![
        ObjectDependency {
            caller_key: "dbo.usp_PostInvoice".into(),
            callee_key: "dbo.StockLedger".into(),
            relation: "WRITE".into(),
        },
        ObjectDependency {
            caller_key: "dbo.usp_PostInvoice".into(),
            callee_key: "dbo.InvoiceLines".into(),
            relation: "READ".into(),
        },
        ObjectDependency {
            caller_key: "dbo.vw_PostedInvoices".into(),
            callee_key: "dbo.Invoices".into(),
            relation: "READ".into(),
        },
    ]
}
