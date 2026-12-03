use super::diff_worker::wake_ui;
use super::worker::WorkerResponse;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use zbase_core::{
    build_count_sql, build_paged_select_sql, BoolColumn, BytesColumn, ColumnData, DbSession,
    Float64Column, GridQuickStats, Int64Column, QueryCancelHandle, RemotePagedStore,
    RemoteTableSpec, ResultSet, SpilledColumnStore, TextColumn, VirtualGridSource,
    DEFAULT_CHUNK_MAX_BYTES, DEFAULT_CHUNK_ROWS, DEFAULT_LRU_CHUNKS, DEFAULT_REMOTE_PAGE_SIZE,
    MAX_SPILLED_FILTER_MATCHES, SPILL_THRESHOLD_ROWS,
};
use zero_concurrency::ZeroSender;
use zero_ui::UiWaker;

#[derive(Debug)]
pub enum VirtualComputeKind {
    Filter {
        filtered_rows: Option<Vec<u64>>,
        quick_stats: Option<(usize, Option<GridQuickStats>)>,
    },
    Sort {
        sorted_rows: Option<Vec<u64>>,
    },
}

#[derive(Debug)]
pub struct VirtualComputeResult {
    pub op_seq: u64,
    pub kind: VirtualComputeKind,
}

pub fn spawn_spilled_filter(
    store: Arc<SpilledColumnStore>,
    needle_lower: String,
    selected_col: Option<usize>,
    op_seq: u64,
    cancel: Arc<AtomicBool>,
    tx: std::sync::mpsc::Sender<VirtualComputeResult>,
    waker: UiWaker,
) {
    std::thread::spawn(move || {
        let filtered_rows = if needle_lower.is_empty() {
            None
        } else {
            Some(store.filter_streaming(&needle_lower, &cancel, MAX_SPILLED_FILTER_MATCHES))
        };
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let quick_stats = selected_col.map(|col_idx| {
            let st = store.quick_column_stats_streaming(col_idx, filtered_rows.as_deref(), &cancel);
            (col_idx, st)
        });
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let _ = tx.send(VirtualComputeResult {
            op_seq,
            kind: VirtualComputeKind::Filter {
                filtered_rows,
                quick_stats,
            },
        });
        waker.wake();
    });
}

pub fn spawn_spilled_sort(
    store: Arc<SpilledColumnStore>,
    col_idx: usize,
    asc: bool,
    op_seq: u64,
    cancel: Arc<AtomicBool>,
    tx: std::sync::mpsc::Sender<VirtualComputeResult>,
    waker: UiWaker,
) {
    std::thread::spawn(move || {
        let sorted_rows = store.sort_column_streaming(col_idx, asc, &cancel);
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let _ = tx.send(VirtualComputeResult {
            op_seq,
            kind: VirtualComputeKind::Sort { sorted_rows },
        });
        waker.wake();
    });
}

