pub mod diff_worker;
pub mod plan_worker;
pub mod query_pool;
mod query_pool_lane;
pub mod virtual_worker;
pub mod worker;

use query_pool::{PoolResponse, QueryPool, TxOpKind};

use std::path::Path;
use std::sync::Arc;
use diff_worker::{
    create_demo_sqlite_session, sample_dependencies, sample_mssql_sps, test_connection_probe,
    V3WorkerOp,
};
use plan_worker::collect_catalog_nodes;
use worker::{DbWorkerHandle, WorkerResponse};
use zbase_catalog::{CatalogIndex, HistoryEntry, HistoryStore, SearchHit, SnippetStore, SqlSnippet};
use zbase_core::{
    CatalogNode, ConnectionProfile, DbError, DbSession, DbaMonitorSnapshot, ObjectDependency,
    ProgrammableObject, QueryOutput, RemotePagedStore, RemoteTableSpec, RuntimeSecret,
    SchemaDiffReport, TableSchemaInfo, VirtualGridSource,
};
use zbase_plan::ExecutionPlanReport;
use zbase_dialect::BenchmarkStats;
use zero_concurrency::GenerationGate;
use zero_ui::UiWaker;

/// Headless workbench service bridge connecting `zbase-app` to drivers, worker thread, FTS5 catalog, and Git diff.
pub struct WorkbenchEngine {
    demo_session: Option<Box<dyn DbSession>>,
    worker: Option<DbWorkerHandle>,
    pub query_pool: QueryPool,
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
            query_pool: QueryPool::new(),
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
                handle.attach_waker(w.clone());
                self.query_pool.attach_waker(w);
            }
            self.worker = Some(handle);
        } else if let (Some(ref handle), Some(w)) = (&self.worker, waker) {
            handle.attach_waker(w.clone());
            self.query_pool.attach_waker(w);
        }
    }

    pub fn has_worker(&self) -> bool {
        self.worker.is_some()
    }

    pub fn dispatch_connect(&mut self, profile: ConnectionProfile, secret: RuntimeSecret) -> bool {
        if let Some(ref worker) = self.worker {
            let gen_token = worker.send_connect(profile.clone(), secret.clone());
            self.query_pool.set_active_auth(gen_token, Some((profile, secret)));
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

    pub fn dispatch_switch_database(&mut self, database: String) -> bool {
        if let Some(ref worker) = self.worker {
            let gen_token = worker.send_switch_database(database.clone());
            self.query_pool.update_active_database(gen_token, &database);
            true
        } else {
            false
        }
    }

    pub fn dispatch_pool_execute(
        &mut self,
        tab_id: u64,
        sql: String,
        timeout_secs: Option<u64>,
        auto_begin_tx: bool,
        override_target: Option<(ConnectionProfile, RuntimeSecret)>,
    ) -> bool {
        self.worker.is_some()
            && self
                .query_pool
                .dispatch_execute(tab_id, sql, timeout_secs, auto_begin_tx, override_target)
    }

    pub fn dispatch_pool_plan(&mut self, tab_id: u64, sql: String, actual: bool) -> bool {
        self.worker.is_some() && self.query_pool.dispatch_plan(tab_id, sql, actual)
    }

    pub fn dispatch_pool_tx_op(&mut self, tab_id: u64, op: TxOpKind) -> bool {
        self.worker.is_some() && self.query_pool.dispatch_tx_op(tab_id, op)
    }

    pub fn close_pool_tab(&mut self, tab_id: u64) {
        self.query_pool.close_tab(tab_id);
    }

    pub fn cancel_tab_query(&self, tab_id: u64) -> bool {
        self.query_pool.cancel_tab(tab_id) || self.cancel_active_query()
    }

    pub fn poll_query_pool(&self) -> Vec<PoolResponse> {
        let Some(ref worker) = self.worker else {
            return Vec::new();
        };
        let active_gen = worker.gate.current();
        self.query_pool
            .drain_responses()
            .into_iter()
            .filter(|r| match r {
                PoolResponse::QueryDone { gen_token, .. }
                | PoolResponse::StreamProgress { gen_token, .. }
                | PoolResponse::StreamFinished { gen_token, .. }
                | PoolResponse::QueryFailed { gen_token, .. }
                | PoolResponse::PlanDone { gen_token, .. }
                | PoolResponse::TxAck { gen_token, .. } => *gen_token == active_gen,
            })
            .collect()
    }

    pub fn dispatch_execute_with_target(
        &self,
        tab_idx: usize,
        sql: String,
        timeout_secs: Option<u64>,
        override_target: Option<(ConnectionProfile, RuntimeSecret)>,
    ) -> bool {
        if let Some(ref worker) = self.worker {
            worker.send_execute(tab_idx, sql, timeout_secs, override_target);
            true
        } else {
            false
        }
    }

    pub fn dispatch_kill_session(&self, session_id: String) -> bool {
        if let Some(ref worker) = self.worker {
            worker.send_kill_session(session_id);
            true
        } else {
            false
        }
    }

    pub fn dispatch_compare_profiles(
        &self,
        target_profile: ConnectionProfile,
        target_secret: RuntimeSecret,
        dialect_mssql: bool,
    ) -> bool {
        if let Some(ref worker) = self.worker {
            worker.send_compare_profiles(target_profile, target_secret, dialect_mssql);
            true
        } else {
            false
        }
    }

    pub fn kill_session_sync(&self, session_id: &str) -> Result<String, DbError> {
        let Some(ref session) = self.demo_session else {
            return Err(DbError::Connection("no active database session".into()));
        };
        session.kill_session(session_id)
    }

    pub fn compare_demo_schemas_sync(&self, dialect_mssql: bool) -> Result<SchemaDiffReport, DbError> {
        let Some(ref session) = self.demo_session else {
            return Err(DbError::Connection("no active database session".into()));
        };
        let (tables, progs) = diff_worker::collect_full_schema(session.as_ref());
        Ok(zbase_core::diff_schemas(&tables, &tables, &progs, &progs, dialect_mssql))
    }

    pub fn dispatch_benchmark(&self, sql: String, runs: usize) -> bool {
        self.worker
            .as_ref()
            .is_some_and(|w| { w.send_v3_op(V3WorkerOp::BenchmarkQuery { sql, runs }); true })
    }

    pub fn dispatch_load_er_schema(&self) -> bool {
        self.worker
            .as_ref()
            .is_some_and(|w| { w.send_v3_op(V3WorkerOp::LoadErSchema); true })
    }

    pub fn benchmark_demo_sync(&self, sql: &str, runs: usize) -> Result<BenchmarkStats, DbError> {
        diff_worker::run_benchmark_sync_session(self.demo_session.as_deref(), sql, runs)
    }

    pub fn load_demo_er_schema_sync(&self) -> Vec<TableSchemaInfo> {
        self.demo_session
            .as_deref()
            .map(|s| diff_worker::collect_full_schema(s).0)
            .unwrap_or_default()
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

    pub fn dispatch_open_virtual_table(&self, tab_idx: usize, spec: RemoteTableSpec) -> bool {
        if let Some(ref worker) = self.worker {
            worker.send_open_virtual_table(tab_idx, spec);
            true
        } else {
            false
        }
    }

    pub fn open_virtual_table_sync(&self, spec: RemoteTableSpec) -> Result<VirtualGridSource, String> {
        let Some(ref sess) = self.demo_session else {
            return Err("no active database session".into());
        };
        virtual_worker::open_virtual_table_on_session(sess.as_ref(), spec)
    }

    pub fn dispatch_fetch_virtual_page(
        &self,
        tab_idx: usize,
        store: Arc<std::sync::Mutex<RemotePagedStore>>,
        page_idx: u64,
        requery_total: bool,
    ) -> bool {
        if let Some(ref worker) = self.worker {
            worker.send_fetch_virtual_page(tab_idx, store, page_idx, requery_total);
            true
        } else {
            false
        }
    }

    pub fn fetch_virtual_page_sync(
        &self,
        tab_idx: usize,
        store: Arc<std::sync::Mutex<RemotePagedStore>>,
        page_idx: u64,
        requery_total: bool,
    ) -> WorkerResponse {
        virtual_worker::handle_fetch_virtual_page(
            0,
            tab_idx,
            store,
            page_idx,
            requery_total,
            self.demo_session.as_deref(),
        )
    }

    pub fn get_waker(&self) -> Option<UiWaker> {
        self.worker.as_ref().and_then(DbWorkerHandle::cloned_waker)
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
                | WorkerResponse::StreamProgress { gen_token, .. }
                | WorkerResponse::StreamFinished { gen_token, .. }
                | WorkerResponse::VirtualTableOpened { gen_token, .. }
                | WorkerResponse::VirtualPageLoaded { gen_token, .. }
                | WorkerResponse::VirtualPageFailed { gen_token, .. }
                | WorkerResponse::QueryFailed { gen_token, .. }
                | WorkerResponse::TableSchemaLoaded { gen_token, .. }
                | WorkerResponse::TableSchemaFailed { gen_token, .. }
                | WorkerResponse::TestConnectionResult { gen_token, .. }
                | WorkerResponse::CatalogRefreshed { gen_token, .. }
                | WorkerResponse::PlanDone { gen_token, .. }
                | WorkerResponse::DbaMonitorLoaded { gen_token, .. }
                | WorkerResponse::SessionKilled { gen_token, .. }
                | WorkerResponse::SchemaDiffReady { gen_token, .. }
                | WorkerResponse::V3Done { gen_token, .. } => *gen_token == active_gen,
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
