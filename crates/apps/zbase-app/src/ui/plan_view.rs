use crate::app::command::AppCommand;
use zbase_plan::{
    ExecutionPlanReport, MissingIndexAdvice, PlanDiagnostic, PlanMetricAxis, PlanMode, PlanNode,
    PlanSeverity,
};
use zero_ui::{
    box_el, col, row, spacer, text, z_button_secondary, z_status_pill, z_toggle_button, Color,
    Element, StatusTone, UiContext, ZTheme,
};

const MAX_RENDERED_NODES: usize = 60;
const MAX_RENDERED_DIAGNOSTICS: usize = 6;
const MAX_RENDERED_INDEXES: usize = 3;

/// Renders the analyzed execution plan: KPI strip, axis toggle, missing indexes, diagnostics, and operator tree.
pub fn view_execution_plan(
    plan: &ExecutionPlanReport,
    axis: PlanMetricAxis,
    ctx: &UiContext,
) -> Element {
    let t = &ctx.theme;
    let mut root = col().w_full().flex_1().min_h(0.0).gap(6.0).clip();

    root = root.child(view_kpi_and_axis_bar(plan, axis, t));

    if !plan.missing_indexes.is_empty() {
        root = root.child(view_missing_indexes(&plan.missing_indexes, t));
    }

    if !plan.diagnostics.is_empty() {
        root = root.child(view_diagnostics(&plan.diagnostics, t));
    }

    if !plan.wait_stats.is_empty() || !plan.parameter_diffs.is_empty() {
        root = root.child(view_waits_and_params(plan, t));
    }

    root.child(view_operator_table(plan, axis, t))
}

fn view_kpi_and_axis_bar(plan: &ExecutionPlanReport, axis: PlanMetricAxis, t: &ZTheme) -> Element {
    let (mode_lbl, mode_tone) = match plan.mode {
        PlanMode::Actual => ("ACTUAL", StatusTone::Success),
        PlanMode::Estimated => ("ESTIMATED", StatusTone::Info),
    };
    let elapsed_txt = plan
        .summary
        .total_elapsed_ms
        .map(|v| format!("{v:.1} ms"))
        .unwrap_or_else(|| "--".into());
    let reads_txt = plan
        .summary
        .total_logical_reads
        .map(format_compact_u64)
        .unwrap_or_else(|| "--".into());
    let grant_txt = plan
        .summary
        .memory_grant_kb
        .map(|kb| format!("{kb} KB"))
        .unwrap_or_else(|| "--".into());

    let mut bar = row()
        .w_full()
        .h(30.0)
        .px(8.0)
        .gap(8.0)
        .rounded(4.0)
        .bg(t.bg_card)
        .border(1.0, t.border_subtle)
        .items_center()
        .clip()
        .child(box_el().no_shrink().child(z_status_pill(mode_lbl, mode_tone, t)))
        .child(kpi_chip("Engine", &plan.engine, t))
        .child(kpi_chip("Cost", &format!("{:.3}", plan.summary.total_est_cost), t))
        .child(kpi_chip("Time", &elapsed_txt, t))
        .child(kpi_chip("Reads", &reads_txt, t))
        .child(kpi_chip("Grant", &grant_txt, t))
        .child(spacer());

    for candidate in [
        PlanMetricAxis::CostPct,
        PlanMetricAxis::ExclusiveTimeMs,
        PlanMetricAxis::LogicalReads,
        PlanMetricAxis::RowMismatch,
    ] {
        bar = bar.child(box_el().no_shrink().child(z_toggle_button(
            candidate.label(),
            axis == candidate,
            AppCommand::SetPlanMetricAxis(candidate).to_id(),
            t,
        )));
    }
    bar
}

fn kpi_chip(label: &str, value: &str, t: &ZTheme) -> Element {
    row()
        .gap(4.0)
        .items_center()
        .no_shrink()
        .child(text(label).font_size(10.5).color(t.text_muted))
        .child(text(value).font_size(11.0).bold().mono().color(t.text_primary))
}

