use crate::app::command::AppCommand;
use crate::app::ZBaseApp;
use std::time::Instant;
use zero_ui::{
    DrawList, Rect, SimpleTextMeasurer, TextMeasurer, UiContext, UiTree, ZApplication, ZTheme,
};

struct CountingMeasurer {
    inner: SimpleTextMeasurer,
    calls: usize,
}

impl CountingMeasurer {
    fn new() -> Self {
        Self {
            inner: SimpleTextMeasurer,
            calls: 0,
        }
    }
}

impl TextMeasurer for CountingMeasurer {
    fn measure(
        &mut self,
        text: &str,
        font_size: f32,
        bold: bool,
        mono: bool,
        max_width: Option<f32>,
    ) -> (f32, f32) {
        self.calls += 1;
        self.inner.measure(text, font_size, bold, mono, max_width)
    }
}

struct Stats {
    median_us: f64,
    mean_us: f64,
    p95_us: f64,
}

fn summarize(samples_us: &mut [f64]) -> Stats {
    samples_us.sort_by(|a, b| a.total_cmp(b));
    let n = samples_us.len();
    let median_us = if n == 0 {
        0.0
    } else if n % 2 == 1 {
        samples_us[n / 2]
    } else {
        (samples_us[n / 2 - 1] + samples_us[n / 2]) * 0.5
    };
    let mean_us = if n == 0 {
        0.0
    } else {
        samples_us.iter().sum::<f64>() / n as f64
    };
    let p95_idx = ((n as f64) * 0.95).floor() as usize;
    let p95_us = samples_us.get(p95_idx.min(n.saturating_sub(1))).copied().unwrap_or(0.0);
    Stats {
        median_us,
        mean_us,
        p95_us,
    }
}

fn measure_cold(app: &ZBaseApp, ctx: &UiContext, w: f32, h: f32, warmup: usize, iters: usize, label: &str) {
    let mut layout_samples = Vec::with_capacity(iters);
    let mut collect_samples = Vec::with_capacity(iters);
    let mut total_measures = 0usize;
    let mut last_nodes = 0usize;
    let mut last_quads = 0usize;
    let mut last_texts = 0usize;
    let mut draw_list = DrawList::default();

    for i in 0..(warmup + iters) {
        let mut tree = UiTree::new();
        let mut measurer = CountingMeasurer::new();
        let root = app.view(ctx);

        let t0 = Instant::now();
        tree.build_and_layout(root, w, h, &mut measurer);
        let layout_us = t0.elapsed().as_secs_f64() * 1_000_000.0;

        let t1 = Instant::now();
        tree.collect_draw_list(Rect::new(0.0, 0.0, w, h), None, true, &mut draw_list);
        let collect_us = t1.elapsed().as_secs_f64() * 1_000_000.0;

        if i >= warmup {
            layout_samples.push(layout_us);
            collect_samples.push(collect_us);
            total_measures += measurer.calls;
            last_nodes = tree.node_count();
            last_quads = draw_list.quads.len();
            last_texts = draw_list.texts.len();
        }
    }

    let ls = summarize(&mut layout_samples);
    let cs = summarize(&mut collect_samples);
    let m_per = total_measures as f64 / iters as f64;
    println!(
        "{label}: layout median={:.2}us mean={:.2}us p95={:.2}us | collect median={:.2}us | nodes={last_nodes} quads={last_quads} texts={last_texts} measures={m_per:.1}",
        ls.median_us, ls.mean_us, ls.p95_us, cs.median_us
    );
}