pub fn spawn_spilled_quick_stats(
    store: Arc<SpilledColumnStore>,
    col_idx: usize,
    row_indices: Option<Vec<u64>>,
    op_seq: u64,
    cancel: Arc<AtomicBool>,
    tx: std::sync::mpsc::Sender<VirtualComputeResult>,
    waker: UiWaker,
) {
    std::thread::spawn(move || {
        let st = store.quick_column_stats_streaming(col_idx, row_indices.as_deref(), &cancel);
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let _ = tx.send(VirtualComputeResult {
            op_seq,
            kind: VirtualComputeKind::Filter {
                filtered_rows: row_indices,
                quick_stats: Some((col_idx, st)),
            },
        });
        waker.wake();
    });
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn handle_execute_streaming_with_cancel(
    gen_token: u64,
    tab_idx: usize,
    sql: &str,
    timeout_secs: Option<u64>,
    session: Option<&dyn DbSession>,
    cancel_slot: &Arc<Mutex<Option<QueryCancelHandle>>>,
    tx: &ZeroSender<WorkerResponse>,
    waker: &Arc<Mutex<Option<UiWaker>>>,
) -> WorkerResponse {
    let Some(sess) = session else {
        return WorkerResponse::QueryFailed {
            gen_token,
            tab_idx,
            error: "no active database session".into(),
        };
    };

    {
        let mut guard = cancel_slot.lock().unwrap_or_else(|e| e.into_inner());
        *guard = sess.cancel_handle();
    }

    let started = Instant::now();
    let mut buffered_chunks: Vec<ResultSet> = Vec::new();
    let mut buffered_rows = 0usize;
    let mut buffered_bytes = 0usize;
    let mut completed_sets: Vec<ResultSet> = Vec::new();
    let mut spill: Option<Arc<SpilledColumnStore>> = None;
    let mut sent_progress = false;

    let res = sess.execute_streaming(sql, timeout_secs, DEFAULT_CHUNK_ROWS, &mut |mut chunk, is_last| {
        chunk.shrink_to_fit();
        if let Some(ref store) = spill {
            if chunk.row_count() > 0 && store.append_chunk(chunk).is_err() {
                return false;
            }
            let _ = tx.send(WorkerResponse::StreamProgress {
                gen_token,
                tab_idx,
                source: VirtualGridSource::Spilled(Arc::clone(store)),
                elapsed_ms: started.elapsed().as_millis() as u64,
            });
            wake_ui(waker);
            return true;
        }

        let new_total = buffered_rows.saturating_add(chunk.row_count());
        let new_bytes = buffered_bytes.saturating_add(chunk.estimated_heap_bytes());
        if new_total > SPILL_THRESHOLD_ROWS || new_bytes > DEFAULT_CHUNK_MAX_BYTES * 8 {
            let cols = buffered_chunks
                .first()
                .map(|c| c.columns.clone())
                .unwrap_or_else(|| chunk.columns.clone());
            match SpilledColumnStore::create(cols, DEFAULT_LRU_CHUNKS) {
                Ok(store) => {
                    for prev in buffered_chunks.drain(..) {
                        let _ = store.append_chunk(prev);
                    }
                    buffered_rows = 0;
                    buffered_bytes = 0;
                    if chunk.row_count() > 0 {
                        let _ = store.append_chunk(chunk);
                    }
                    let arc = Arc::new(store);
                    let _ = tx.send(WorkerResponse::StreamProgress {
                        gen_token,
                        tab_idx,
                        source: VirtualGridSource::Spilled(Arc::clone(&arc)),
                        elapsed_ms: started.elapsed().as_millis() as u64,
                    });
                    wake_ui(waker);
                    spill = Some(arc);
                    sent_progress = true;
                    return true;
                }
                Err(_) => return false,
            }
        }

        if is_last && buffered_chunks.is_empty() {
            completed_sets.push(chunk);
            return true;
        }

        buffered_rows = new_total;
        buffered_bytes = new_bytes;
        buffered_chunks.push(chunk);

        if is_last {
            if !buffered_chunks.is_empty() {
                let merged = merge_result_chunks(std::mem::take(&mut buffered_chunks));
                completed_sets.push(merged);
            }
            buffered_rows = 0;
            buffered_bytes = 0;
        } else if buffered_chunks.len() == 1 {
            // Surface first ~2,000 rows immediately so user sees live progress on big queries.
            let preview = Arc::new(buffered_chunks[0].clone());
            let _ = tx.send(WorkerResponse::StreamProgress {
                gen_token,
                tab_idx,
                source: VirtualGridSource::InMemory(preview),
                elapsed_ms: started.elapsed().as_millis() as u64,
            });
            wake_ui(waker);
            sent_progress = true;
        }
        true
    });

    {
        let mut guard = cancel_slot.lock().unwrap_or_else(|e| e.into_inner());
        *guard = None;
    }

    match res {
        Ok(mut output) => {
            if let Some(store) = spill {
                return WorkerResponse::StreamFinished {
                    gen_token,
                    tab_idx,
                    source: Some(VirtualGridSource::Spilled(store)),
                    output,
                };
            }
            if !buffered_chunks.is_empty() {
                completed_sets.push(merge_result_chunks(buffered_chunks));
            }
            if output.result_sets.is_empty() && !completed_sets.is_empty() {
                output.result_sets = completed_sets;
            }
            if sent_progress {
                WorkerResponse::StreamFinished {
                    gen_token,
                    tab_idx,
                    source: None,
                    output,
                }
            } else {
                WorkerResponse::QueryDone {
                    gen_token,
                    tab_idx,
                    output,
                }
            }
        }
        Err(err) => WorkerResponse::QueryFailed {
            gen_token,
            tab_idx,
            error: err.to_string(),
        },
    }
}

pub(crate) fn open_virtual_table_on_session(
    sess: &dyn DbSession,
    spec: RemoteTableSpec,
) -> Result<VirtualGridSource, String> {
    let count_sql = build_count_sql(&spec, &[], "");
    let count_out = sess
        .execute_with_timeout(&count_sql, Some(30))
        .map_err(|e| e.to_string())?;
    let total_rows = count_out
        .result_sets
        .first()
        .and_then(|rs| {
            let col = rs.data.first()?;
            col.get_i64(0)
                .and_then(|v| u64::try_from(v).ok())
                .or_else(|| rs.format_cell(0, 0).trim().parse::<u64>().ok())
        })
        .unwrap_or(0);

    let page0_sql = build_paged_select_sql(&spec, &[], 0, DEFAULT_REMOTE_PAGE_SIZE, None, "", None);
    let page0_out = sess
        .execute_with_timeout(&page0_sql, Some(30))
        .map_err(|e| e.to_string())?;
    let first_page = page0_out.result_sets.into_iter().next();
    let cols = first_page
        .as_ref()
        .map(|p| p.columns.clone())
        .unwrap_or_default();
    let store = RemotePagedStore::new(spec, cols, total_rows, first_page);
    Ok(VirtualGridSource::RemotePaged(Arc::new(Mutex::new(store))))
}

pub(crate) fn handle_open_virtual_table(
    gen_token: u64,
    tab_idx: usize,
    spec: RemoteTableSpec,
    session: Option<&dyn DbSession>,
) -> WorkerResponse {
    let Some(sess) = session else {
        return WorkerResponse::QueryFailed {
            gen_token,
            tab_idx,
            error: "no active database session".into(),
        };
    };
    match open_virtual_table_on_session(sess, spec) {
        Ok(source) => WorkerResponse::VirtualTableOpened {
            gen_token,
            tab_idx,
            source,
        },
        Err(error) => WorkerResponse::QueryFailed {
            gen_token,
            tab_idx,
            error,
        },
    }
}

pub(crate) fn handle_fetch_virtual_page(
    gen_token: u64,
    tab_idx: usize,
    store: Arc<Mutex<RemotePagedStore>>,
    page_idx: u64,
    requery_total: bool,
    session: Option<&dyn DbSession>,
) -> WorkerResponse {
    let Some(sess) = session else {
        if let Ok(mut guard) = store.lock() {
            guard.clear_in_flight(page_idx);
        }
        return WorkerResponse::VirtualPageFailed {
            gen_token,
            tab_idx,
            page_idx,
            error: "no active database session".into(),
        };
    };

    let (spec, cols, page_size, sort, filter_text, keyset_hint) = {
        let guard = store.lock().unwrap_or_else(|e| e.into_inner());
        (
            guard.spec.clone(),
            guard.columns.clone(),
            guard.page_size,
            guard.sort,
            guard.filter_text.clone(),
            guard.keyset_hint_for_page(page_idx),
        )
    };

    if requery_total {
        let count_sql = build_count_sql(&spec, &cols, &filter_text);
        if let Ok(count_out) = sess.execute_with_timeout(&count_sql, Some(30)) {
            if let Some(rs) = count_out.result_sets.first() {
                let next_total = rs
                    .data
                    .first()
                    .and_then(|c| c.get_i64(0).and_then(|v| u64::try_from(v).ok()))
                    .or_else(|| rs.format_cell(0, 0).trim().parse::<u64>().ok())
                    .unwrap_or(0);
                let mut guard = store.lock().unwrap_or_else(|e| e.into_inner());
                guard.total_rows = next_total;
            }
        }
    }

    let sql = build_paged_select_sql(
        &spec,
        &cols,
        page_idx,
        page_size,
        sort,
        &filter_text,
        keyset_hint.as_deref(),
    );
    match sess.execute_with_timeout(&sql, Some(30)) {
        Ok(mut out) => {
            if let Some(page) = out.result_sets.drain(..).next() {
                let mut guard = store.lock().unwrap_or_else(|e| e.into_inner());
                guard.insert_page(page_idx, page);
            } else if let Ok(mut guard) = store.lock() {
                guard.clear_in_flight(page_idx);
            }
            WorkerResponse::VirtualPageLoaded {
                gen_token,
                tab_idx,
                page_idx,
            }
        }
        Err(err) => {
            if let Ok(mut guard) = store.lock() {
                guard.clear_in_flight(page_idx);
            }
            WorkerResponse::VirtualPageFailed {
                gen_token,
                tab_idx,
                page_idx,
                error: err.to_string(),
            }
        }
    }
}

fn merge_result_chunks(chunks: Vec<ResultSet>) -> ResultSet {
    let Some(first) = chunks.first() else {
        return ResultSet::default();
    };
    if chunks.len() == 1 {
        return chunks.into_iter().next().unwrap_or_default();
    }
    let columns = first.columns.clone();
    let total_rows: usize = chunks.iter().map(ResultSet::row_count).sum();
    let col_count = columns.len();
    let mut data = Vec::with_capacity(col_count);

    for (col_idx, schema) in columns.iter().enumerate() {
        let col_type = chunks
            .first()
            .and_then(|c| c.data.get(col_idx))
            .map(|d| match d {
                ColumnData::Int64(_) => zbase_core::ColumnType::Int64,
                ColumnData::Float64(_) => zbase_core::ColumnType::Float64,
                ColumnData::Bool(_) => zbase_core::ColumnType::Bool,
                ColumnData::Bytes(_) => zbase_core::ColumnType::Bytes,
                ColumnData::Text(_) => zbase_core::ColumnType::Text,
            })
            .unwrap_or(schema.col_type);
        match col_type {
            zbase_core::ColumnType::Int64 => {
                let mut out = Int64Column::with_capacity(total_rows);
                for ch in &chunks {
                    if let Some(col) = ch.data.get(col_idx) {
                        for r in 0..ch.row_count() {
                            out.push(col.get_i64(r));
                        }
                    }
                }
                out.shrink_to_fit();
                data.push(ColumnData::Int64(out));
            }
            zbase_core::ColumnType::Float64 => {
                let mut out = Float64Column::with_capacity(total_rows);
                for ch in &chunks {
                    if let Some(col) = ch.data.get(col_idx) {
                        for r in 0..ch.row_count() {
                            out.push(col.get_f64(r));
                        }
                    }
                }
                out.shrink_to_fit();
                data.push(ColumnData::Float64(out));
            }
            zbase_core::ColumnType::Bool => {
                let mut out = BoolColumn::with_capacity(total_rows);
                for ch in &chunks {
                    if let Some(col) = ch.data.get(col_idx) {
                        for r in 0..ch.row_count() {
                            out.push(col.get_bool(r));
                        }
                    }
                }
                out.shrink_to_fit();
                data.push(ColumnData::Bool(out));
            }
            zbase_core::ColumnType::Bytes => {
                let mut out = BytesColumn::with_capacity(total_rows, 16);
                for ch in &chunks {
                    if let Some(col) = ch.data.get(col_idx) {
                        for r in 0..ch.row_count() {
                            out.push_bytes(col.get_bytes(r));
                        }
                    }
                }
                out.shrink_to_fit();
                data.push(ColumnData::Bytes(out));
            }
            zbase_core::ColumnType::Text | zbase_core::ColumnType::Null => {
                let mut out = TextColumn::with_capacity(total_rows, 16);
                for ch in &chunks {
                    if let Some(col) = ch.data.get(col_idx) {
                        for r in 0..ch.row_count() {
                            if col.is_null(r) {
                                out.push_str(None);
                            } else {
                                out.push_str(Some(ch.format_cell(r, col_idx).as_ref()));
                            }
                        }
                    }
                }
                out.shrink_to_fit();
                data.push(ColumnData::Text(out));
            }
        }
    }

    ResultSet { columns, data }
}
