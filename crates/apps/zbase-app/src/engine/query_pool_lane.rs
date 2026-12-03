use super::diff_worker::{open_session, wake_ui};
use super::plan_worker::analyze_session_plan;
use super::query_pool::{PoolResponse, TabLane, TabRequest, TxOpKind};
use super::worker::WorkerResponse;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use zbase_core::{ConnectionProfile, DbSession, QueryCancelHandle, RuntimeSecret};
use zero_concurrency::{channel, DedicatedWorker, WorkerMode, ZeroSender};
use zero_ui::UiWaker;

fn ensure_open_session(
    session: &mut Option<Box<dyn DbSession>>,
    profile: &ConnectionProfile,
    secret: &RuntimeSecret,
) -> Result<(), String> {
    if session.is_none() {
        *session = Some(open_session(profile, secret).map_err(|e| e.to_string())?);
    }
    Ok(())
}

fn rollback_if_open(session: &Option<Box<dyn DbSession>>, tx_open: &AtomicBool) {
    if tx_open.swap(false, Ordering::SeqCst) {
        if let Some(ref sess) = session {
            let _ = sess.execute(TxOpKind::Rollback.sql_for(sess.profile().kind));
        }
    }
}

pub(crate) fn spawn_tab_lane(
    tab_id: u64,
    profile: ConnectionProfile,
    secret: RuntimeSecret,
    auth_sig: String,
    out_tx: ZeroSender<PoolResponse>,
    waker: Arc<Mutex<Option<UiWaker>>>,
) -> TabLane {
    let cancel: Arc<Mutex<Option<QueryCancelHandle>>> = Arc::new(Mutex::new(None));
    let cancel_bg = Arc::clone(&cancel);
    let tx_open = Arc::new(AtomicBool::new(false));
    let tx_open_bg = Arc::clone(&tx_open);
    let mut session: Option<Box<dyn DbSession>> = None;
    let mut active_profile = profile;
    let mut active_secret = secret;
    let (bridge_tx, bridge_rx) = channel::<WorkerResponse>(32);

    let worker = DedicatedWorker::spawn(
        &format!("zbase-tab-{tab_id}"),
        16,
        WorkerMode::Fifo,
        move |req| match req {
            TabRequest::Shutdown => {
                rollback_if_open(&session, &tx_open_bg);
                session = None;
            }
            TabRequest::TxOp { gen_token, op } => {
                let result = match ensure_open_session(&mut session, &active_profile, &active_secret) {
                    Err(err) => Err(err),
                    Ok(()) => match session.as_deref() {
                        Some(sess) => {
                            let sql = op.sql_for(sess.profile().kind);
                            let res = sess.execute(sql).map(|_| ()).map_err(|e| e.to_string());
                            if res.is_ok() {
                                tx_open_bg.store(op == TxOpKind::Begin, Ordering::SeqCst);
                            }
                            res
                        }
                        None => Err("failed to open tab database session".into()),
                    },
                };
                let _ = out_tx.send(PoolResponse::TxAck {
                    gen_token,
                    tab_id,
                    op,
                    result,
                });
                wake_ui(&waker);
            }
            TabRequest::ExplainPlan {
                gen_token,
                sql,
                actual,
            } => {
                let res = match ensure_open_session(&mut session, &active_profile, &active_secret) {
                    Err(err) => Err(err),
                    Ok(()) => match session.as_deref() {
                        Some(sess) => {
                            analyze_session_plan(sess, &sql, actual).map_err(|e| e.to_string())
                        }
                        None => Err("failed to open tab database session".into()),
                    },
                };
                let _ = out_tx.send(PoolResponse::PlanDone {
                    gen_token,
                    tab_id,
                    actual,
                    result: Box::new(res),
                });
                wake_ui(&waker);
            }
            TabRequest::ExecuteSql {
                gen_token,
                sql,
                timeout_secs,
                auto_begin_tx,
                override_target,
            } => {
                if let Some(boxed) = override_target {
                    let (ov_p, ov_s) = *boxed;
                    let same = ov_p.id == active_profile.id && ov_p.database == active_profile.database;
                    if !same {
                        rollback_if_open(&session, &tx_open_bg);
                        session = None;
                        active_profile = ov_p;
                        active_secret = ov_s;
                    }
                }
                if let Err(err) = ensure_open_session(&mut session, &active_profile, &active_secret) {
                    let _ = out_tx.send(PoolResponse::QueryFailed {
                        gen_token,
                        tab_id,
                        error: err,
                    });
                    wake_ui(&waker);
                    return;
                }
                if auto_begin_tx && !tx_open_bg.load(Ordering::SeqCst) {
                    if let Some(ref sess) = session {
                        let begin_sql = TxOpKind::Begin.sql_for(sess.profile().kind);
                        if let Err(err) = sess.execute(begin_sql) {
                            let _ = out_tx.send(PoolResponse::QueryFailed {
                                gen_token,
                                tab_id,
                                error: format!("Auto-BEGIN failed: {err}"),
                            });
                            wake_ui(&waker);
                            return;
                        }
                        tx_open_bg.store(true, Ordering::SeqCst);
                    }
                }

                let final_resp = super::virtual_worker::handle_execute_streaming_with_cancel(
                    gen_token,
                    0,
                    &sql,
                    timeout_secs,
                    session.as_deref(),
                    &cancel_bg,
                    &bridge_tx,
                    &waker,
                );
                while let Ok(stream_msg) = bridge_rx.try_recv() {
                    if let WorkerResponse::StreamProgress {
                        gen_token,
                        source,
                        elapsed_ms,
                        ..
                    } = stream_msg
                    {
                        let _ = out_tx.send(PoolResponse::StreamProgress {
                            gen_token,
                            tab_id,
                            source,
                            elapsed_ms,
                        });
                    }
                }
                let mapped = match final_resp {
                    WorkerResponse::QueryDone {
                        gen_token, output, ..
                    } => PoolResponse::QueryDone {
                        gen_token,
                        tab_id,
                        output,
                    },
                    WorkerResponse::StreamFinished {
                        gen_token,
                        source,
                        output,
                        ..
                    } => PoolResponse::StreamFinished {
                        gen_token,
                        tab_id,
                        source,
                        output,
                    },
                    WorkerResponse::QueryFailed {
                        gen_token, error, ..
                    } => PoolResponse::QueryFailed {
                        gen_token,
                        tab_id,
                        error,
                    },
                    _ => return,
                };
                let _ = out_tx.send(mapped);
                wake_ui(&waker);
            }
        },
    );

    TabLane {
        worker,
        cancel,
        auth_sig,
    }
}