fn view_missing_indexes(indexes: &[MissingIndexAdvice], t: &ZTheme) -> Element {
    let mut card = col()
        .w_full()
        .gap(4.0)
        .p(6.0)
        .rounded(4.0)
        .bg(t.bg_card)
        .border(1.0, t.border_subtle);

    for (idx, mi) in indexes.iter().take(MAX_RENDERED_INDEXES).enumerate() {
        let eq = mi.equality_cols.join(", ");
        let inc = if mi.include_cols.is_empty() {
            String::new()
        } else {
            format!(" INCLUDE ({})", mi.include_cols.join(", "))
        };
        let summary = format!("{} | Impact {:.1}% | ON ({eq}){inc}", mi.table, mi.impact_pct);
        card = card.child(
            row()
                .w_full()
                .h(24.0)
                .gap(8.0)
                .items_center()
                .clip()
                .child(
                    box_el()
                        .no_shrink()
                        .child(z_status_pill("MISSING IDX", StatusTone::Warning, t)),
                )
                .child(
                    text(&summary)
                        .flex_1()
                        .min_w(0.0)
                        .h(16.0)
                        .truncate()
                        .mono()
                        .font_size(11.0)
                        .color(t.text_primary),
                )
                .child(box_el().no_shrink().child(z_button_secondary(
                    "Copy DDL",
                    AppCommand::CopyMissingIndexDdl(idx).to_id(),
                    t,
                ))),
        );
    }
    card
}

fn view_diagnostics(findings: &[PlanDiagnostic], t: &ZTheme) -> Element {
    let mut list = col()
        .w_full()
        .gap(3.0)
        .p(6.0)
        .rounded(4.0)
        .bg(t.bg_card)
        .border(1.0, t.border_subtle);

    for d in findings.iter().take(MAX_RENDERED_DIAGNOSTICS) {
        let (badge, tone) = match d.severity {
            PlanSeverity::Critical => ("CRIT", StatusTone::Danger),
            PlanSeverity::Warning => ("WARN", StatusTone::Warning),
            PlanSeverity::Info => ("INFO", StatusTone::Info),
        };
        let msg = format!("[{}] {} — {}", d.rule_id, d.title, d.fix_hint);
        list = list.child(
            row()
                .w_full()
                .h(22.0)
                .gap(6.0)
                .items_center()
                .clip()
                .child(box_el().no_shrink().child(z_status_pill(badge, tone, t)))
                .child(
                    text(&msg)
                        .flex_1()
                        .min_w(0.0)
                        .h(15.0)
                        .truncate()
                        .font_size(11.0)
                        .color(t.text_primary),
                ),
        );
    }
    list
}

fn view_waits_and_params(plan: &ExecutionPlanReport, t: &ZTheme) -> Element {
    let waits: Vec<String> = plan
        .wait_stats
        .iter()
        .take(3)
        .map(|w| format!("{} ({}ms x{})", w.wait_type, w.wait_time_ms, w.wait_count))
        .collect();
    let params: Vec<String> = plan
        .parameter_diffs
        .iter()
        .take(3)
        .map(|p| {
            format!(
                "{}: comp={} act={}",
                p.name,
                p.compiled_value.as_deref().unwrap_or("?"),
                p.runtime_value.as_deref().unwrap_or("?")
            )
        })
        .collect();

    let mut summary = String::new();
    if !waits.is_empty() {
        summary.push_str("Waits: ");
        summary.push_str(&waits.join(" · "));
    }
    if !params.is_empty() {
        if !summary.is_empty() {
            summary.push_str("   |   ");
        }
        summary.push_str("Params: ");
        summary.push_str(&params.join(" · "));
    }

    row()
        .w_full()
        .h(22.0)
        .px(8.0)
        .gap(6.0)
        .rounded(4.0)
        .bg(t.bg_card)
        .border(1.0, t.border_subtle)
        .items_center()
        .clip()
        .child(
            text(&summary)
                .flex_1()
                .min_w(0.0)
                .h(15.0)
                .truncate()
                .mono()
                .font_size(10.5)
                .color(t.text_secondary),
        )
}

fn view_operator_table(plan: &ExecutionPlanReport, axis: PlanMetricAxis, t: &ZTheme) -> Element {
    let mut tbl = col()
        .w_full()
        .flex_1()
        .min_h(0.0)
        .rounded(4.0)
        .bg(t.bg_card)
        .border(1.0, t.border_subtle)
        .clip();

    tbl = tbl
        .child(
            row()
                .w_full()
                .h(24.0)
                .px(8.0)
                .gap(8.0)
                .bg(t.bg_input)
                .items_center()
                .child(hdr_cell("Operator / Target", true, 0.0, t))
                .child(hdr_cell("Heat", false, 88.0, t))
                .child(hdr_cell("Cost %", false, 56.0, t))
                .child(hdr_cell("Excl ms", false, 62.0, t))
                .child(hdr_cell("Reads", false, 60.0, t))
                .child(hdr_cell("Est / Act Rows", false, 96.0, t)),
        )
        .child(box_el().w_full().h(1.0).bg(t.border_subtle));

    for node in plan.nodes.iter().take(MAX_RENDERED_NODES) {
        let ratio = plan.node_bar_ratio(node, axis);
        let is_bottleneck = plan.summary.bottleneck_node_id == Some(node.node_id);
        tbl = tbl.child(view_operator_row(node, ratio, is_bottleneck, t));
    }

    tbl
}

