use super::query_pool_lane::spawn_tab_lane;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use zbase_core::{
    ConnectionProfile, DbKind, QueryCancelHandle, QueryOutput, RuntimeSecret, VirtualGridSource,
};
use zbase_plan::ExecutionPlanReport;
use zero_concurrency::{channel, DedicatedWorker, ZeroReceiver, ZeroSender};
use zero_ui::UiWaker;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TxOpKind {
    Begin,
    Commit,
    Rollback,
}

impl TxOpKind {
    pub fn sql_for(self, kind: DbKind) -> &'static str {
        match self {
            Self::Begin => match kind {
                DbKind::Mssql | DbKind::Sqlite => "BEGIN TRANSACTION;",
                _ => "BEGIN;",
            },
            Self::Commit => "COMMIT;",
            Self::Rollback => "ROLLBACK;",
        }
    }
}

pub enum TabRequest {
    ExecuteSql {
        gen_token: u64,
        sql: String,
        timeout_secs: Option<u64>,
        auto_begin_tx: bool,
        override_target: Option<Box<(ConnectionProfile, RuntimeSecret)>>,
    },
    ExplainPlan {
        gen_token: u64,
        sql: String,
        actual: bool,
    },
    TxOp {
        gen_token: u64,
        op: TxOpKind,
    },
    Shutdown,
}

pub enum PoolResponse {
    QueryDone {
        gen_token: u64,
        tab_id: u64,
        output: QueryOutput,
    },
    StreamProgress {
        gen_token: u64,
        tab_id: u64,
        source: VirtualGridSource,
        elapsed_ms: u64,
    },
    StreamFinished {
        gen_token: u64,
        tab_id: u64,
        source: Option<VirtualGridSource>,
        output: QueryOutput,
    },
    QueryFailed {
        gen_token: u64,
        tab_id: u64,
        error: String,
    },
    PlanDone {
        gen_token: u64,
        tab_id: u64,
        actual: bool,
        result: Box<Result<(QueryOutput, ExecutionPlanReport), String>>,
    },
    TxAck {
        gen_token: u64,
        tab_id: u64,
        op: TxOpKind,
        result: Result<(), String>,
    },
}

pub(crate) struct TabLane {
    pub(crate) worker: DedicatedWorker<TabRequest>,
    pub(crate) cancel: Arc<Mutex<Option<QueryCancelHandle>>>,
    pub(crate) auth_sig: String,
}

pub struct QueryPool {
    lanes: HashMap<u64, TabLane>,
    tx: ZeroSender<PoolResponse>,
    rx: ZeroReceiver<PoolResponse>,
    waker: Arc<Mutex<Option<UiWaker>>>,
    active_auth: Option<(ConnectionProfile, RuntimeSecret)>,
    gen_token: u64,
}

impl Default for QueryPool {
    fn default() -> Self {
        Self::new()
    }
}

impl QueryPool {
    pub fn new() -> Self {
        let (tx, rx) = channel::<PoolResponse>(128);
        Self {
            lanes: HashMap::new(),
            tx,
            rx,
            waker: Arc::new(Mutex::new(None)),
            active_auth: None,
            gen_token: 0,
        }
    }

    pub fn attach_waker(&self, waker: UiWaker) {
        let mut guard = self.waker.lock().unwrap_or_else(|e| e.into_inner());
        *guard = Some(waker);
    }

    pub fn can_pool_active(&self) -> bool {
        let Some((ref profile, _)) = self.active_auth else {
            return false;
        };
        !(profile.kind == DbKind::Sqlite && profile.host.trim() == ":memory:")
    }

    pub fn set_active_auth(&mut self, gen_token: u64, auth: Option<(ConnectionProfile, RuntimeSecret)>) {
        self.shutdown_all();
        self.gen_token = gen_token;
        self.active_auth = auth;
    }

