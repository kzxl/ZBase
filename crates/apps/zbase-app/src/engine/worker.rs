use super::diff_worker::{
    handle_compare_profiles, handle_connect, handle_execute_maybe_override, handle_kill_session,
    handle_v3_op, ExecDispatchParams, V3WorkerOp, V3WorkerOut,
};
use super::plan_worker::{collect_catalog_nodes, handle_fetch_dba_monitor, handle_inspect_table};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use zbase_core::{
    CatalogNode, ConnectionProfile, DbKind, DbSession, DbaMonitorSnapshot, EnvTier,
    ObjectDependency, ProgrammableObject, QueryCancelHandle, QueryOutput, RemotePagedStore,
    RemoteTableSpec, RuntimeSecret, SchemaDiffReport, TableSchemaInfo, VirtualGridSource,
};
use zbase_plan::ExecutionPlanReport;
use zero_concurrency::{channel, DedicatedWorker, GenerationGate, WorkerMode, ZeroReceiver};
use zero_ui::UiWaker;

pub enum WorkerRequest {
    Connect {
        gen_token: u64,
        profile: ConnectionProfile,
        secret: RuntimeSecret,
    },
    TestConnection {
        gen_token: u64,
        profile: ConnectionProfile,
        secret: RuntimeSecret,
    },
    SwitchDatabase {
        gen_token: u64,
        database: String,
    },
    ExecuteSql {
        gen_token: u64,
        tab_idx: usize,
        sql: String,
        timeout_secs: Option<u64>,
        override_target: Option<(ConnectionProfile, RuntimeSecret)>,
    },
    InspectTable {
        gen_token: u64,
        schema: String,
        table: String,
    },
    RefreshCatalog {
        gen_token: u64,
    },
    ExplainPlan {
        gen_token: u64,
        tab_idx: usize,
        sql: String,
        actual: bool,
    },
    FetchDbaMonitor {
        gen_token: u64,
    },
    KillSession {
        gen_token: u64,
        session_id: String,
    },
    CompareProfiles {
        gen_token: u64,
        target_profile: ConnectionProfile,
        target_secret: RuntimeSecret,
        dialect_mssql: bool,
    },
    V3Op {
        gen_token: u64,
        op: V3WorkerOp,
    },
    OpenVirtualTable {
        gen_token: u64,
        tab_idx: usize,
        spec: RemoteTableSpec,
    },
    FetchVirtualPage {
        gen_token: u64,
        tab_idx: usize,
        store: Arc<Mutex<RemotePagedStore>>,
        page_idx: u64,
        requery_total: bool,
    },
}

pub enum WorkerResponse {
    Connected {
        gen_token: u64,
        profile_id: String,
        label: String,
        env: EnvTier,
        kind: DbKind,
        database: String,
        read_only: bool,
        databases: Vec<String>,
        nodes: Vec<CatalogNode>,
    },
    CatalogSynced {
        gen_token: u64,
        objects: Vec<ProgrammableObject>,
        deps: Vec<ObjectDependency>,
    },
    ConnectFailed {
        gen_token: u64,
        error: String,
    },
    QueryDone {
        gen_token: u64,
        tab_idx: usize,
        output: QueryOutput,
    },
    StreamProgress {
        gen_token: u64,
        tab_idx: usize,
        source: VirtualGridSource,
        elapsed_ms: u64,
    },
    StreamFinished {
        gen_token: u64,
        tab_idx: usize,
        source: Option<VirtualGridSource>,
        output: QueryOutput,
    },
    VirtualTableOpened {
        gen_token: u64,
        tab_idx: usize,
        source: VirtualGridSource,
    },
    VirtualPageLoaded {
        gen_token: u64,
        tab_idx: usize,
        page_idx: u64,
    },
    VirtualPageFailed {
        gen_token: u64,
        tab_idx: usize,
        page_idx: u64,
        error: String,
    },
    QueryFailed {
        gen_token: u64,
        tab_idx: usize,
        error: String,
    },
    TableSchemaLoaded {
        gen_token: u64,
        schema: TableSchemaInfo,
    },
    TableSchemaFailed {
        gen_token: u64,
        error: String,
    },
    TestConnectionResult {
        gen_token: u64,
        ok: bool,
        message: String,
    },
    CatalogRefreshed {
        gen_token: u64,
        databases: Vec<String>,
        nodes: Vec<CatalogNode>,
    },
    PlanDone {
        gen_token: u64,
        tab_idx: usize,
        actual: bool,
        result: Box<Result<(QueryOutput, ExecutionPlanReport), String>>,
    },
    DbaMonitorLoaded {
        gen_token: u64,
        result: Box<Result<DbaMonitorSnapshot, String>>,
    },
    SessionKilled {
        gen_token: u64,
        session_id: String,
        result: Result<String, String>,
    },
    SchemaDiffReady {
        gen_token: u64,
        result: Box<Result<SchemaDiffReport, String>>,
    },
    V3Done {
        gen_token: u64,
        out: V3WorkerOut,
    },
}