fn hdr_cell(label: &str, flex: bool, width: f32, t: &ZTheme) -> Element {
    let lbl = text(label).font_size(10.5).bold().color(t.text_secondary);
    if flex {
        lbl.flex_1().min_w(0.0).h(15.0).truncate()
    } else {
        lbl.w(width).no_shrink().h(15.0)
    }
}

fn view_operator_row(node: &PlanNode, ratio: f32, is_bottleneck: bool, t: &ZTheme) -> Element {
    let indent = (node.depth.min(10) as f32) * 14.0;
    let target_suffix = node
        .target_object
        .as_deref()
        .map(|o| format!(" -> {o}"))
        .unwrap_or_default();
    let warn_flag = if node.warnings.is_empty() { "" } else { " [!]" };
    let par_flag = if node.parallel { " [||]" } else { "" };
    let op_label = format!("#{} {}{}{}{}", node.node_id, node.physical_op, target_suffix, par_flag, warn_flag);

    let bar_fill_w = (ratio * 84.0).max(if ratio > 0.0 { 4.0 } else { 0.0 });
    let bar_color = if ratio >= 0.70 {
        Color::rgb_u8(0xEF, 0x44, 0x44)
    } else if ratio >= 0.35 {
        Color::rgb_u8(0xF5, 0x9E, 0x0B)
    } else {
        t.primary_accent
    };

    let time_txt = node
        .exclusive_time_ms
        .map(|ms| format!("{ms:.1}"))
        .unwrap_or_else(|| "--".into());
    let reads_txt = node
        .logical_reads
        .map(format_compact_u64)
        .unwrap_or_else(|| "--".into());
    let rows_txt = match node.act_rows {
        Some(act) => format!("{:.0} / {}", node.est_rows, format_compact_u64(act)),
        None => format!("{:.0} / --", node.est_rows),
    };

    row()
        .w_full()
        .h(24.0)
        .px(8.0)
        .gap(8.0)
        .hover_bg(t.bg_hover)
        .items_center()
        .clip()
        .when(is_bottleneck, |el| el.bg(t.bg_active))
        .child(
            row()
                .flex_1()
                .min_w(0.0)
                .gap(4.0)
                .items_center()
                .clip()
                .when(indent > 0.0, |r| r.child(box_el().w(indent).no_shrink()))
                .child(
                    text(&op_label)
                        .flex_1()
                        .min_w(0.0)
                        .h(16.0)
                        .truncate()
                        .font_size(11.5)
                        .when(is_bottleneck, |el| el.bold())
                        .color(if !node.warnings.is_empty() {
                            Color::rgb_u8(0xF5, 0x9E, 0x0B)
                        } else {
                            t.text_primary
                        }),
                ),
        )
        .child(
            box_el()
                .w(88.0)
                .h(10.0)
                .no_shrink()
                .rounded(3.0)
                .bg(t.bg_input)
                .clip()
                .child(box_el().w(bar_fill_w).h(10.0).rounded(3.0).bg(bar_color)),
        )
        .child(
            text(format!("{:.1}%", node.est_cost_pct))
                .w(56.0)
                .no_shrink()
                .h(15.0)
                .mono()
                .font_size(11.0)
                .color(t.text_primary),
        )
        .child(
            text(&time_txt)
                .w(62.0)
                .no_shrink()
                .h(15.0)
                .mono()
                .font_size(11.0)
                .color(t.text_primary),
        )
        .child(
            text(&reads_txt)
                .w(60.0)
                .no_shrink()
                .h(15.0)
                .mono()
                .font_size(11.0)
                .color(t.text_secondary),
        )
        .child(
            text(&rows_txt)
                .w(96.0)
                .no_shrink()
                .h(15.0)
                .mono()
                .font_size(11.0)
                .color(t.text_secondary),
        )
}

fn format_compact_u64(v: u64) -> String {
    if v >= 1_000_000 {
        format!("{:.1}M", v as f64 / 1_000_000.0)
    } else if v >= 10_000 {
        format!("{:.1}K", v as f64 / 1_000.0)
    } else {
        v.to_string()
    }
}