    pub fn update_active_database(&mut self, gen_token: u64, database: &str) {
        self.shutdown_all();
        self.gen_token = gen_token;
        if let Some((ref mut prof, _)) = self.active_auth {
            prof.database = database.to_string();
        }
    }

    pub fn shutdown_all(&mut self) {
        for (_, lane) in self.lanes.drain() {
            let _ = lane.worker.send(TabRequest::Shutdown);
        }
    }

    pub fn close_tab(&mut self, tab_id: u64) {
        if let Some(lane) = self.lanes.remove(&tab_id) {
            if let Ok(guard) = lane.cancel.lock() {
                if let Some(ref handle) = *guard {
                    handle.cancel();
                }
            }
            let _ = lane.worker.send(TabRequest::Shutdown);
        }
    }

    pub fn cancel_tab(&self, tab_id: u64) -> bool {
        let Some(lane) = self.lanes.get(&tab_id) else {
            return false;
        };
        let guard = lane.cancel.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ref handle) = *guard {
            handle.cancel();
            true
        } else {
            false
        }
    }

    pub fn dispatch_execute(
        &mut self,
        tab_id: u64,
        sql: String,
        timeout_secs: Option<u64>,
        auto_begin_tx: bool,
        override_target: Option<(ConnectionProfile, RuntimeSecret)>,
    ) -> bool {
        let target = override_target.as_ref().or(self.active_auth.as_ref());
        let Some((prof, sec)) = target.cloned() else {
            return false;
        };
        if prof.kind == DbKind::Sqlite && prof.host.trim() == ":memory:" && override_target.is_none()
        {
            return false;
        }
        let gen_token = self.gen_token;
        let boxed_override = override_target.map(Box::new);
        if let Some(lane) = self.ensure_lane(tab_id, prof, sec) {
            let _ = lane.worker.send(TabRequest::ExecuteSql {
                gen_token,
                sql,
                timeout_secs,
                auto_begin_tx,
                override_target: boxed_override,
            });
            return true;
        }
        false
    }

    pub fn dispatch_plan(&mut self, tab_id: u64, sql: String, actual: bool) -> bool {
        if !self.can_pool_active() {
            return false;
        }
        let Some((prof, sec)) = self.active_auth.clone() else {
            return false;
        };
        let gen_token = self.gen_token;
        if let Some(lane) = self.ensure_lane(tab_id, prof, sec) {
            let _ = lane.worker.send(TabRequest::ExplainPlan {
                gen_token,
                sql,
                actual,
            });
            return true;
        }
        false
    }

    pub fn dispatch_tx_op(&mut self, tab_id: u64, op: TxOpKind) -> bool {
        if !self.can_pool_active() {
            return false;
        }
        let Some((prof, sec)) = self.active_auth.clone() else {
            return false;
        };
        let gen_token = self.gen_token;
        if let Some(lane) = self.ensure_lane(tab_id, prof, sec) {
            let _ = lane.worker.send(TabRequest::TxOp { gen_token, op });
            return true;
        }
        false
    }

    pub fn drain_responses(&self) -> Vec<PoolResponse> {
        let mut out = Vec::new();
        while let Ok(resp) = self.rx.try_recv() {
            out.push(resp);
        }
        out
    }

    fn ensure_lane(
        &mut self,
        tab_id: u64,
        profile: ConnectionProfile,
        secret: RuntimeSecret,
    ) -> Option<&TabLane> {
        let sig = format!("{}:{}:{}", profile.id, profile.database, profile.host);
        let needs_recreate = self
            .lanes
            .get(&tab_id)
            .is_none_or(|l| l.auth_sig != sig);
        if needs_recreate {
            if let Some(old) = self.lanes.remove(&tab_id) {
                let _ = old.worker.send(TabRequest::Shutdown);
            }
            let lane = spawn_tab_lane(
                tab_id,
                profile,
                secret,
                sig,
                self.tx.clone(),
                Arc::clone(&self.waker),
            );
            self.lanes.insert(tab_id, lane);
        }
        self.lanes.get(&tab_id)
    }
}
