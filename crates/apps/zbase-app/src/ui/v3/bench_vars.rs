use crate::app::command::AppCommand;
use crate::app::state::ActiveOverlay;
use crate::app::ZBaseApp;
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_button_secondary, z_card, z_empty_state,
    z_error_state, z_kpi_card, z_skeleton_rows, z_sparkline_auto, z_status_pill,
    z_text_input_state, Element, StatusTone, UiContext,
};

pub fn view_sql_vars_bar(app: &ZBaseApp, ctx: &UiContext) -> Option<Element> {
    if !app.v2.v3.sql_vars.open {
        return None;
    }
    let t = &ctx.theme;
    let v3 = app.tr_v3();

    let mut bar = row()
        .w_full()
        .p(6.0)
        .gap(8.0)
        .rounded(6.0)
        .bg(t.bg_card)
        .border(1.0, t.border_subtle)
        .items_center()
        .child(z_status_pill(v3.sql_vars_btn, StatusTone::Info, t));

    if app.v2.v3.sql_vars.entries.is_empty() {
        bar = bar.child(
            text("Use @var, :var, or {{var}} in SQL")
                .font_size(11.5)
                .color(t.text_muted),
        );
    } else {
        for (idx, entry) in app.v2.v3.sql_vars.entries.iter().take(6).enumerate() {
            bar = bar.child(
                row()
                    .gap(4.0)
                    .items_center()
                    .child(text(&entry.name).font_size(11.5).mono().bold().color(t.primary_accent))
                    .child(box_el().w(108.0).child(z_text_input_state(
                        &entry.input,
                        "value...",
                        AppCommand::FocusSqlVar(idx).to_id(),
                        t,
                    ))),
            );
        }
    }

    Some(
        bar.child(spacer())
            .child(z_button_ghost("×", AppCommand::ToggleSqlVarsBar.to_id(), t)),
    )
}

pub fn view_benchmark_modal(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    if !matches!(app.overlay, ActiveOverlay::BenchmarkModal) {
        return box_el();
    }
    let v3 = app.tr_v3();
    let bench = &app.v2.v3.benchmark;

    let body = if bench.running {
        z_skeleton_rows(4, t)
    } else if let Some(ref err) = bench.error {
        z_error_state(
            v3.benchmark_title,
            err,
            Some((v3.rerun_5x, AppCommand::RunBenchmark(5).to_id())),
            t,
        )
    } else if let Some(ref st) = bench.stats {
        let kpis = row()
            .w_full()
            .gap(8.0)
            .child(z_kpi_card(
                "Min",
                &format!("{:.2} ms", st.min_ms),
                &format!("{}x", st.runs),
                StatusTone::Success,
                t,
            ))
            .child(z_kpi_card(
                "P50",
                &format!("{:.2} ms", st.p50_ms),
                &format!("avg {:.2} ms", st.avg_ms),
                StatusTone::Info,
                t,
            ))
            .child(z_kpi_card(
                "P95",
                &format!("{:.2} ms", st.p95_ms),
                "p95",
                StatusTone::Warning,
                t,
            ))
            .child(z_kpi_card(
                "Max",
                &format!("{:.2} ms", st.max_ms),
                "peak",
                StatusTone::Neutral,
                t,
            ));

        let chart = z_card(Some("Latency Trend (ms)"), None, t).child(z_sparkline_auto(
            st.samples_ms.clone(),
            92.0,
            t.primary_accent,
            true,
            t,
        ));

        col().w_full().gap(10.0).child(kpis).child(chart)
    } else {
        z_empty_state(v3.benchmark_title, "No benchmark samples yet.", None, t)
    };

    let modal = col()
        .w(680.0)
        .p(16.0)
        .gap(12.0)
        .rounded(12.0)
        .bg(t.bg_card)
        .border(1.0, t.border_default)
        .elevation_overlay(t.is_dark)
        .stop_pointer()
        .focus_trap()
        .child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(text(v3.benchmark_title).font_size(14.5).bold().color(t.text_primary))
                .child(spacer())
                .child(z_button_secondary(
                    v3.rerun_5x,
                    AppCommand::RunBenchmark(5).to_id(),
                    t,
                ))
                .child(z_button_secondary(
                    v3.rerun_10x,
                    AppCommand::RunBenchmark(10).to_id(),
                    t,
                ))
                .child(z_button_ghost("Esc", AppCommand::CloseOverlay.to_id(), t)),
        )
        .child(body);

    box_el()
        .absolute()
        .top(0.0)
        .left(0.0)
        .fill()
        .z_index(92)
        .items_center()
        .stop_pointer()
        .on_click(AppCommand::CloseOverlay.to_id())
        .child(box_el().h(72.0))
        .child(modal)
}