/// Non-blocking DB background worker (`A4`): owns the active session off the UI thread.
pub struct DbWorkerHandle {
    worker: DedicatedWorker<WorkerRequest>,
    rx: ZeroReceiver<WorkerResponse>,
    pub gate: GenerationGate,
    waker: Arc<Mutex<Option<UiWaker>>>,
    active_cancel: Arc<Mutex<Option<QueryCancelHandle>>>,
}

impl DbWorkerHandle {
    pub fn spawn(initial_session: Option<Box<dyn DbSession>>) -> Self {
        let (tx, rx) = channel::<WorkerResponse>(64);
        let waker: Arc<Mutex<Option<UiWaker>>> = Arc::new(Mutex::new(None));
        let waker_bg = Arc::clone(&waker);
        let active_cancel: Arc<Mutex<Option<QueryCancelHandle>>> = Arc::new(Mutex::new(None));
        let cancel_bg = Arc::clone(&active_cancel);
        let mut session = initial_session;
        let mut last_auth: Option<(ConnectionProfile, RuntimeSecret)> = None;
        let mut tab_sessions: HashMap<(String, String), Box<dyn DbSession>> = HashMap::new();

        let worker = DedicatedWorker::spawn("zbase-db-worker", 32, WorkerMode::Fifo, move |req| {
            let mut sync_gen: Option<u64> = None;
            let resp = match req {
                WorkerRequest::Connect {
                    gen_token,
                    profile,
                    secret,
                } => {
                    let r = handle_connect(gen_token, &profile, &secret, &mut session);
                    if matches!(r, WorkerResponse::Connected { .. }) {
                        last_auth = Some((profile, secret));
                        sync_gen = Some(gen_token);
                    }
                    r
                }
                WorkerRequest::TestConnection {
                    gen_token,
                    profile,
                    secret,
                } => super::diff_worker::handle_test_connection(gen_token, &profile, &secret),
                WorkerRequest::SwitchDatabase {
                    gen_token,
                    database,
                } => match last_auth.as_ref() {
                    Some((prof, sec)) => {
                        let mut next_prof = prof.clone();
                        next_prof.database = database.clone();
                        next_prof.name = format!("{}/{}", next_prof.host, database);
                        let r = handle_connect(gen_token, &next_prof, sec, &mut session);
                        if matches!(r, WorkerResponse::Connected { .. }) {
                            last_auth = Some((next_prof, sec.clone()));
                            sync_gen = Some(gen_token);
                        }
                        r
                    }
                    None => WorkerResponse::ConnectFailed {
                        gen_token,
                        error: "no active remote session to switch database".into(),
                    },
                },
                WorkerRequest::ExecuteSql {
                    gen_token,
                    tab_idx,
                    sql,
                    timeout_secs,
                    override_target,
                } => handle_execute_maybe_override(
                    ExecDispatchParams {
                        gen_token,
                        tab_idx,
                        sql,
                        timeout_secs,
                        override_target,
                    },
                    session.as_deref(),
                    &mut tab_sessions,
                    &cancel_bg,
                    &tx,
                    &waker_bg,
                ),
                WorkerRequest::InspectTable {
                    gen_token,
                    schema,
                    table,
                } => handle_inspect_table(gen_token, &schema, &table, session.as_deref()),
                WorkerRequest::RefreshCatalog { gen_token } => {
                    let (databases, nodes) = match session.as_deref() {
                        Some(sess) => {
                            sync_gen = Some(gen_token);
                            (
                                sess.list_databases().unwrap_or_default(),
                                collect_catalog_nodes(sess),
                            )
                        }
                        None => (Vec::new(), Vec::new()),
                    };
                    WorkerResponse::CatalogRefreshed {
                        gen_token,
                        databases,
                        nodes,
                    }
                }
                WorkerRequest::ExplainPlan {
                    gen_token,
                    tab_idx,
                    sql,
                    actual,
                } => super::plan_worker::handle_explain_plan(
                    gen_token,
                    tab_idx,
                    &sql,
                    actual,
                    session.as_deref(),
                ),
                WorkerRequest::FetchDbaMonitor { gen_token } => {
                    handle_fetch_dba_monitor(gen_token, session.as_deref())
                }
                WorkerRequest::KillSession {
                    gen_token,
                    session_id,
                } => handle_kill_session(gen_token, session_id, session.as_deref()),
                WorkerRequest::CompareProfiles {
                    gen_token,
                    target_profile,
                    target_secret,
                    dialect_mssql,
                } => handle_compare_profiles(
                    gen_token,
                    session.as_deref(),
                    target_profile,
                    target_secret,
                    dialect_mssql,
                ),
                WorkerRequest::V3Op { gen_token, op } => WorkerResponse::V3Done {
                    gen_token,
                    out: handle_v3_op(op, session.as_deref()),
                },
                WorkerRequest::OpenVirtualTable {
                    gen_token,
                    tab_idx,
                    spec,
                } => super::virtual_worker::handle_open_virtual_table(
                    gen_token,
                    tab_idx,
                    spec,
                    session.as_deref(),
                ),
                WorkerRequest::FetchVirtualPage {
                    gen_token,
                    tab_idx,
                    store,
                    page_idx,
                    requery_total,
                } => super::virtual_worker::handle_fetch_virtual_page(
                    gen_token,
                    tab_idx,
                    store,
                    page_idx,
                    requery_total,
                    session.as_deref(),
                ),
            };
            let _ = tx.send(resp);
            super::diff_worker::wake_ui(&waker_bg);

            if let Some(gen_token) = sync_gen {
                if let Some(prog) = session.as_deref().and_then(|s| s.programmable()) {
                    let objects = prog.list_programmables().unwrap_or_default();
                    let deps = prog.get_dependencies().unwrap_or_default();
                    let _ = tx.send(WorkerResponse::CatalogSynced {
                        gen_token,
                        objects,
                        deps,
                    });
                    super::diff_worker::wake_ui(&waker_bg);
                }
            }
        });

        Self {
            worker,
            rx,
            gate: GenerationGate::new(),
            waker,
            active_cancel,
        }
    }

