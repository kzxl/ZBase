use zbase_dialect::{highlight_sql_lines, HighlightSpan, SqlHighlightKind};
use zero_ui::{
    box_el, col, row, spacer, text, A11yRole, ActionId, Color, CursorKind, Element, TextAreaLayout,
    TextAreaState, ZTheme,
};

pub const SQL_EDITOR_LINE_H: f32 = 18.0;
pub const SQL_EDITOR_LINE_STEP: f32 = 19.0;
pub const SQL_EDITOR_PAD: f32 = 8.0;
pub const SQL_EDITOR_GUTTER_GAP: f32 = 8.0;
pub const SQL_EDITOR_FOOTER_H: f32 = 20.0;
pub const SQL_EDITOR_CHAR_W: f32 = 7.0;

#[inline]
pub fn sql_editor_gutter_width(total_lines: usize) -> f32 {
    if total_lines >= 1000 {
        40.0
    } else if total_lines >= 100 {
        34.0
    } else {
        28.0
    }
}

#[inline]
pub fn sql_editor_layout(total_lines: usize, visible_lines: usize) -> TextAreaLayout {
    let gutter_w = sql_editor_gutter_width(total_lines);
    TextAreaLayout {
        left_pad: SQL_EDITOR_PAD + gutter_w + SQL_EDITOR_GUTTER_GAP,
        top_pad: SQL_EDITOR_PAD,
        line_step: SQL_EDITOR_LINE_STEP,
        char_width: SQL_EDITOR_CHAR_W,
        visible_lines: visible_lines.max(2),
        footer_height: SQL_EDITOR_FOOTER_H,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn view_sql_editor_enhanced(
    state: &TextAreaState,
    placeholder: &str,
    lines_unit: &str,
    visible_lines: usize,
    action: ActionId,
    theme: &ZTheme,
    cached_lines: Option<&[Vec<HighlightSpan>]>,
    error_lines: &[usize],
    scroll_x: usize,
) -> Element {
    let vis = visible_lines.max(2);
    let line_h = SQL_EDITOR_LINE_H;
    let total_lines = state.line_count();
    let max_scroll = total_lines.saturating_sub(vis);
    let start_line = state.scroll_line.min(max_scroll);

    let border = if state.focused {
        theme.primary_accent
    } else {
        theme.border_default
    };

    let computed_lines;
    let highlighted_lines: &[Vec<HighlightSpan>] = match cached_lines {
        Some(c) => c,
        None => {
            computed_lines = highlight_sql_lines(&state.value);
            &computed_lines
        }
    };
    let gutter_w = sql_editor_gutter_width(total_lines);

    let mut lines_col = col().flex_1().min_w(0.0).gap(1.0).clip();
    if state.value.is_empty() && state.preedit.is_empty() && !state.focused {
        lines_col = lines_col.child(
            row()
                .w_full()
                .h(line_h)
                .gap(8.0)
                .items_center()
                .child(
                    text("1")
                        .w(gutter_w)
                        .font_size(11.0)
                        .mono()
                        .color(theme.text_muted),
                )
                .child(text(placeholder).font_size(12.5).mono().color(theme.text_muted)),
        );
    } else {
        let cur = clamp_boundary(&state.value, state.cursor);
        let sel = state.selected_range();
        let mut offset = 0usize;

        for (line_idx, raw_line) in state.value.split('\n').enumerate() {
            let line_start = offset;
            let line_end = offset + raw_line.len();
            offset = line_end + 1;

            if line_idx < start_line || line_idx >= start_line + vis {
                continue;
            }

            let raw_spans = highlighted_lines
                .get(line_idx)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let is_err_line = error_lines.contains(&(line_idx + 1));
            let line_no = text(format!("{}", line_idx + 1))
                .w(gutter_w)
                .font_size(11.0)
                .mono()
                .when(is_err_line, |el| el.bold().color(theme.danger))
                .when(!is_err_line, |el| el.color(theme.text_muted));

            let mut code_row = row().flex_1().min_w(0.0).h(line_h).items_center().clip();
            let line_clean = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            let line_clean_len = line_clean.len();
            let shift = if scroll_x > 0 {
                line_clean
                    .char_indices()
                    .nth(scroll_x)
                    .map(|(b, _)| b)
                    .unwrap_or(line_clean_len)
            } else {
                0
            };
            let shifted_line = &line_clean[shift..];
            let shifted_spans_owned;
            let spans: &[HighlightSpan] = if shift > 0 {
                shifted_spans_owned = shift_spans(raw_spans, shift);
                &shifted_spans_owned
            } else {
                raw_spans
            };

            if let Some((sel_s, sel_e)) = sel {
                let ov_s = sel_s.max(line_start).min(line_start + line_clean_len);
                let ov_e = sel_e.max(line_start).min(line_start + line_clean_len);
                let rel_s = (ov_s - line_start).saturating_sub(shift);
                let rel_e = (ov_e - line_start).saturating_sub(shift);
                if rel_e > rel_s {
                    code_row = render_spans_with_selection(
                        code_row,
                        shifted_line,
                        spans,
                        rel_s,
                        rel_e,
                        theme,
                    );
                } else {
                    code_row = render_plain_spans(code_row, shifted_line, spans, theme);
                }
            } else if state.focused && cur >= line_start && cur <= line_end {
                let rel_cur = (cur - line_start).min(line_clean_len).saturating_sub(shift);
                code_row = render_spans_with_caret(
                    code_row,
                    shifted_line,
                    spans,
                    rel_cur,
                    &state.preedit,
                    theme,
                );
            } else {
                code_row = render_plain_spans(code_row, shifted_line, spans, theme);
            }

            let mut full_row = row()
                .w_full()
                .h(line_h)
                .gap(SQL_EDITOR_GUTTER_GAP)
                .items_center()
                .clip()
                .child(line_no)
                .child(code_row);
            if is_err_line {
                full_row = full_row.rounded(3.0).bg(theme.danger.with_alpha(0.10));
            }
            lines_col = lines_col.child(full_row);
        }
    }

    let body_h = vis as f32 * SQL_EDITOR_LINE_STEP + 12.0;
    let mut body = row()
        .w_full()
        .h(body_h)
        .p(SQL_EDITOR_PAD)
        .gap(6.0)
        .clip()
        .child(lines_col);

    if total_lines > vis {
        let track_h = (body_h - 16.0).max(20.0);
        let thumb_h = (track_h * (vis as f32 / total_lines as f32)).clamp(14.0, track_h);
        let top_pad = if max_scroll > 0 {
            (track_h - thumb_h) * (start_line as f32 / max_scroll as f32)
        } else {
            0.0
        };
        let mut track = col().w(6.0).h(track_h).rounded(3.0).bg(theme.bg_card);
        if top_pad > 0.5 {
            track = track.child(box_el().w(6.0).h(top_pad));
        }
        track = track.child(
            box_el()
                .w(6.0)
                .h(thumb_h)
                .rounded(3.0)
                .bg(theme.border_default),
        );
        body = body.child(track);
    }

    let (cur_line, cur_col) = state.line_col();
    let footer = row()
        .w_full()
        .h(SQL_EDITOR_FOOTER_H)
        .px(SQL_EDITOR_PAD)
        .bg(theme.bg_card)
        .border_top(1.0, theme.border_subtle)
        .items_center()
        .justify_between()
        .child(
            text(format!("{total_lines} {lines_unit}"))
                .font_size(10.5)
                .mono()
                .color(theme.text_muted),
        )
        .child(spacer())
        .child(
            text(if scroll_x > 0 {
                format!("Ln {cur_line}, Col {cur_col} (H+{scroll_x})")
            } else {
                format!("Ln {cur_line}, Col {cur_col}")
            })
            .font_size(10.5)
            .mono()
            .color(theme.text_muted),
        );

    col()
        .w_full()
        .rounded(6.0)
        .bg(theme.bg_input)
        .border(1.0, border)
        .cursor(CursorKind::Text)
        .a11y_role(A11yRole::TextInput)
        .a11y_label(placeholder)
        .a11y_value(state.value.clone())
        .a11y_focused(state.focused)
        .on_click(action)
        .on_drag(action)
        .clip()
        .child(body)
        .child(footer)
}

fn render_plain_spans(
    mut r: zero_ui::Element,
    line: &str,
    spans: &[HighlightSpan],
    theme: &ZTheme,
) -> zero_ui::Element {
    if spans.is_empty() {
        return r.child(styled_piece(line, SqlHighlightKind::Plain, theme));
    }
    for sp in spans {
        let s = clamp_boundary(line, sp.start);
        let e = clamp_boundary(line, sp.end);
        if e > s {
            r = r.child(styled_piece(&line[s..e], sp.kind, theme));
        }
    }
    r
}

fn render_spans_with_selection(
    mut r: zero_ui::Element,
    line: &str,
    spans: &[HighlightSpan],
    sel_s: usize,
    sel_e: usize,
    theme: &ZTheme,
) -> zero_ui::Element {
    if spans.is_empty() {
        let s = clamp_boundary(line, sel_s);
        let e = clamp_boundary(line, sel_e);
        if e > s {
            if s > 0 {
                r = r.child(styled_piece(&line[..s], SqlHighlightKind::Plain, theme));
            }
            r = r.child(
                box_el()
                    .rounded(2.0)
                    .bg(theme.selection_bg)
                    .child(styled_piece(&line[s..e], SqlHighlightKind::Plain, theme)),
            );
            if e < line.len() {
                r = r.child(styled_piece(&line[e..], SqlHighlightKind::Plain, theme));
            }
        }
        return r;
    }
    for sp in spans {
        let s = clamp_boundary(line, sp.start);
        let e = clamp_boundary(line, sp.end);
        if e <= s {
            continue;
        }
        let ov_s = sel_s.max(s).min(e);
        let ov_e = sel_e.max(s).min(e);
        if ov_e <= ov_s {
            r = r.child(styled_piece(&line[s..e], sp.kind, theme));
            continue;
        }
        if ov_s > s {
            r = r.child(styled_piece(&line[s..ov_s], sp.kind, theme));
        }
        r = r.child(
            box_el()
                .rounded(2.0)
                .bg(theme.selection_bg)
                .child(styled_piece(&line[ov_s..ov_e], sp.kind, theme)),
        );
        if ov_e < e {
            r = r.child(styled_piece(&line[ov_e..e], sp.kind, theme));
        }
    }
    r
}

fn render_spans_with_caret(
    mut r: zero_ui::Element,
    line: &str,
    spans: &[HighlightSpan],
    rel_cur: usize,
    preedit: &str,
    theme: &ZTheme,
) -> zero_ui::Element {
    let cur = clamp_boundary(line, rel_cur);
    let mut caret_drawn = false;

    for sp in spans {
        let s = clamp_boundary(line, sp.start);
        let e = clamp_boundary(line, sp.end);
        if e <= s {
            continue;
        }
        if !caret_drawn && cur >= s && cur < e {
            if cur > s {
                r = r.child(styled_piece(&line[s..cur], sp.kind, theme));
            }
            r = push_caret_and_preedit(r, preedit, theme);
            caret_drawn = true;
            r = r.child(styled_piece(&line[cur..e], sp.kind, theme));
        } else {
            r = r.child(styled_piece(&line[s..e], sp.kind, theme));
        }
    }
    if !caret_drawn {
        r = push_caret_and_preedit(r, preedit, theme);
    }
    r
}

fn push_caret_and_preedit(mut r: zero_ui::Element, preedit: &str, theme: &ZTheme) -> zero_ui::Element {
    if !preedit.is_empty() {
        r = r.child(
            box_el().rounded(2.0).bg(theme.selection_bg).child(
                text(preedit)
                    .font_size(12.5)
                    .mono()
                    .color(theme.primary_accent),
            ),
        );
    }
    r.child(
        box_el()
            .w(1.5)
            .h(14.0)
            .no_shrink()
            .bg(theme.primary_accent),
    )
}

fn styled_piece(slice: &str, kind: SqlHighlightKind, theme: &ZTheme) -> Element {
    let el = text(slice)
        .font_size(12.5)
        .mono()
        .color(token_color(kind, theme));
    if kind == SqlHighlightKind::Keyword {
        el.bold()
    } else {
        el
    }
}

fn token_color(kind: SqlHighlightKind, theme: &ZTheme) -> Color {
    match kind {
        SqlHighlightKind::Keyword => Color::hex(if theme.is_dark { 0x60A5FA } else { 0x1D4ED8 }),
        SqlHighlightKind::Function => Color::hex(if theme.is_dark { 0x2DD4BF } else { 0x0F766E }),
        SqlHighlightKind::String => Color::hex(if theme.is_dark { 0x4ADE80 } else { 0x15803D }),
        SqlHighlightKind::Number => Color::hex(if theme.is_dark { 0xFBBF24 } else { 0xB45309 }),
        SqlHighlightKind::Param => Color::hex(if theme.is_dark { 0xC084FC } else { 0x7E22CE }),
        SqlHighlightKind::Comment => theme.text_muted,
        SqlHighlightKind::Operator => theme.text_secondary,
        SqlHighlightKind::Identifier | SqlHighlightKind::Plain => theme.text_primary,
    }
}

fn clamp_boundary(s: &str, idx: usize) -> usize {
    let mut i = idx.min(s.len());
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn shift_spans(spans: &[HighlightSpan], shift: usize) -> Vec<HighlightSpan> {
    spans
        .iter()
        .filter(|sp| sp.end > shift)
        .map(|sp| HighlightSpan {
            start: sp.start.saturating_sub(shift),
            end: sp.end.saturating_sub(shift),
            kind: sp.kind,
        })
        .collect()
}