fn measure_reuse(
    app: &ZBaseApp,
    ctx: &UiContext,
    vp_a: (f32, f32),
    vp_b: (f32, f32),
    counts: (usize, usize),
    label: &str,
) {
    let (w1, h1) = vp_a;
    let (w2, h2) = vp_b;
    let (warmup, iters) = counts;
    let mut tree = UiTree::new();
    let mut measurer = CountingMeasurer::new();
    let mut draw_list = DrawList::default();
    let mut layout_samples = Vec::with_capacity(iters);
    let mut collect_samples = Vec::with_capacity(iters);
    let mut total_measures = 0usize;
    let mut last_skipped = 0usize;
    let mut last_partial = 0usize;
    let mut last_nodes = 0usize;

    for i in 0..(warmup + iters) {
        let (w, h) = if i % 2 == 0 { (w1, h1) } else { (w2, h2) };
        let root = app.view(ctx);
        let before_calls = measurer.calls;

        let t0 = Instant::now();
        tree.build_and_layout(root, w, h, &mut measurer);
        let layout_us = t0.elapsed().as_secs_f64() * 1_000_000.0;

        let t1 = Instant::now();
        tree.collect_draw_list(Rect::new(0.0, 0.0, w, h), None, true, &mut draw_list);
        let collect_us = t1.elapsed().as_secs_f64() * 1_000_000.0;

        let calls = measurer.calls - before_calls;
        if i >= warmup {
            layout_samples.push(layout_us);
            collect_samples.push(collect_us);
            total_measures += calls;
            let stats = tree.last_reconcile_stats();
            if stats.layout_skipped {
                last_skipped += 1;
            }
            last_partial += stats.partial_relayouts;
            last_nodes = tree.node_count();
        }
    }

    let ls = summarize(&mut layout_samples);
    let cs = summarize(&mut collect_samples);
    let m_per = total_measures as f64 / iters as f64;
    println!(
        "{label}: layout median={:.2}us mean={:.2}us p95={:.2}us | collect median={:.2}us | nodes={last_nodes} measures={m_per:.1} skipped={last_skipped}/{iters} partial={last_partial}",
        ls.median_us, ls.mean_us, ls.p95_us, cs.median_us
    );
}

#[test]
#[ignore]
fn bench_zbase_layout_engine() {
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);

    measure_cold(&app, &ctx, 1360.0, 840.0, 20, 200, "workbench_cold_1360x840");
    measure_reuse(
        &app,
        &ctx,
        (1360.0, 840.0),
        (1520.0, 920.0),
        (20, 200),
        "workbench_resize_relayout",
    );
    measure_reuse(
        &app,
        &ctx,
        (1360.0, 840.0),
        (1360.0, 840.0),
        (20, 200),
        "workbench_steady_state",
    );

    app.dispatch(AppCommand::OpenErDiagramModal, &mut ctx);
    measure_cold(&app, &ctx, 1360.0, 840.0, 20, 150, "erd_modal_cold_1360x840");
    measure_reuse(
        &app,
        &ctx,
        (1360.0, 840.0),
        (1520.0, 920.0),
        (20, 150),
        "erd_modal_resize_relayout",
    );
}

enum LegacyCol {
    Int64(Vec<Option<i64>>),
    Float64(Vec<Option<f64>>),
    Text(Vec<Option<String>>),
}

fn legacy_heap_bytes(cols: &[LegacyCol]) -> usize {
    let mut bytes = 0usize;
    for col in cols {
        match col {
            LegacyCol::Int64(v) => bytes += v.capacity() * std::mem::size_of::<Option<i64>>(),
            LegacyCol::Float64(v) => bytes += v.capacity() * std::mem::size_of::<Option<f64>>(),
            LegacyCol::Text(v) => {
                bytes += v.capacity() * std::mem::size_of::<Option<String>>();
                for s in v.iter().flatten() {
                    // Allocator metadata (~16B) + heap string capacity on 64-bit Windows
                    bytes += s.capacity() + 16;
                }
            }
        }
    }
    bytes
}

fn contains_ascii_ci_bench(haystack: &str, needle_lower: &str) -> bool {
    let h = haystack.as_bytes();
    let n = needle_lower.as_bytes();
    if n.is_empty() {
        return true;
    }
    if n.len() > h.len() {
        return false;
    }
    h.windows(n.len())
        .any(|w| w.iter().zip(n).all(|(a, b)| a.to_ascii_lowercase() == *b))
}

