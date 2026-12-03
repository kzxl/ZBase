use super::plan_worker::collect_catalog_nodes;
use super::virtual_worker::handle_execute_streaming_with_cancel;
use super::worker::WorkerResponse;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use zbase_core::{
    diff_schemas, rewrite_profile_for_tunnel, CatalogNodeKind, ConnectionProfile, DbDriver,
    DbError, DbKind, DbSession, ObjectDependency, ParameterDef, ParameterDirection,
    ProgrammableKind, ProgrammableObject, QueryCancelHandle, RuntimeSecret, SchemaDiffReport,
    SshTunnelGuard, TableSchemaInfo, TunneledSession,
};
use zbase_dialect::{compute_benchmark_stats, BenchmarkStats};
use zbase_mongo::MongoDriver;
use zbase_mssql::MssqlDriver;
use zbase_mysql::MysqlDriver;
use zbase_postgres::PostgresDriver;
use zbase_sqlite::SqliteDriver;

pub(crate) fn open_session(
    profile: &ConnectionProfile,
    secret: &RuntimeSecret,
) -> Result<Box<dyn DbSession>, DbError> {
    if profile.kind != DbKind::Sqlite {
        if let Some(tunnel_cfg) = profile.ssh_tunnel.as_ref().filter(|t| t.enabled) {
            let target_port = if profile.port == 0 {
                profile.kind.default_port()
            } else {
                profile.port
            };
            let guard = SshTunnelGuard::start(
                tunnel_cfg,
                &profile.host,
                target_port,
                secret.ssh_secret.as_deref(),
            )?;
            let rewritten = rewrite_profile_for_tunnel(profile, guard.local_port())?;
            let inner = open_direct_session(&rewritten, secret)?;
            return Ok(Box::new(TunneledSession::new(
                inner,
                profile.clone(),
                guard,
            )));
        }
    }
    open_direct_session(profile, secret)
}

fn open_direct_session(
    profile: &ConnectionProfile,
    secret: &RuntimeSecret,
) -> Result<Box<dyn DbSession>, DbError> {
    match profile.kind {
        DbKind::Mssql => MssqlDriver.connect_with_secret(profile, secret),
        DbKind::Mysql => MysqlDriver.connect_with_secret(profile, secret),
        DbKind::Postgres => PostgresDriver.connect_with_secret(profile, secret),
        DbKind::Sqlite => SqliteDriver.connect_with_secret(profile, secret),
        DbKind::Mongo => MongoDriver.connect_with_secret(profile, secret),
    }
}

