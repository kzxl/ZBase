use crate::app::command::AppCommand;
use crate::app::ZBaseApp;
use zbase_core::{profile_column, ColumnProfile, ColumnSchema, ResultSet};
use zero_ui::{
    box_el, col, row, spacer, text, z_card, z_donut_chart, z_empty_state, z_kpi_card,
    z_skeleton_rows, z_toggle_button, Color, Element, StatusTone, UiContext, ZTheme,
};

pub fn view_profiler(rs: &ResultSet, app: &ZBaseApp, ctx: &UiContext) -> Element {
    view_profiler_core(&rs.columns, Some(rs), app, ctx)
}

pub fn view_profiler_virtual(cols: &[ColumnSchema], app: &ZBaseApp, ctx: &UiContext) -> Element {
    view_profiler_core(cols, None, app, ctx)
}

fn view_profiler_core(
    columns: &[ColumnSchema],
    fallback_rs: Option<&ResultSet>,
    app: &ZBaseApp,
    ctx: &UiContext,
) -> Element {
    let t = &ctx.theme;
    let v3 = app.tr_v3();
    if columns.is_empty() {
        return z_empty_state(v3.profiler_tab, "No columns in result set.", None, t);
    }

    let sel_col = app
        .v2
        .v3
        .profiler
        .selected_col
        .min(columns.len().saturating_sub(1));
    let mut col_strip = row().w_full().gap(6.0).items_center().clip();
    for (idx, col_schema) in columns.iter().take(12).enumerate() {
        col_strip = col_strip.child(z_toggle_button(
            &col_schema.name,
            idx == sel_col,
            AppCommand::SelectProfileColumn(idx).to_id(),
            t,
        ));
    }

    let fallback_profile;
    let profile: &ColumnProfile = match app.v2.v3.profiler.profile {
        Some(ref p) if p.col_name == columns[sel_col].name => p,
        _ => match fallback_rs {
            Some(rs) => {
                fallback_profile = profile_column(rs, sel_col, None);
                let Some(ref p) = fallback_profile else {
                    return z_empty_state(v3.profiler_tab, "Unable to profile column.", None, t);
                };
                p
            }
            None => {
                return col()
                    .w_full()
                    .flex_1()
                    .gap(8.0)
                    .child(col_strip)
                    .child(z_skeleton_rows(6, t));
            }
        },
    };

    let (avg_val, avg_delta) = match &profile.numeric {
        Some(n) => (format!("{:.2}", n.avg), format!("P95 {:.2}", n.p95)),
        None => ("--".into(), "text".into()),
    };
    let kpi_row = row()
        .w_full()
        .gap(8.0)
        .child(z_kpi_card(
            &profile.col_name,
            &profile.total_rows.to_string(),
            &format!("{} non-null", profile.non_null_count),
            StatusTone::Info,
            t,
        ))
        .child(z_kpi_card(
            v3.distinct_label,
            &profile.distinct_count.to_string(),
            &format!("{:?}", profile.col_type),
            StatusTone::Success,
            t,
        ))
        .child(z_kpi_card(
            v3.null_pct_label,
            &format!("{:.1}%", profile.null_pct),
            &format!("{} null", profile.total_rows.saturating_sub(profile.non_null_count)),
            if profile.null_pct > 25.0 {
                StatusTone::Warning
            } else {
                StatusTone::Neutral
            },
            t,
        ))
        .child(z_kpi_card(
            v3.avg_p95_label,
            &avg_val,
            &avg_delta,
            StatusTone::Info,
            t,
        ));

    let mut charts_row = row().w_full().flex_1().min_h(0.0).gap(10.0);
    if !profile.histogram_bins.is_empty() {
        charts_row = charts_row.child(render_histogram_card(&profile.histogram_bins, profile, t));
    }
    charts_row = charts_row.child(render_top_values_card(profile, v3.top_values_label, t));

    col()
        .w_full()
        .flex_1()
        .min_h(0.0)
        .gap(8.0)
        .child(col_strip)
        .child(kpi_row)
        .child(charts_row)
}

fn render_histogram_card(
    bins: &[(String, usize)],
    profile: &ColumnProfile,
    t: &ZTheme,
) -> Element {
    let max_cnt = bins.iter().map(|(_, c)| *c).max().unwrap_or(1).max(1);
    let mut bars = row().w_full().h(112.0).gap(6.0).items_end().px(4.0);
    for (label, cnt) in bins.iter().take(10) {
        let h_px = (((*cnt as f32) / (max_cnt as f32)) * 78.0).max(4.0);
        bars = bars.child(
            col()
                .flex_1()
                .items_center()
                .justify_end()
                .gap(2.0)
                .child(text(cnt.to_string()).font_size(10.0).mono().color(t.text_secondary))
                .child(
                    box_el()
                        .w(24.0)
                        .h(h_px)
                        .rounded(3.0)
                        .bg(t.primary_accent),
                )
                .child(
                    text(label)
                        .font_size(9.5)
                        .mono()
                        .truncate()
                        .color(t.text_muted),
                ),
        );
    }

    let mut card = z_card(Some("Distribution Histogram"), None, t)
        .flex_1()
        .min_w(0.0)
        .child(bars);
    if let Some(ref num) = profile.numeric {
        card = card.child(
            text(format!(
                "Min {:.2} · P50 {:.2} · P95 {:.2} · Max {:.2} · Sum {:.2}",
                num.min, num.p50, num.p95, num.max, num.sum
            ))
            .font_size(11.0)
            .mono()
            .color(t.text_secondary),
        );
    }
    card
}

fn render_top_values_card(profile: &ColumnProfile, title: &str, t: &ZTheme) -> Element {
    let palette = [
        t.primary_accent,
        t.success,
        t.warning,
        t.text_secondary,
        t.danger,
        t.text_muted,
    ];
    let slices: Vec<(f32, Color)> = profile
        .top_values
        .iter()
        .take(6)
        .enumerate()
        .map(|(i, (_, cnt))| (*cnt as f32, palette[i % palette.len()]))
        .collect();

    let donut = if slices.is_empty() {
        box_el().w(96.0).h(96.0)
    } else {
        z_donut_chart(slices, 108.0, 20.0, None, t)
    };

    let total = profile.non_null_count.max(1);
    let mut legend = col().flex_1().min_w(0.0).gap(4.0);
    for (i, (val, cnt)) in profile.top_values.iter().take(6).enumerate() {
        let dot_color = palette[i % palette.len()];
        let pct = (*cnt as f64 / total as f64) * 100.0;
        let bar_w = ((pct as f32) * 1.1).clamp(4.0, 110.0);
        legend = legend.child(
            row()
                .w_full()
                .gap(6.0)
                .items_center()
                .child(box_el().w(8.0).h(8.0).rounded(4.0).bg(dot_color).no_shrink())
                .child(
                    text(val)
                        .font_size(11.0)
                        .mono()
                        .flex_1()
                        .min_w(0.0)
                        .truncate()
                        .color(t.text_primary),
                )
                .child(box_el().w(bar_w).h(6.0).rounded(3.0).bg(dot_color))
                .child(spacer())
                .child(
                    text(format!("{cnt} ({pct:.0}%)"))
                        .font_size(10.5)
                        .mono()
                        .no_shrink()
                        .color(t.text_secondary),
                ),
        );
    }

    z_card(Some(title), None, t)
        .flex_1()
        .min_w(0.0)
        .child(row().w_full().gap(12.0).items_center().child(donut).child(legend))
}