fn run_grid_scale_case(rows: usize) {
    use crate::app::state::{QueryExecState, ResultTabView};
    use zbase_core::{
        compute_quick_column_stats, contains_ascii_ci, ColumnData, ColumnSchema, ColumnType,
        Float64Column, Int64Column, QueryOutput, ResultSet, TextColumn,
    };

    let mut c0 = Int64Column::with_capacity(rows);
    let mut c1 = Int64Column::with_capacity(rows);
    let mut c2 = Int64Column::with_capacity(rows);
    let mut c3 = Float64Column::with_capacity(rows);
    let mut c4 = Float64Column::with_capacity(rows);
    let mut t5 = TextColumn::with_capacity(rows, 16);
    let mut t6 = TextColumn::with_capacity(rows, 20);
    let mut t7 = TextColumn::with_capacity(rows, 24);
    let mut t8 = TextColumn::with_capacity(rows, 24);
    let mut t9 = TextColumn::with_capacity(rows, 24);

    let mut leg0 = Vec::with_capacity(rows);
    let mut leg1 = Vec::with_capacity(rows);
    let mut leg2 = Vec::with_capacity(rows);
    let mut leg3 = Vec::with_capacity(rows);
    let mut leg4 = Vec::with_capacity(rows);
    let mut leg5 = Vec::with_capacity(rows);
    let mut leg6 = Vec::with_capacity(rows);
    let mut leg7 = Vec::with_capacity(rows);
    let mut leg8 = Vec::with_capacity(rows);
    let mut leg9 = Vec::with_capacity(rows);

    for r in 0..rows {
        let is_null = r % 20 == 19;
        let v_id = (r + 1) as i64;
        let v_qty = ((r * 7) % 500) as i64;
        let v_cust = ((r * 13) % 10_000) as i64;
        let v_amt = (r % 9000) as f64 * 1.25 + 10.5;
        let v_tax = v_amt * 0.1;
        let s5 = format!("INV-{:07}", r);
        let s6 = format!("2026-12-{:02} 10:15:{:02}", (r % 28) + 1, r % 60);
        let s7 = format!("Kho Ha Noi khu vuc #{:03}", r % 120);
        let s8 = if r % 17 == 0 {
            format!("Cong ty Co phan Phan mem Z-{:03}", r % 50)
        } else {
            format!("Don hang thuong mai dien tu #{r}")
        };
        let s9 = format!("APPROVED_BATCH_{:04}_OK", r % 250);

        c0.push(Some(v_id));
        leg0.push(Some(v_id));
        if is_null {
            c1.push(None);
            c2.push(None);
            c3.push(None);
            c4.push(None);
            t5.push_str(None);
            t6.push_str(None);
            t7.push_str(None);
            t8.push_str(None);
            t9.push_str(None);
            leg1.push(None);
            leg2.push(None);
            leg3.push(None);
            leg4.push(None);
            leg5.push(None);
            leg6.push(None);
            leg7.push(None);
            leg8.push(None);
            leg9.push(None);
        } else {
            c1.push(Some(v_qty));
            c2.push(Some(v_cust));
            c3.push(Some(v_amt));
            c4.push(Some(v_tax));
            t5.push_str(Some(&s5));
            t6.push_str(Some(&s6));
            t7.push_str(Some(&s7));
            t8.push_str(Some(&s8));
            t9.push_str(Some(&s9));
            leg1.push(Some(v_qty));
            leg2.push(Some(v_cust));
            leg3.push(Some(v_amt));
            leg4.push(Some(v_tax));
            leg5.push(Some(s5));
            leg6.push(Some(s6));
            leg7.push(Some(s7));
            leg8.push(Some(s8));
            leg9.push(Some(s9));
        }
    }

    let leg_cols = vec![
        LegacyCol::Int64(leg0),
        LegacyCol::Int64(leg1),
        LegacyCol::Int64(leg2),
        LegacyCol::Float64(leg3),
        LegacyCol::Float64(leg4),
        LegacyCol::Text(leg5),
        LegacyCol::Text(leg6),
        LegacyCol::Text(leg7),
        LegacyCol::Text(leg8),
        LegacyCol::Text(leg9),
    ];
    let old_rs_bytes = legacy_heap_bytes(&leg_cols);
    let old_idx_bytes = rows * std::mem::size_of::<usize>() * 2;

    let mut rs = ResultSet {
        columns: vec![
            ColumnSchema { name: "Id".into(), col_type: ColumnType::Int64 },
            ColumnSchema { name: "Qty".into(), col_type: ColumnType::Int64 },
            ColumnSchema { name: "CustomerId".into(), col_type: ColumnType::Int64 },
            ColumnSchema { name: "Amount".into(), col_type: ColumnType::Float64 },
            ColumnSchema { name: "Tax".into(), col_type: ColumnType::Float64 },
            ColumnSchema { name: "Code".into(), col_type: ColumnType::Text },
            ColumnSchema { name: "CreatedAt".into(), col_type: ColumnType::Text },
            ColumnSchema { name: "Warehouse".into(), col_type: ColumnType::Text },
            ColumnSchema { name: "CustomerName".into(), col_type: ColumnType::Text },
            ColumnSchema { name: "BatchStatus".into(), col_type: ColumnType::Text },
        ],
        data: vec![
            ColumnData::Int64(c0),
            ColumnData::Int64(c1),
            ColumnData::Int64(c2),
            ColumnData::Float64(c3),
            ColumnData::Float64(c4),
            ColumnData::Text(t5),
            ColumnData::Text(t6),
            ColumnData::Text(t7),
            ColumnData::Text(t8),
            ColumnData::Text(t9),
        ],
    };
    rs.shrink_to_fit();
    let new_rs_bytes = rs.estimated_heap_bytes();
    let new_idx_bytes = rows * std::mem::size_of::<u32>() * 2;

    // 1. Filter benchmark (old format_cell_single_line vs new row_matches_ascii_ci)
    let needle = "phan mem z";
    let iters = if rows <= 50_000 { 10 } else { 3 };
    let mut old_filter_ms = Vec::with_capacity(iters);
    let mut new_filter_ms = Vec::with_capacity(iters);
    let mut old_hits = 0usize;
    let mut new_hits = 0usize;
    for _ in 0..iters {
        let t0 = Instant::now();
        let matched_old: Vec<usize> = (0..rows)
            .filter(|&r| {
                (0..rs.column_count()).any(|c| {
                    if rs.is_null(r, c) {
                        "null".contains(needle)
                    } else {
                        let s = rs.format_cell_single_line(r, c, 240);
                        contains_ascii_ci_bench(&s, needle)
                    }
                })
            })
            .collect();
        old_filter_ms.push(t0.elapsed().as_secs_f64() * 1_000.0);
        old_hits = matched_old.len();

        let t1 = Instant::now();
        let matched_new: Vec<u32> = (0..rows)
            .filter(|&r| rs.row_matches_ascii_ci(r, needle))
            .map(|r| r as u32)
            .collect();
        new_filter_ms.push(t1.elapsed().as_secs_f64() * 1_000.0);
        new_hits = matched_new.len();
    }
    assert_eq!(old_hits, new_hits);

    // 2. Quick stats scan (old Vec clone + sum vs new zero-alloc scan) + frame cost when cached
    let mut old_stats_ms = Vec::with_capacity(iters);
    let mut new_stats_ms = Vec::with_capacity(iters);
    for _ in 0..iters {
        let t0 = Instant::now();
        let indices: Vec<usize> = (0..rows).collect();
        let mut sum = 0.0f64;
        for r in indices {
            if let Some(v) = rs.data[3].get_f64(r) {
                sum += v;
            }
        }
        std::hint::black_box(sum);
        old_stats_ms.push(t0.elapsed().as_secs_f64() * 1_000.0);

        let t1 = Instant::now();
        let st = compute_quick_column_stats(&rs, 3, None);
        std::hint::black_box(st);
        new_stats_ms.push(t1.elapsed().as_secs_f64() * 1_000.0);
    }

    // 3. Sort Int64 & Text
    let t_si = Instant::now();
    let si = rs.sorted_row_indices(1, true);
    let sort_int_ms = t_si.elapsed().as_secs_f64() * 1_000.0;
    std::hint::black_box(si.len());

    let t_st = Instant::now();
    let st = rs.sorted_row_indices(8, true);
    let sort_text_ms = t_st.elapsed().as_secs_f64() * 1_000.0;
    std::hint::black_box(st.len());

    // 4. Real ZBaseApp UI frame with selected cell (cached quick stats -> O(1))
    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);
    app.tabs[0].exec_state = QueryExecState::Ready(QueryOutput {
        result_sets: vec![rs],
        messages: Vec::new(),
        affected_rows: rows as u64,
        elapsed_ms: 10,
    });
    app.tabs[0].result_view = ResultTabView::ResultSet(0);
    app.tabs[0].reset_result_view_state();
    app.dispatch(AppCommand::SelectResultCell(0, 3), &mut ctx);

    let mut frame_us = Vec::with_capacity(50);
    let mut dl = DrawList::default();
    for i in 0..60 {
        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        let t0 = Instant::now();
        let root = app.view(&ctx);
        tree.build_and_layout(root, 1360.0, 840.0, &mut measurer);
        tree.collect_draw_list(Rect::new(0.0, 0.0, 1360.0, 840.0), None, true, &mut dl);
        let elapsed_us = t0.elapsed().as_secs_f64() * 1_000_000.0;
        if i >= 10 {
            frame_us.push(elapsed_us);
        }
    }

    let of_med = summarize(&mut old_filter_ms).median_us;
    let nf_med = summarize(&mut new_filter_ms).median_us;
    let os_med = summarize(&mut old_stats_ms).median_us;
    let ns_med = summarize(&mut new_stats_ms).median_us;
    let fr_med = summarize(&mut frame_us).median_us;
    let _ = contains_ascii_ci;

    println!(
        "rows={rows} | RAM_rs: old={:.2}MB new={:.2}MB (-{:.1}%) | RAM_idx(x2): old={:.2}MB new={:.2}MB | filter(hits={new_hits}): old={of_med:.2}ms new={nf_med:.2}ms ({:.2}x) | quick_stats_scan: old={os_med:.2}ms new={ns_med:.2}ms ({:.2}x) | sort_int={sort_int_ms:.2}ms sort_text={sort_text_ms:.2}ms | cached_selected_cell_frame={fr_med:.1}us",
        old_rs_bytes as f64 / (1024.0 * 1024.0),
        new_rs_bytes as f64 / (1024.0 * 1024.0),
        (1.0 - (new_rs_bytes as f64 / old_rs_bytes as f64)) * 100.0,
        old_idx_bytes as f64 / (1024.0 * 1024.0),
        new_idx_bytes as f64 / (1024.0 * 1024.0),
        of_med / nf_med.max(0.001),
        os_med / ns_med.max(0.001),
    );
    drop(leg_cols);
}

