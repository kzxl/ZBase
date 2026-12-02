use std::sync::{Arc, Mutex};
use std::time::Instant;
use zbase_core::{
    CatalogNode, ConnectionProfile, DbDriver, DbError, DbKind, DbSession, EnvTier,
    ObjectDependency, ProgrammableObject, QueryOutput, RuntimeSecret, TableSchemaInfo,
};
use zbase_mssql::MssqlDriver;
use zbase_sqlite::SqliteDriver;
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
    },
    InspectTable {
        gen_token: u64,
        schema: String,
        table: String,
    },
    RefreshCatalog {
        gen_token: u64,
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
}

/// Non-blocking DB background worker (`A4`): owns the active session off the UI thread.
pub struct DbWorkerHandle {
    worker: DedicatedWorker<WorkerRequest>,
    rx: ZeroReceiver<WorkerResponse>,
    pub gate: GenerationGate,
    waker: Arc<Mutex<Option<UiWaker>>>,
}

impl DbWorkerHandle {
    pub fn spawn(initial_session: Option<Box<dyn DbSession>>) -> Self {
        let (tx, rx) = channel::<WorkerResponse>(64);
        let waker: Arc<Mutex<Option<UiWaker>>> = Arc::new(Mutex::new(None));
        let waker_bg = Arc::clone(&waker);
        let mut session = initial_session;
        let mut last_auth: Option<(ConnectionProfile, RuntimeSecret)> = None;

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
                } => handle_test_connection(gen_token, &profile, &secret),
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
                } => handle_execute(gen_token, tab_idx, &sql, session.as_deref()),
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
            };
            let _ = tx.send(resp);
            wake_ui(&waker_bg);

            if let Some(gen_token) = sync_gen {
                if let Some(prog) = session.as_deref().and_then(|s| s.programmable()) {
                    let objects = prog.list_programmables().unwrap_or_default();
                    let deps = prog.get_dependencies().unwrap_or_default();
                    let _ = tx.send(WorkerResponse::CatalogSynced {
                        gen_token,
                        objects,
                        deps,
                    });
                    wake_ui(&waker_bg);
                }
            }
        });

        Self {
            worker,
            rx,
            gate: GenerationGate::new(),
            waker,
        }
    }

    pub fn attach_waker(&self, waker: UiWaker) {
        let mut guard = self.waker.lock().unwrap_or_else(|e| e.into_inner());
        *guard = Some(waker);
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

    pub fn send_execute(&self, tab_idx: usize, sql: String) -> u64 {
        let gen_token = self.gate.current();
        let _ = self.worker.send(WorkerRequest::ExecuteSql {
            gen_token,
            tab_idx,
            sql,
        });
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

    pub fn drain_responses(&self) -> Vec<WorkerResponse> {
        let mut out = Vec::new();
        while let Ok(resp) = self.rx.try_recv() {
            out.push(resp);
        }
        out
    }
}

fn open_session(
    profile: &ConnectionProfile,
    secret: &RuntimeSecret,
) -> Result<Box<dyn DbSession>, DbError> {
    match profile.kind {
        DbKind::Mssql => MssqlDriver.connect_with_secret(profile, secret),
        DbKind::Sqlite => SqliteDriver.connect_with_secret(profile, secret),
        other => Err(DbError::Unsupported(format!(
            "driver '{}' scheduled for Phase 2",
            other.as_str()
        ))),
    }
}

pub(crate) fn test_connection_probe(
    profile: &ConnectionProfile,
    secret: &RuntimeSecret,
) -> (bool, String) {
    let started = Instant::now();
    match open_session(profile, secret) {
        Ok(sess) => {
            let db_count = sess.list_databases().map(|d| d.len()).unwrap_or(0);
            let elapsed = started.elapsed().as_millis();
            (
                true,
                format!("Connection OK ({db_count} db) in {elapsed} ms"),
            )
        }
        Err(err) => (false, err.to_string()),
    }
}

fn handle_test_connection(
    gen_token: u64,
    profile: &ConnectionProfile,
    secret: &RuntimeSecret,
) -> WorkerResponse {
    let (ok, message) = test_connection_probe(profile, secret);
    WorkerResponse::TestConnectionResult {
        gen_token,
        ok,
        message,
    }
}

fn handle_connect(
    gen_token: u64,
    profile: &ConnectionProfile,
    secret: &RuntimeSecret,
    session_slot: &mut Option<Box<dyn DbSession>>,
) -> WorkerResponse {
    let sess = match open_session(profile, secret) {
        Ok(s) => s,
        Err(err) => {
            return WorkerResponse::ConnectFailed {
                gen_token,
                error: err.to_string(),
            };
        }
    };

    let nodes = collect_catalog_nodes(sess.as_ref());
    let databases = sess
        .list_databases()
        .unwrap_or_else(|_| vec![profile.database.clone()]);

    let label = format!("{} ({})", profile.name, profile.kind.as_str().to_uppercase());
    let env = profile.env;
    *session_slot = Some(sess);

    WorkerResponse::Connected {
        gen_token,
        profile_id: profile.id.clone(),
        label,
        env,
        kind: profile.kind,
        database: profile.database.clone(),
        read_only: profile.read_only,
        databases,
        nodes,
    }
}

fn wake_ui(waker: &Arc<Mutex<Option<UiWaker>>>) {
    let guard = waker.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(ref w) = *guard {
        w.wake();
    }
}

fn handle_execute(
    gen_token: u64,
    tab_idx: usize,
    sql: &str,
    session: Option<&dyn DbSession>,
) -> WorkerResponse {
    let Some(sess) = session else {
        return WorkerResponse::QueryFailed {
            gen_token,
            tab_idx,
            error: "no active database session".into(),
        };
    };

    match sess.execute(sql) {
        Ok(output) => WorkerResponse::QueryDone {
            gen_token,
            tab_idx,
            output,
        },
        Err(err) => WorkerResponse::QueryFailed {
            gen_token,
            tab_idx,
            error: err.to_string(),
        },
    }
}

fn handle_inspect_table(
    gen_token: u64,
    schema: &str,
    table: &str,
    session: Option<&dyn DbSession>,
) -> WorkerResponse {
    let Some(sess) = session else {
        return WorkerResponse::TableSchemaFailed {
            gen_token,
            error: "no active database session".into(),
        };
    };
    match sess.inspect_table(schema, table) {
        Ok(info) => WorkerResponse::TableSchemaLoaded {
            gen_token,
            schema: info,
        },
        Err(err) => WorkerResponse::TableSchemaFailed {
            gen_token,
            error: err.to_string(),
        },
    }
}

pub(crate) fn collect_catalog_nodes(sess: &dyn DbSession) -> Vec<CatalogNode> {
    let Ok(roots) = sess.list_nodes(None) else {
        return Vec::new();
    };
    let mut nodes = Vec::with_capacity(roots.len() * 4);
    for folder in roots {
        let folder_id = folder.id.clone();
        nodes.push(folder);
        if let Ok(children) = sess.list_nodes(Some(&folder_id)) {
            nodes.extend(children);
        }
    }
    nodes
}