pub(crate) fn handle_connect(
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

    let active_db = sess.profile().database.clone();
    let label = format!("{} ({})", profile.name, profile.kind.as_str().to_uppercase());
    let env = profile.env;
    *session_slot = Some(sess);

    WorkerResponse::Connected {
        gen_token,
        profile_id: profile.id.clone(),
        label,
        env,
        kind: profile.kind,
        database: active_db,
        read_only: profile.read_only,
        databases,
        nodes,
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

pub(crate) struct ExecDispatchParams {
    pub gen_token: u64,
    pub tab_idx: usize,
    pub sql: String,
    pub timeout_secs: Option<u64>,
    pub override_target: Option<(ConnectionProfile, RuntimeSecret)>,
}

pub(crate) fn handle_execute_maybe_override(
    params: ExecDispatchParams,
    primary_session: Option<&dyn DbSession>,
    tab_sessions: &mut HashMap<(String, String), Box<dyn DbSession>>,
    cancel_slot: &Arc<Mutex<Option<QueryCancelHandle>>>,
    tx: &zero_concurrency::ZeroSender<WorkerResponse>,
    waker: &Arc<Mutex<Option<zero_ui::UiWaker>>>,
) -> WorkerResponse {
    let ExecDispatchParams {
        gen_token,
        tab_idx,
        sql,
        timeout_secs,
        override_target,
    } = params;
    let Some((profile, secret)) = override_target else {
        return handle_execute_streaming_with_cancel(
            gen_token,
            tab_idx,
            &sql,
            timeout_secs,
            primary_session,
            cancel_slot,
            tx,
            waker,
        );
    };

    let key = (profile.id.clone(), profile.database.clone());
    if !tab_sessions.contains_key(&key) {
        match open_session(&profile, &secret) {
            Ok(sess) => {
                tab_sessions.insert(key.clone(), sess);
            }
            Err(err) => {
                return WorkerResponse::QueryFailed {
                    gen_token,
                    tab_idx,
                    error: err.to_string(),
                };
            }
        }
    }
    let target_sess = tab_sessions.get(&key).map(|s| s.as_ref());
    handle_execute_streaming_with_cancel(
        gen_token,
        tab_idx,
        &sql,
        timeout_secs,
        target_sess,
        cancel_slot,
        tx,
        waker,
    )
}

pub(crate) fn handle_kill_session(
    gen_token: u64,
    session_id: String,
    session: Option<&dyn DbSession>,
) -> WorkerResponse {
    let result = match session {
        Some(sess) => sess.kill_session(&session_id).map_err(|e| e.to_string()),
        None => Err("no active database session".into()),
    };
    WorkerResponse::SessionKilled {
        gen_token,
        session_id,
        result,
    }
}

pub(crate) fn handle_compare_profiles(
    gen_token: u64,
    source_session: Option<&dyn DbSession>,
    target_profile: ConnectionProfile,
    target_secret: RuntimeSecret,
    dialect_mssql: bool,
) -> WorkerResponse {
    let res = compare_sessions_inner(source_session, &target_profile, &target_secret, dialect_mssql)
        .map_err(|e| e.to_string());
    WorkerResponse::SchemaDiffReady {
        gen_token,
        result: Box::new(res),
    }
}

fn compare_sessions_inner(
    source_session: Option<&dyn DbSession>,
    target_profile: &ConnectionProfile,
    target_secret: &RuntimeSecret,
    dialect_mssql: bool,
) -> Result<SchemaDiffReport, DbError> {
    let Some(src) = source_session else {
        return Err(DbError::Connection("no active source database session".into()));
    };
    let dst = open_session(target_profile, target_secret)?;
    let (src_tables, src_progs) = collect_full_schema(src);
    let (dst_tables, dst_progs) = collect_full_schema(dst.as_ref());
    Ok(diff_schemas(
        &src_tables,
        &dst_tables,
        &src_progs,
        &dst_progs,
        dialect_mssql,
    ))
}

pub(crate) fn collect_full_schema(
    sess: &dyn DbSession,
) -> (Vec<TableSchemaInfo>, Vec<ProgrammableObject>) {
    let nodes = collect_catalog_nodes(sess);
    let default_schema = sess.profile().database.as_str();
    let mut tables = Vec::new();
    for node in nodes
        .iter()
        .filter(|n| matches!(n.kind, CatalogNodeKind::Table))
        .take(64)
    {
        let schema = node.badge.as_deref().unwrap_or(default_schema);
        if let Ok(info) = sess.inspect_table(schema, &node.label) {
            tables.push(info);
        }
    }
    let progs = sess
        .programmable()
        .and_then(|p| p.list_programmables().ok())
        .unwrap_or_default();
    (tables, progs)
}

pub enum V3WorkerOp {
    BenchmarkQuery { sql: String, runs: usize },
    LoadErSchema,
}

pub enum V3WorkerOut {
    BenchmarkDone {
        result: Box<Result<BenchmarkStats, String>>,
    },
    ErSchemaLoaded {
        result: Box<Result<Vec<TableSchemaInfo>, String>>,
    },
}

pub(crate) fn handle_v3_op(op: V3WorkerOp, session: Option<&dyn DbSession>) -> V3WorkerOut {
    match op {
        V3WorkerOp::BenchmarkQuery { sql, runs } => {
            let res = run_benchmark_sync_session(session, &sql, runs).map_err(|e| e.to_string());
            V3WorkerOut::BenchmarkDone {
                result: Box::new(res),
            }
        }
        V3WorkerOp::LoadErSchema => {
            let res = match session {
                Some(sess) => Ok(collect_full_schema(sess).0),
                None => Err("no active database session".into()),
            };
            V3WorkerOut::ErSchemaLoaded {
                result: Box::new(res),
            }
        }
    }
}

pub(crate) fn run_benchmark_sync_session(
    session: Option<&dyn DbSession>,
    sql: &str,
    runs: usize,
) -> Result<BenchmarkStats, DbError> {
    let Some(sess) = session else {
        return Err(DbError::Connection("no active database session".into()));
    };
    let n = runs.clamp(1, 25);
    let mut samples = Vec::with_capacity(n);
    for _ in 0..n {
        let t0 = Instant::now();
        sess.execute(sql)?;
        samples.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    Ok(compute_benchmark_stats(&samples))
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
         CREATE TABLE StockLedger (Id INTEGER PRIMARY KEY, InvoiceId INTEGER REFERENCES Invoices(Id), Sku TEXT, Qty INTEGER);
         INSERT INTO StockLedger VALUES
           (10, 1, 'SKU-SERVO-A1', -4),
           (11, 3, 'SKU-PLC-M4', -2);
         CREATE VIEW vw_PostedInvoices AS SELECT Id, Code, Branch, Amount FROM Invoices WHERE Status = 'POSTED';",
    )?;
    Ok(session)
}

pub(crate) fn sample_mssql_sps() -> Vec<ProgrammableObject> {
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

pub(crate) fn sample_dependencies() -> Vec<ObjectDependency> {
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

pub(crate) fn handle_test_connection(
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

pub(crate) fn wake_ui(waker: &Arc<Mutex<Option<zero_ui::UiWaker>>>) {
    let guard = waker.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(ref w) = *guard {
        w.wake();
    }
}