#[test]
#[ignore]
fn bench_grid_scale_50k_500k() {
    run_grid_scale_case(50_000);
    run_grid_scale_case(500_000);
}

#[test]
#[ignore]
fn bench_virtual_grid_10m_rows() {
    use std::fmt::Write as _;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;
    use zbase_core::{
        CellDisplay, ColumnData, ColumnSchema, ColumnType, Float64Column, Int64Column, ResultSet,
        SpilledColumnStore, TextColumn, VirtualGridSource, DEFAULT_CHUNK_ROWS, DEFAULT_LRU_CHUNKS,
    };

    const TOTAL_ROWS: usize = 10_000_000;
    const CHUNK_ROWS: usize = DEFAULT_CHUNK_ROWS;
    const REGIONS: [&str; 4] = ["HN-01", "HCM-02", "DN-03", "CT-04"];

    let cols = vec![
        ColumnSchema {
            name: "id".into(),
            col_type: ColumnType::Int64,
        },
        ColumnSchema {
            name: "code".into(),
            col_type: ColumnType::Text,
        },
        ColumnSchema {
            name: "amount".into(),
            col_type: ColumnType::Float64,
        },
        ColumnSchema {
            name: "region".into(),
            col_type: ColumnType::Text,
        },
        ColumnSchema {
            name: "note".into(),
            col_type: ColumnType::Text,
        },
    ];

    let store = Arc::new(
        SpilledColumnStore::create(cols.clone(), DEFAULT_LRU_CHUNKS).expect("create spill store"),
    );
    let spill_path = store.file_path();

    let t_write0 = Instant::now();
    let mut written = 0usize;
    let mut code_buf = String::with_capacity(24);
    let mut note_buf = String::with_capacity(48);

    while written < TOTAL_ROWS {
        let count = (TOTAL_ROWS - written).min(CHUNK_ROWS);
        let mut c0 = Int64Column::with_capacity(count);
        let mut c1 = TextColumn::with_capacity(count, 16);
        let mut c2 = Float64Column::with_capacity(count);
        let mut c3 = TextColumn::with_capacity(count, 8);
        let mut c4 = TextColumn::with_capacity(count, 32);

        for i in 0..count {
            let id = (written + i) as i64;
            c0.push(Some(id));

            code_buf.clear();
            let _ = write!(code_buf, "ORD-{id}");
            c1.push_str(Some(&code_buf));

            if id % 10 == 0 {
                c2.push(None);
            } else {
                c2.push(Some((id as f64) * 1.25));
            }

            c3.push_str(Some(REGIONS[(id as usize) & 3]));

            note_buf.clear();
            let _ = write!(note_buf, "Batch ledger line #{id}");
            c4.push_str(Some(&note_buf));
        }

        let chunk = ResultSet {
            columns: cols.clone(),
            data: vec![
                ColumnData::Int64(c0),
                ColumnData::Text(c1),
                ColumnData::Float64(c2),
                ColumnData::Text(c3),
                ColumnData::Text(c4),
            ],
        };
        store.append_chunk(chunk).expect("append spill chunk");
        written += count;
    }

    let write_ms = t_write0.elapsed().as_secs_f64() * 1000.0;
    let throughput = (TOTAL_ROWS as f64) / (write_ms / 1000.0);
    let disk_mb = (store.disk_bytes() as f64) / (1024.0 * 1024.0);
    let cache_ram_mb = (store.estimated_ram_bytes() as f64) / (1024.0 * 1024.0);

    assert_eq!(store.total_rows(), TOTAL_ROWS as u64);
    assert!(
        store.estimated_ram_bytes() < 64 * 1024 * 1024,
        "LRU cache RAM exceeded 64 MB: {:.2} MB",
        cache_ram_mb
    );

    let t_seek0 = Instant::now();
    let v0 = store.format_cell_single_line(0, 1, 64);
    let v5m = store.format_cell_single_line(5_000_000, 1, 64);
    let v_end = store.format_cell_single_line(9_999_990, 1, 64);
    let seek_ms = t_seek0.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(v0, "ORD-0");
    assert_eq!(v5m, "ORD-5000000");
    assert_eq!(v_end, "ORD-9999990");

    let mut app = ZBaseApp::new();
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);
    let source = VirtualGridSource::Spilled(Arc::clone(&store));
    assert_eq!(source.cell_full(9_999_973, 1).as_deref(), Some("ORD-9999973"));
    if let CellDisplay::Loaded { text, .. } = source.cell_single_line(9_999_973, 1, 64) {
        assert_eq!(text, "ORD-9999973");
    }
    app.tabs[0].virtual_source = Some(source);
    app.tabs[0].scroll_row = 9_999_970;
    app.tabs[0].selected_row = Some(9_999_973);
    app.tabs[0].selected_cell = Some((9_999_973, 1));

    let mut frame_us = Vec::with_capacity(50);
    let mut dl = DrawList::default();
    for i in 0..60 {
        let mut tree = UiTree::new();
        let mut measurer = SimpleTextMeasurer;
        let t0 = Instant::now();
        let root = app.view(&ctx);
        tree.build_and_layout(root, 1360.0, 840.0, &mut measurer);
        tree.collect_draw_list(Rect::new(0.0, 0.0, 1360.0, 840.0), None, true, &mut dl);
        let us = t0.elapsed().as_secs_f64() * 1_000_000.0;
        if i >= 10 {
            frame_us.push(us);
        }
    }
    let frame_stats = summarize(&mut frame_us);

    let cancel = AtomicBool::new(false);
    let t_flt0 = Instant::now();
    let hits = store.filter_streaming("ord-999999", &cancel, 1_000_000);
    let filter_ms = t_flt0.elapsed().as_secs_f64() * 1000.0;
    // Matches ORD-999999 plus ORD-9999990..ORD-9999999 (11 rows total across 10M rows).
    assert_eq!(hits.len(), 11);

    let ram_after_mb = (store.estimated_ram_bytes() as f64) / (1024.0 * 1024.0);
    println!(
        "10M_BENCH | rows={} | chunks={} | write_ms={:.1} | throughput={:.0} rows/s | disk={:.2} MB | cache_ram={:.2} MB | seek_3_spots={:.2} ms | ui_frame_at_9_99M_med={:.1} us (p95={:.1} us) | filter_10M_ms={:.1} ms (hits={})",
        TOTAL_ROWS,
        store.chunk_count(),
        write_ms,
        throughput,
        disk_mb,
        ram_after_mb,
        seek_ms,
        frame_stats.median_us,
        frame_stats.p95_us,
        filter_ms,
        hits.len(),
    );

    drop(app);
    drop(store);
    assert!(
        !spill_path.exists(),
        "spill file {} must be deleted on Drop on Windows",
        spill_path.display()
    );
}