    pub fn cancel_active_query(&self) -> bool {
        let guard = self.active_cancel.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ref handle) = *guard {
            handle.cancel();
            true
        } else {
            false
        }
    }

    pub fn attach_waker(&self, waker: UiWaker) {
        let mut guard = self.waker.lock().unwrap_or_else(|e| e.into_inner());
        *guard = Some(waker);
    }

    pub fn cloned_waker(&self) -> Option<UiWaker> {
        let guard = self.waker.lock().unwrap_or_else(|e| e.into_inner());
        guard.clone()
    }

    pub fn send_connect(&self, profile: ConnectionProfile, secret: RuntimeSecret) -> u64 {
        let gen_token = self.gate.advance();
        let _ = self.worker.send(WorkerRequest::Connect {
            gen_token,
            profile,
            secret,
        });
        gen_token
    }

    pub fn send_test_connection(&self, profile: ConnectionProfile, secret: RuntimeSecret) -> u64 {
        let gen_token = self.gate.current();
        let _ = self.worker.send(WorkerRequest::TestConnection {
            gen_token,
            profile,
            secret,
        });
        gen_token
    }

    pub fn send_switch_database(&self, database: String) -> u64 {
        let gen_token = self.gate.advance();
        let _ = self.worker.send(WorkerRequest::SwitchDatabase {
            gen_token,
            database,
        });
        gen_token
    }

    pub fn send_execute(
        &self,
        tab_idx: usize,
        sql: String,
        timeout_secs: Option<u64>,
        override_target: Option<(ConnectionProfile, RuntimeSecret)>,
    ) -> u64 {
        let gen_token = self.gate.current();
        let _ = self.worker.send(WorkerRequest::ExecuteSql {
            gen_token,
            tab_idx,
            sql,
            timeout_secs,
            override_target,
        });
        gen_token
    }

    pub fn send_kill_session(&self, session_id: String) -> u64 {
        let gen_token = self.gate.current();
        let _ = self.worker.send(WorkerRequest::KillSession {
            gen_token,
            session_id,
        });
        gen_token
    }

    pub fn send_compare_profiles(
        &self,
        target_profile: ConnectionProfile,
        target_secret: RuntimeSecret,
        dialect_mssql: bool,
    ) -> u64 {
        let gen_token = self.gate.current();
        let _ = self.worker.send(WorkerRequest::CompareProfiles {
            gen_token,
            target_profile,
            target_secret,
            dialect_mssql,
        });
        gen_token
    }

    pub fn send_v3_op(&self, op: V3WorkerOp) -> u64 {
        let gen_token = self.gate.current();
        let _ = self.worker.send(WorkerRequest::V3Op { gen_token, op });
        gen_token
    }

    pub fn send_fetch_dba_monitor(&self) -> u64 {
        let gen_token = self.gate.current();
        let _ = self.worker.send(WorkerRequest::FetchDbaMonitor { gen_token });
        gen_token
    }

    pub fn send_inspect_table(&self, schema: String, table: String) -> u64 {
        let gen_token = self.gate.current();
        let _ = self.worker.send(WorkerRequest::InspectTable {
            gen_token,
            schema,
            table,
        });
        gen_token
    }

    pub fn send_refresh_catalog(&self) -> u64 {
        let gen_token = self.gate.current();
        let _ = self.worker.send(WorkerRequest::RefreshCatalog { gen_token });
        gen_token
    }

    pub fn send_explain_plan(&self, tab_idx: usize, sql: String, actual: bool) -> u64 {
        let gen_token = self.gate.current();
        let _ = self.worker.send(WorkerRequest::ExplainPlan {
            gen_token,
            tab_idx,
            sql,
            actual,
        });
        gen_token
    }

    pub fn send_open_virtual_table(&self, tab_idx: usize, spec: RemoteTableSpec) -> u64 {
        let gen_token = self.gate.current();
        let _ = self.worker.send(WorkerRequest::OpenVirtualTable {
            gen_token,
            tab_idx,
            spec,
        });
        gen_token
    }

    pub fn send_fetch_virtual_page(
        &self,
        tab_idx: usize,
        store: Arc<Mutex<RemotePagedStore>>,
        page_idx: u64,
        requery_total: bool,
    ) -> u64 {
        let gen_token = self.gate.current();
        let _ = self.worker.send(WorkerRequest::FetchVirtualPage {
            gen_token,
            tab_idx,
            store,
            page_idx,
            requery_total,
        });
        gen_token
    }

    pub fn drain_responses(&self) -> Vec<WorkerResponse> {
        let mut out = Vec::new();
        while let Ok(resp) = self.rx.try_recv() {
            out.push(resp);
        }
        out
    }
}
