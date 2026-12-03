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
